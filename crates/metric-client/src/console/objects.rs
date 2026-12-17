use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Console, Endpoint, Failure, send, valid_name};

pub enum Discovery<'input> {
    Catalogs,
    Schemas,
    Objects {
        kind: Option<&'input str>,
        name: Option<&'input str>,
        limit: u8,
        cursor: Option<&'input str>,
    },
    Describe {
        target: &'input str,
        version: Option<i64>,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub role: String,
    pub ordinal: u32,
    pub name: String,
    #[serde(rename = "type")]
    pub data_type: String,
    pub nullable: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Object {
    pub object_id: String,
    pub name: String,
    pub kind: String,
    pub version: i64,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<Field>>,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum DirectoryResult {
    Catalogs {
        catalogs: Vec<String>,
    },
    Schemas {
        schemas: Vec<String>,
    },
    Objects {
        objects: Vec<Object>,
        next_cursor: Option<String>,
    },
    Detail(Object),
}

fn identifier(value: &str) -> bool {
    Uuid::parse_str(value).is_ok_and(|id| !id.is_nil() && id.to_string() == value)
}

impl Object {
    fn valid(&self) -> bool {
        identifier(&self.object_id)
            && self.version > 0
            && self
                .name
                .strip_prefix("local.default.")
                .is_some_and(valid_name)
            && matches!(
                (self.kind.as_str(), self.status.as_str()),
                ("TABLE", "registered" | "historical")
                    | ("METRIC_VIEW", "draft" | "published" | "historical")
            )
    }
}

impl Discovery<'_> {
    fn path(&self) -> Result<String, Failure> {
        match *self {
            Self::Catalogs => Ok("catalogs".into()),
            Self::Schemas => Ok("schemas?catalog=local".into()),
            Self::Objects {
                kind,
                name,
                limit,
                cursor,
            } => {
                if !(1..=100).contains(&limit)
                    || !matches!(kind, None | Some("TABLE" | "METRIC_VIEW"))
                    || name.is_some_and(|value| !valid_name(value))
                    || cursor.is_some_and(|value| !identifier(value))
                {
                    return Err(Failure::Input);
                }
                let mut path = format!("objects?catalog=local&schema=default&limit={limit}");
                for (key, value) in [("kind", kind), ("name", name), ("cursor", cursor)] {
                    if let Some(value) = value {
                        path.push_str(&format!("&{key}={value}"));
                    }
                }
                Ok(path)
            }
            Self::Describe { target, version } => {
                if !identifier(target)
                    && !valid_name(target.strip_prefix("local.default.").unwrap_or(target))
                    || version.is_some_and(|number| number <= 0)
                {
                    return Err(Failure::Input);
                }
                Ok(match version {
                    Some(number) => format!("objects/{target}?version={number}"),
                    None => format!("objects/{target}"),
                })
            }
        }
    }

    fn accepts(&self, result: &DirectoryResult) -> bool {
        match (self, result) {
            (Self::Catalogs, DirectoryResult::Catalogs { catalogs }) => {
                catalogs.is_empty() || catalogs == &["local"]
            }
            (Self::Schemas, DirectoryResult::Schemas { schemas }) => {
                schemas.is_empty() || schemas == &["default"]
            }
            (
                Self::Objects {
                    kind, name, limit, ..
                },
                DirectoryResult::Objects {
                    objects,
                    next_cursor,
                },
            ) => {
                objects.len() <= usize::from(*limit)
                    && next_cursor
                        .as_deref()
                        .is_none_or(|id| identifier(id) && objects.len() == usize::from(*limit))
                    && objects.windows(2).all(|pair| pair[0].name < pair[1].name)
                    && objects.iter().all(|item| {
                        item.valid()
                            && item.fields.is_none()
                            && kind.is_none_or(|value| item.kind == value)
                            && name.is_none_or(|value| {
                                item.name.strip_prefix("local.default.") == Some(value)
                            })
                    })
            }
            (Self::Describe { target, version }, DirectoryResult::Detail(item)) => {
                item.valid()
                    && version.is_none_or(|number| item.version == number)
                    && (item.object_id == *target
                        || item.name == *target
                        || item.name.strip_prefix("local.default.") == Some(*target))
                    && item.fields.as_ref().is_some_and(|fields| {
                        fields.iter().all(|field| {
                            !field.name.is_empty()
                                && !field.data_type.is_empty()
                                && matches!(
                                    (item.kind.as_str(), field.role.as_str()),
                                    ("TABLE", "COLUMN") | ("METRIC_VIEW", "DIMENSION" | "MEASURE")
                                )
                        }) && fields.windows(2).all(|pair| {
                            (&pair[0].role, pair[0].ordinal) < (&pair[1].role, pair[1].ordinal)
                        })
                    })
            }
            _ => false,
        }
    }
}

impl Console {
    pub async fn discover(&self, query: Discovery<'_>) -> Result<DirectoryResult, Failure> {
        let url = format!("{}/v1/catalog/{}", self.client.origin, query.path()?);
        let request = self.client.http.get(url).bearer_auth(&self.token);
        let body = send(request, Endpoint::Console).await?;
        if matches!(query, Discovery::Objects { .. }) && body.get("next_cursor").is_none() {
            return Err(Failure::Service);
        }
        let result = serde_json::from_value(body).map_err(|_| Failure::Service)?;
        if !query.accepts(&result) {
            return Err(Failure::Service);
        }
        Ok(result)
    }
}
