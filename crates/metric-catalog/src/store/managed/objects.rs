use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tokio_postgres::{IsolationLevel, Row, Transaction};
use uuid::Uuid;

use super::{Deployment, Error, Session, valid_name};
use crate::valid_id;

pub enum CatalogRead<'input> {
    Catalogs,
    Schemas(&'input str),
    Objects {
        catalog: &'input str,
        schema: &'input str,
        kind: Option<&'input str>,
        name: Option<&'input str>,
        limit: i64,
        cursor: Option<&'input str>,
    },
    Describe {
        target: &'input str,
        version: Option<i64>,
    },
}

struct Cursor {
    token: String,
    created: Instant,
    filters: [Option<String>; 4],
    position: (String, String),
}

#[derive(Default)]
pub(crate) struct Cursors(Mutex<VecDeque<Cursor>>);

impl Cursors {
    fn resolve(&self, token: &str, filter: &Selection<'_>) -> Result<(String, String), Error> {
        self.0
            .lock()
            .map_err(|_| Error::Unavailable)?
            .iter()
            .find(|item| {
                item.token == token
                    && item.filters.each_ref().map(Option::as_deref) == filter.keys()
                    && item.created.elapsed() < Duration::from_secs(300)
            })
            .map(|item| item.position.clone())
            .ok_or(Error::Invalid)
    }

    fn issue(&self, filter: &Selection<'_>, position: (String, String)) -> Result<String, Error> {
        let token = Uuid::new_v4().to_string();
        let mut entries = self.0.lock().map_err(|_| Error::Unavailable)?;
        if entries.len() >= 128 {
            entries.pop_front();
        }
        entries.push_back(Cursor {
            token: token.clone(),
            created: Instant::now(),
            filters: filter.keys().map(|key| key.map(str::to_owned)),
            position,
        });
        Ok(token)
    }
}

#[derive(Default)]
struct Selection<'input> {
    catalog: Option<&'input str>,
    schema: Option<&'input str>,
    kind: Option<&'input str>,
    name: Option<&'input str>,
    id: Option<&'input str>,
    version: Option<i64>,
    limit: i64,
    cursor: Option<&'input str>,
}

impl Selection<'_> {
    fn keys(&self) -> [Option<&str>; 4] {
        [self.catalog, self.schema, self.kind, self.name]
    }
}

impl<'input> CatalogRead<'input> {
    fn selection(&self) -> Result<Selection<'input>, Error> {
        let mut filter = Selection {
            limit: 1,
            ..Default::default()
        };
        match *self {
            CatalogRead::Catalogs => filter.limit = 4096,
            CatalogRead::Schemas(catalog) => {
                filter.catalog = Some(catalog);
                filter.limit = 4096;
            }
            CatalogRead::Objects {
                catalog,
                schema,
                kind,
                name,
                limit,
                cursor,
            } => {
                if !(1..=100).contains(&limit)
                    || !matches!(kind, None | Some("TABLE" | "METRIC_VIEW"))
                    || name.is_some_and(|value| !valid_name(value))
                {
                    return Err(Error::Invalid);
                }
                filter.catalog = Some(catalog);
                filter.schema = Some(schema);
                filter.kind = kind;
                filter.name = name;
                filter.limit = limit;
                filter.cursor = cursor;
            }
            CatalogRead::Describe { target, version } => {
                if version.is_some_and(|number| number < 1) {
                    return Err(Error::Invalid);
                }
                filter.version = version;
                filter.catalog = Some("local");
                filter.schema = Some("default");
                if valid_id(target) {
                    filter.id = Some(target);
                } else {
                    let parts: Vec<_> = target.split('.').collect();
                    match parts.as_slice() {
                        [name] => filter.name = Some(name),
                        [catalog, schema, name] => {
                            filter.catalog = Some(catalog);
                            filter.schema = Some(schema);
                            filter.name = Some(name);
                        }
                        _ => return Err(Error::Invalid),
                    }
                }
            }
        }
        if [filter.catalog, filter.schema, filter.name]
            .into_iter()
            .flatten()
            .any(|value| !valid_name(value))
        {
            return Err(Error::Invalid);
        }
        Ok(filter)
    }
}

fn summary(row: &Row) -> Result<Value, Error> {
    let local: &str = row.try_get("local_name")?;
    let catalog: &str = row.try_get("catalog_name")?;
    let schema: &str = row.try_get("schema_name")?;
    Ok(json!({
        "object_id":row.try_get::<_,&str>("id")?,
        "name":format!("{catalog}.{schema}.{local}"),
        "kind":row.try_get::<_,&str>("kind")?,
        "version":row.try_get::<_,i64>("version")?,
        "status":row.try_get::<_,&str>("status")?
    }))
}

async fn describe(
    transaction: &Transaction<'_>,
    workspace: &str,
    row: &Row,
) -> Result<Value, Error> {
    let id: &str = row.try_get("id")?;
    let version: i64 = row.try_get("version")?;
    let mut item = summary(row)?;
    let mut fields = Vec::new();
    let rows = transaction
        .query(
            "SELECT role,ordinal,field_name,data_type,nullable FROM metric.object_fields
         WHERE workspace=$1 AND object_id=$2::text::uuid AND version=$3 ORDER BY role,ordinal",
            &[&workspace, &id, &version],
        )
        .await?;
    for field in rows {
        fields.push(json!({
            "role":field.try_get::<_,&str>(0)?,
            "ordinal":field.try_get::<_,i32>(1)?,
            "name":field.try_get::<_,&str>(2)?,
            "type":field.try_get::<_,&str>(3)?,
            "nullable":field.try_get::<_,bool>(4)?
        }));
    }
    item["fields"] = Value::Array(fields);
    if serde_json::to_vec(&item)
        .map_err(|_| Error::Unavailable)?
        .len()
        > crate::MAX_REQUEST_BYTES
    {
        return Err(Error::TooLarge);
    }
    Ok(item)
}

