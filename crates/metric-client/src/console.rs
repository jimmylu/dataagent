use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;

use crate::{CatalogRequest, Client, Endpoint, Failure, QueryId, model::valid_name, send};

mod objects;
pub use objects::{DirectoryResult, Discovery, Field, Object};

pub const SQL_LIMIT: usize = 16 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub workspace: String,
    pub discover: bool,
    pub read: bool,
    pub execute: bool,
    pub sql: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub name: String,
    pub publication: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub name: String,
    pub publication: i64,
    pub revision: i64,
    pub queries: Vec<Example>,
    pub dimensions: Option<Vec<String>>,
    pub measures: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    pub name: String,
    pub sql: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub nullable: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ResultSet {
    pub query_id: String,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query_name: Option<String>,
    pub publication: i64,
    pub revision: i64,
    pub binding_version: i64,
    pub schema: Vec<Column>,
    pub rows: Vec<Vec<Option<String>>>,
}

pub enum Query<'input> {
    Sql(&'input str),
    ScopedSql(&'input str),
    Registered {
        model: &'input str,
        name: &'input str,
    },
}

pub struct Console {
    client: Client,
    token: String,
    catalog: String,
    schema: Option<String>,
}

impl Console {
    pub fn new(client: Client, token: String) -> Self {
        Self {
            client,
            token,
            catalog: "local".into(),
            schema: Some("default".into()),
        }
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Failure> {
        let request = self
            .client
            .http
            .get(format!("{}/v1/assets/{path}", self.client.origin));
        let body = send(request.bearer_auth(&self.token), Endpoint::Console).await?;
        serde_json::from_value(body).map_err(|_| Failure::Service)
    }

    pub async fn session(&self) -> Result<Session, Failure> {
        let info: Session = self.get("session").await?;
        if !valid_name(&info.workspace) || (info.sql && !info.execute) {
            return Err(Failure::Service);
        }
        Ok(info)
    }

    pub async fn published(&self, after: Option<&str>) -> Result<Vec<Model>, Failure> {
        #[derive(Deserialize)]
        struct Page {
            models: Vec<Model>,
        }
        let path = match after {
            Some(name) if valid_name(name) => format!("published?after={name}"),
            Some(_) => return Err(Failure::Input),
            None => "published".into(),
        };
        let Page { models } = self.get(&path).await?;
        let mut previous = after.unwrap_or_default();
        if models.len() > 100 {
            return Err(Failure::Service);
        }
        for model in &models {
            if model.publication <= 0 || !valid_name(&model.name) || model.name.as_str() <= previous
            {
                return Err(Failure::Service);
            }
            previous = &model.name;
        }
        Ok(models)
    }

    pub async fn describe(&self, name: &str) -> Result<Definition, Failure> {
        if !valid_name(name) {
            return Err(Failure::Input);
        }
        let detail: Definition = self.get(&format!("published/{name}")).await?;
        if detail.name != name
            || detail.publication < 1
            || detail.revision < 1
            || detail.queries.iter().any(|item| {
                !valid_name(&item.name)
                    || item.sql.as_ref().is_some_and(|sql| {
                        sql.len() > SQL_LIMIT
                            || sql
                                .chars()
                                .any(|ch| ch.is_control() && !matches!(ch, '\t' | '\n' | '\r'))
                    })
            })
        {
            return Err(Failure::Service);
        }
        Ok(detail)
    }

    pub async fn execute(&self, id: &QueryId, query: Query<'_>) -> Result<ResultSet, Failure> {
        let (path, payload) = match query {
            Query::Sql(sql) if sql.len() <= SQL_LIMIT => ("v1/assets/sql", json!({"sql":sql})),
            Query::ScopedSql(sql) if sql.len() <= SQL_LIMIT => {
                let mut namespace = json!({"catalog":self.catalog});
                if let Some(schema) = &self.schema {
                    namespace["schema"] = json!(schema);
                }
                ("v2/assets/sql", json!({"sql":sql,"namespace":namespace}))
            }
            Query::Registered { model, name } if valid_name(model) && valid_name(name) => (
                "v1/assets/queries",
                json!({"model":model,"query_name":name}),
            ),
            _ => return Err(Failure::Input),
        };
        let url = format!("{}/{path}/{id}", self.client.origin);
        let request = self.client.post(url, payload.to_string().into_bytes())?;
        let body = send(request.bearer_auth(&self.token), Endpoint::Console).await?;
        let matching = match query {
            Query::Sql(_) | Query::ScopedSql(_) => body.get("query_name").is_none(),
            Query::Registered { model, name } => {
                body["model"] == model && body["query_name"] == name
            }
        };
        let result: ResultSet = serde_json::from_value(body).map_err(|_| Failure::Service)?;
        if !matching
            || result.query_id != id.to_string()
            || !valid_name(&result.model)
            || result.publication < 1
            || result.binding_version < 1
            || result.revision < 1
            || result.schema.is_empty()
            || result
                .rows
                .iter()
                .any(|row| row.len() != result.schema.len())
        {
            return Err(Failure::Service);
        }
        for (index, column) in result.schema.iter().enumerate() {
            let kind = Kind::parse(&column.kind).ok_or(Failure::Service)?;
            if column.name.is_empty()
                || result.rows.iter().any(|row| match &row[index] {
                    Some(value) => !kind.accepts(value),
                    None => !column.nullable,
                })
            {
                return Err(Failure::Service);
            }
        }
        Ok(result)
    }

    pub async fn status(&self, id: &str) -> Result<String, Failure> {
        let result = self
            .client
            .catalog(CatalogRequest::Status { id: id.into() }, &self.token)
            .await?;
        let state = result["state"].as_str().ok_or(Failure::Service)?;
        if result["query_id"] != id
            || !matches!(
                state,
                "admitted"
                    | "running"
                    | "cancelling"
                    | "success"
                    | "failed"
                    | "cancelled"
                    | "pending_review"
                    | "reviewed"
            )
        {
            return Err(Failure::Service);
        }
        Ok(state.into())
    }

    pub async fn cancel(&self, id: &QueryId) -> Result<(), Failure> {
        let result = self
            .client
            .catalog(CatalogRequest::Cancel { id: id.to_string() }, &self.token)
            .await?;
        if result["query_id"] != id.to_string() || result["accepted"] != true {
            return Err(Failure::Service);
        }
        Ok(())
    }
}

enum Kind {
    Text,
    Integer,
    Decimal(usize, usize),
    Boolean,
    Date,
    Timestamp,
}

impl Kind {
    fn parse(tag: &str) -> Option<Self> {
        Some(match tag {
            "utf8" => Self::Text,
            "int64" => Self::Integer,
            "boolean" => Self::Boolean,
            "date" => Self::Date,
            "timestamp" => Self::Timestamp,
            _ => {
                let (digits, fraction) = tag
                    .strip_prefix("decimal(")?
                    .strip_suffix(')')?
                    .split_once(',')?;
                let precision = digits.parse().ok()?;
                let scale = fraction.parse().ok()?;
                if !(1..=38).contains(&precision) || scale > precision {
                    return None;
                }
                Self::Decimal(precision, scale)
            }
        })
    }

    fn accepts(&self, text: &str) -> bool {
        match self {
            Self::Text => true,
            Self::Integer => text.parse::<i64>().is_ok(),
            Self::Boolean => matches!(text, "true" | "false"),
            Self::Decimal(precision, scale) => {
                let number = text.strip_prefix('-').unwrap_or(text);
                let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
                !whole.is_empty()
                    && whole.trim_start_matches('0').len() + scale <= *precision
                    && fraction.len() == *scale
                    && !number.ends_with('.')
                    && whole
                        .bytes()
                        .chain(fraction.bytes())
                        .all(|byte| byte.is_ascii_digit())
            }
            Self::Date => pattern(text, "0000-00-00"),
            Self::Timestamp => pattern(text, "0000-00-00T00:00:00.000000Z"),
        }
    }
}

fn pattern(text: &str, format: &str) -> bool {
    text.len() == format.len()
        && text.bytes().zip(format.bytes()).all(|(byte, expected)| {
            if expected == b'0' {
                byte.is_ascii_digit()
            } else {
                byte == expected
            }
        })
}
