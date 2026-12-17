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
    Schemas,
    Objects {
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
    kind: Option<String>,
    name: Option<String>,
    position: (String, String),
}

#[derive(Default)]
pub(crate) struct Cursors(Mutex<VecDeque<Cursor>>);

impl Cursors {
    fn resolve(
        &self,
        token: &str,
        kind: Option<&str>,
        name: Option<&str>,
    ) -> Result<(String, String), Error> {
        self.0
            .lock()
            .map_err(|_| Error::Unavailable)?
            .iter()
            .find(|item| {
                item.token == token
                    && item.kind.as_deref() == kind
                    && item.name.as_deref() == name
                    && item.created.elapsed() < Duration::from_secs(300)
            })
            .map(|item| item.position.clone())
            .ok_or(Error::Invalid)
    }

    fn issue(
        &self,
        kind: Option<&str>,
        name: Option<&str>,
        position: (String, String),
    ) -> Result<String, Error> {
        let token = Uuid::new_v4().to_string();
        let mut entries = self.0.lock().map_err(|_| Error::Unavailable)?;
        if entries.len() >= 128 {
            entries.pop_front();
        }
        entries.push_back(Cursor {
            token: token.clone(),
            created: Instant::now(),
            kind: kind.map(str::to_owned),
            name: name.map(str::to_owned),
            position,
        });
        Ok(token)
    }
}

#[derive(Default)]
struct Selection<'input> {
    kind: Option<&'input str>,
    name: Option<&'input str>,
    id: Option<&'input str>,
    version: Option<i64>,
    limit: i64,
    cursor: Option<&'input str>,
}

impl<'input> CatalogRead<'input> {
    fn selection(&self) -> Result<Selection<'input>, Error> {
        let mut filter = Selection {
            limit: 1,
            ..Default::default()
        };
        match *self {
            CatalogRead::Catalogs | CatalogRead::Schemas => {}
            CatalogRead::Objects {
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
                if valid_id(target) {
                    filter.id = Some(target);
                } else {
                    let name = target.strip_prefix("local.default.").unwrap_or(target);
                    if !valid_name(name) {
                        return Err(Error::Invalid);
                    }
                    filter.name = Some(name);
                }
            }
        }
        Ok(filter)
    }
}

fn summary(row: &Row) -> Result<Value, Error> {
    let local: &str = row.try_get("local_name")?;
    Ok(json!({
        "object_id":row.try_get::<_,&str>("id")?,
        "name":format!("local.default.{local}"),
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
    pub async fn catalog_read(
        &self,
        deployment: &Deployment,
        request: CatalogRead<'_>,
    ) -> Result<Value, Error> {
        if !self.directory.registry || self.principal.workspace != deployment.workspace {
            return Err(Error::NotFound);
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
                Error::NotFound
            } else {
                Error::Forbidden
            });
        }
        let cursors = &self.principal.cursors;
        let (after, after_id) = match filter.cursor {
            Some(token) => cursors.resolve(token, filter.kind, filter.name)?,
            None => (String::new(), Uuid::nil().to_string()),
        };
        let (versions, hashes): (Vec<i64>, Vec<&Vec<u8>>) = deployment.fingerprints.iter().unzip();
        let mut client = self.directory.connect().await?;
        let transaction = client
            .build_transaction()
            .read_only(true)
            .isolation_level(IsolationLevel::RepeatableRead)
            .start()
            .await?;
        let rows = transaction
            .query(
                include_str!("objects.sql"),
                &[
                    &deployment.workspace,
                    &ids,
                    &history,
                    &filter.kind,
                    &filter.name,
                    &filter.id,
                    &after,
                    &after_id,
                    &deployment.source,
                    &deployment.source_version,
                    &versions,
                    &hashes,
                    &filter.version,
                    &(filter.limit + 1),
                ],
            )
            .await?;
        match request {
            CatalogRead::Catalogs => {
                return Ok(json!({"catalogs":if rows.is_empty(){vec![]}else{vec!["local"]}}));
            }
            CatalogRead::Schemas => {
                return Ok(json!({"schemas":if rows.is_empty(){vec![]}else{vec!["default"]}}));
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
            Some(cursors.issue(
                filter.kind,
                filter.name,
                (last.try_get("local_name")?, last.try_get("id")?),
            )?)
        } else {
            None
        };
        Ok(json!({"objects":objects,"next_cursor":next_cursor}))
    }
}