impl Session {
    async fn select(
        &self,
        transaction: &Transaction<'_>,
        deployment: &Deployment,
        filter: &Selection<'_>,
        (ids, history): (&[&str], &[bool]),
        projection: &str,
        (after, after_id): (&str, &str),
    ) -> Result<Vec<Row>, Error> {
        let (sources, source_versions, versions, hashes) = deployment.deployed();
        let sql = format!(
            include_str!("objects.sql"),
            names = self.directory.named_objects(),
            projection = projection
        );
        Ok(transaction
            .query(
                &sql,
                &[
                    &deployment.workspace,
                    &ids,
                    &history,
                    &filter.kind,
                    &filter.name,
                    &filter.id,
                    &after,
                    &after_id,
                    &sources,
                    &source_versions,
                    &versions,
                    &hashes,
                    &filter.version,
                    &(filter.limit + 1),
                    &filter.catalog,
                    &filter.schema,
                ],
            )
            .await?)
    }

    /// 按详情规则解析调用者可描述的一张表在某个版本下的行；不可见与不存在不作区分。
    pub(super) async fn table_version(
        &self,
        transaction: &Transaction<'_>,
        deployment: &Deployment,
        target: &str,
        version: Option<i64>,
    ) -> Result<Row, Error> {
        let access = self.principal.access.as_ref().ok_or(Error::Forbidden)?;
        let mut filter = CatalogRead::Describe { target, version }.selection()?;
        filter.kind = Some("TABLE");
        let (ids, history): (Vec<_>, Vec<_>) = access
            .objects
            .iter()
            .filter(|grant| grant.describe)
            .map(|grant| (grant.id.as_str(), grant.history))
            .unzip();
        if ids.is_empty() {
            // 主体没有任何 describe 授权，对外仍按 404 返回，审计记为 denied + authz。
            return Err(Error::NotAuthorized);
        }
        let nil = Uuid::nil().to_string();
        self.select(
            transaction,
            deployment,
            &filter,
            (&ids, &history),
            "SELECT * FROM visible ORDER BY local_name,id",
            ("", &nil),
        )
        .await?
        .into_iter()
        .next()
        .ok_or(Error::NotFound)
    }

    pub async fn catalog_read(
        &self,
        deployment: &Deployment,
        request: CatalogRead<'_>,
    ) -> Result<Value, Error> {
        if !self.directory.registry {
            return Err(Error::NotFound);
        }
        if self.principal.workspace != deployment.workspace {
            // 跨工作区访问对外仍按 404 返回，审计里必须记为 denied + authz。
            return Err(Error::NotAuthorized);
        }
        let access = self.principal.access.as_ref().ok_or(Error::Forbidden)?;
        let detail = matches!(request, CatalogRead::Describe { .. });
        let filter = request.selection()?;
        let (ids, history): (Vec<_>, Vec<_>) = access
            .objects
            .iter()
            .filter(|grant| {
                if detail {
                    grant.describe
                } else {
                    grant.discover
                }
            })
            .map(|grant| (grant.id.as_str(), grant.history))
            .unzip();
        if ids.is_empty() {
            return Err(if detail {
                // 详情请求的主体授权集合为空：对外仍按 404 返回，审计记为 denied + authz。
                Error::NotAuthorized
            } else {
                Error::Forbidden
            });
        }
        let cursors = &self.principal.cursors;
        let (after, after_id) = match filter.cursor {
            Some(token) => cursors.resolve(token, &filter)?,
            None => (String::new(), Uuid::nil().to_string()),
        };
        let mut client = self.directory.connect().await?;
        let transaction = client
            .build_transaction()
            .read_only(true)
            .isolation_level(IsolationLevel::RepeatableRead)
            .start()
            .await?;
        let projection = match request {
            CatalogRead::Catalogs => {
                "SELECT DISTINCT catalog_name COLLATE \"C\" FROM visible ORDER BY 1"
            }
            CatalogRead::Schemas(_) => {
                "SELECT DISTINCT schema_name COLLATE \"C\" FROM visible ORDER BY 1"
            }
            _ => "SELECT * FROM visible ORDER BY local_name,id",
        };
        let rows = self
            .select(
                &transaction,
                deployment,
                &filter,
                (&ids, &history),
                projection,
                (&after, &after_id),
            )
            .await?;
        match request {
            CatalogRead::Catalogs | CatalogRead::Schemas(_) => {
                let key = if matches!(request, CatalogRead::Catalogs) {
                    "catalogs"
                } else {
                    "schemas"
                };
                let names = rows
                    .iter()
                    .map(|row| row.try_get::<_, &str>(0))
                    .collect::<Result<Vec<_>, _>>()?;
                let body = json!({(key):names});
                if rows.len() > filter.limit as usize
                    || body.to_string().len() > crate::MAX_REQUEST_BYTES
                {
                    return Err(Error::TooLarge);
                }
                return Ok(body);
            }
            CatalogRead::Describe { .. } => {
                let row = rows.first().ok_or(Error::NotFound)?;
                return describe(&transaction, &deployment.workspace, row).await;
            }
            CatalogRead::Objects { .. } => {}
        }
        let limit = filter.limit as usize;
        let objects = rows
            .iter()
            .take(limit)
            .map(summary)
            .collect::<Result<Vec<_>, _>>()?;
        let next_cursor = if rows.len() > limit {
            let last = &rows[limit - 1];
            Some(cursors.issue(&filter, (last.try_get("local_name")?, last.try_get("id")?))?)
        } else {
            None
        };
        Ok(json!({"objects":objects,"next_cursor":next_cursor}))
    }
}
