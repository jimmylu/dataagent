use std::sync::Arc;

use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio_postgres::{Client, GenericClient, NoTls, Row, Transaction};

pub(crate) mod external;
mod graph;
mod lifecycle;
pub(crate) mod managed;
mod references;
mod registration;
mod registry;
pub use graph::VersionLineage;
pub use registration::{RegisteredContract, Registration};
pub use registry::Upgrade;

use super::{Directory, Draft, Error, MAX_REQUEST_BYTES, Session, Snapshot, valid_name};

#[derive(Serialize)]
pub struct Revision {
    revision: i64,
    created_at: String,
    snapshot: Snapshot,
}

#[derive(Serialize)]
pub struct ModelHead {
    name: String,
    head_revision: i64,
}

impl From<tokio_postgres::Error> for Error {
    fn from(error: tokio_postgres::Error) -> Self {
        match error.code().map(|code| code.code()) {
            Some("MV053") => Self::Conflict,
            _ => Self::Unavailable,
        }
    }
}

impl Directory {
    pub(crate) async fn connect(&self) -> Result<Client, Error> {
        let (client, connection) = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            self.database.connect(NoTls),
        )
        .await
        .map_err(|_| Error::Unavailable)??;
        tokio::spawn(async move {
            let _ = connection.await;
        });
        Ok(client)
    }

    pub async fn check(&self) -> Result<(), Error> {
        self.check_version(&[2]).await.map(|_| ())
    }

    pub(super) async fn check_version(&self, supported: &[i32]) -> Result<i32, Error> {
        let client = self.connect().await?;
        let version = client
            .query_one("SELECT version FROM metric.format", &[])
            .await?
            .try_get(0)?;
        if !supported.contains(&version) {
            return Err(Error::Unavailable);
        }
        client.batch_execute(
            "SELECT workspace,name,revision,actor,is_create,request_key,request_hash,snapshot,checksum,created_at
             FROM metric.revisions LIMIT 0;
             SELECT workspace,source_id,version,table_contract FROM metric.source_versions LIMIT 0"
        ).await?;
        Ok(version)
    }
}

pub(crate) fn valid_key(key: &str) -> bool {
    (1..=64).contains(&key.len())
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn checksum(revision: i64, text: &str) -> Vec<u8> {
    Sha256::new()
        .chain_update(revision.to_be_bytes())
        .chain_update(text)
        .finalize()
        .to_vec()
}

async fn pin_sources(
    session: &Session,
    transaction: &Transaction<'_>,
    snapshot: &Snapshot,
) -> Result<(), Error> {
    for (source, table) in snapshot.sources.iter().zip(&snapshot.catalog.tables) {
        if crate::valid_id(&source.id) {
            let stored = session.registered_table(transaction, source).await?;
            if stored.name != table.name || stored.columns != table.columns {
                return Err(Error::Conflict);
            }
        }
    }
    let mut contracts: Vec<_> = snapshot.contracts().collect();
    contracts.sort_by_key(|(id, _, _)| *id);
    for (id, version, table) in contracts {
        if crate::valid_id(id) {
            continue;
        }
        let contract = serde_json::to_string(table).map_err(|_| Error::Unavailable)?;
        let inserted = transaction
            .execute(
                "INSERT INTO metric.source_versions (workspace,source_id,version,table_contract)
             VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
                &[&snapshot.workspace, &id, &version, &contract],
            )
            .await?;
        if inserted == 0 {
            let stored = transaction
                .query_one(
                    "SELECT table_contract FROM metric.source_versions
                 WHERE workspace=$1 AND source_id=$2 AND version=$3",
                    &[&snapshot.workspace, &id, &version],
                )
                .await?;
            if stored.try_get::<_, &str>(0)? != contract {
                return Err(Error::Conflict);
            }
        }
    }
    Ok(())
}

impl Session {
    pub async fn list(&self, after: Option<&str>) -> Result<Vec<ModelHead>, Error> {
        let access = self.principal.access.as_ref();
        if access.is_some_and(|access| !access.discover) {
            return Err(Error::Forbidden);
        }
        let models = access.map(|access| &access.models);
        if after.is_some_and(|name| !valid_name(name)) {
            return Err(Error::Invalid);
        }
        let client = self.directory.connect().await?;
        let visible = self.active_filter();
        let rows = client
            .query(
                &format!(
                    "SELECT name, max(revision) FROM metric.revisions r
             WHERE workspace=$1 AND name>$2 AND ($3::text[] IS NULL OR name=ANY($3))
             {visible} GROUP BY name ORDER BY name LIMIT 100"
                ),
                &[&self.principal.workspace, &after.unwrap_or(""), &models],
            )
            .await?;
        rows.into_iter()
            .map(|row| {
                Ok(ModelHead {
                    name: row.try_get(0)?,
                    head_revision: row.try_get(1)?,
                })
            })
            .collect()
    }

    pub async fn show(&self, name: &str, revision: i64) -> Result<Revision, Error> {
        self.principal.definition(name)?;
        if !valid_name(name) || revision < 1 {
            return Err(Error::Invalid);
        }
        let client = self.directory.connect().await?;
        let result = self.read(&client, name, revision).await?;
        self.verify_links(&client, &result.snapshot).await?;
        Ok(result)
    }

    async fn read(
        &self,
        client: &impl GenericClient,
        name: &str,
        revision: i64,
    ) -> Result<Revision, Error> {
        self.principal.model(name)?;
        let row = client
            .query_opt(
                "SELECT revision, created_at::text, snapshot, checksum, actor FROM metric.revisions
             WHERE workspace=$1 AND name=$2 AND revision=$3",
                &[&self.principal.workspace, &name, &revision],
            )
            .await?
            .ok_or(Error::NotFound)?;
        self.restore(name, row).await
    }

    async fn restore(&self, name: &str, row: Row) -> Result<Revision, Error> {
        let revision = row.try_get(0)?;
        let text: &str = row.try_get(2)?;
        if checksum(revision, text) != row.try_get::<_, &[u8]>(3)? {
            return Err(Error::Unavailable);
        }
        let mut snapshot: Snapshot = serde_json::from_str(text).map_err(|_| Error::Unavailable)?;
        if snapshot.workspace != self.principal.workspace
            || snapshot.metric_view.name != name
            || snapshot.actor != row.try_get::<_, &str>(4)?
        {
            return Err(Error::Unavailable);
        }
        snapshot.check_access(&self.principal)?;
        let created_at = row.try_get(1)?;
        let permit = Arc::clone(&self.directory.planners)
            .try_acquire_owned()
            .map_err(|_| Error::Unavailable)?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            snapshot.validate().map_err(|_| Error::Unavailable)?;
            let verified = serde_json::to_string(&snapshot).map_err(|_| Error::Unavailable)?;
            if checksum(revision, &verified) != row.try_get::<_, &[u8]>(3)? {
                return Err(Error::Unavailable);
            }
            Ok(Revision {
                revision,
                created_at,
                snapshot,
            })
        })
        .await
        .map_err(|_| Error::Unavailable)?
    }

    async fn replay(
        &self,
        client: &Client,
        name: &str,
        create: bool,
        key: &str,
        hash: &[u8],
    ) -> Result<Option<Revision>, Error> {
        let row = client.query_opt(
            "SELECT revision, created_at::text, snapshot, checksum, actor, request_hash
             FROM metric.revisions WHERE workspace=$1 AND actor=$2 AND is_create=$3 AND request_key=$4",
            &[&self.principal.workspace, &self.principal.actor, &create, &key],
        ).await?;
        let Some(row) = row else { return Ok(None) };
        if row.try_get::<_, &[u8]>(5)? != hash {
            return Err(Error::Conflict);
        }
        let result = self.restore(name, row).await?;
        self.verify_links(client, &result.snapshot).await?;
        Ok(Some(result))
    }

    pub async fn write(
        &self,
        target: Option<&str>,
        key: &str,
        bytes: &[u8],
    ) -> Result<Revision, Error> {
        self.write_with(target, key, || Draft::parse(bytes)).await
    }

    pub(crate) async fn write_with(
        &self,
        target: Option<&str>,
        key: &str,
        build: impl FnOnce() -> Result<Draft, Error>,
    ) -> Result<Revision, Error> {
        if !self.principal.write {
            return Err(Error::Forbidden);
        }
        if !valid_key(key) {
            return Err(Error::Invalid);
        }
        let draft = build()?;
        self.principal.definition(&draft.name)?;
        let name = draft.name.clone();
        let head = draft.expected_head;
        let create = target.is_none();
        if create != (head == 0) || target.is_some_and(|path| path != name) {
            return Err(Error::Invalid);
        }
        let hash = Sha256::digest(serde_json::to_vec(&draft).map_err(|_| Error::Invalid)?).to_vec();
        let mut client = self.directory.connect().await?;
        if let Some(revision) = self.replay(&client, &name, create, key, &hash).await? {
            return Ok(revision);
        }
        if !create {
            let previous = self
                .read(&client, &name, head)
                .await
                .map_err(|error| match error {
                    Error::NotFound | Error::NotAuthorized => Error::Conflict,
                    other => other,
                })?;
            self.verify_links(&client, &previous.snapshot).await?;
        }
        let registered = self.registered_tables(&client, &draft).await?;
        let directory = Arc::clone(&self.directory);
        let principal = Arc::clone(&self.principal);
        let permit = Arc::clone(&directory.planners)
            .try_acquire_owned()
            .map_err(|_| Error::Unavailable)?;
        let (snapshot, fields) = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let mut snapshot = directory.prepare_with(&principal, draft, registered)?;
            snapshot.validate()?;
            let fields = directory
                .registry
                .then(|| registry::fields(&snapshot))
                .transpose()?;
            Ok::<_, Error>((snapshot, fields))
        })
        .await
        .map_err(|_| Error::Unavailable)??;
        let text = serde_json::to_string(&snapshot).map_err(|_| Error::Unavailable)?;
        if text.len() > MAX_REQUEST_BYTES {
            return Err(Error::TooLarge);
        }
        let revision = head + 1;
        self.verify_links(&client, &snapshot).await?;
        let transaction = client.transaction().await?;
        transaction
            .query_one(
                "SELECT pg_advisory_xact_lock(hashtextextended($1, 39))",
                &[&self.principal.workspace],
            )
            .await?;
        self.ensure_active(&transaction, &snapshot).await?;
        let row = transaction.query_opt(
            "INSERT INTO metric.revisions (workspace,name,revision,actor,is_create,request_key,request_hash,snapshot,checksum)
             SELECT $1,$2,$3,$4,$5,$6,$7,$8,$9
             WHERE (SELECT coalesce(max(revision),0) FROM metric.revisions WHERE workspace=$1 AND name=$2)=$10
             ON CONFLICT DO NOTHING RETURNING created_at::text",
            &[
                &self.principal.workspace, &name, &revision, &self.principal.actor, &create,
                &key, &hash, &text, &checksum(revision, &text), &head,
            ],
        ).await?;
        if let Some(row) = row {
            graph::check_heads(&transaction, &snapshot).await?;
            pin_sources(self, &transaction, &snapshot).await?;
            if let Some(fields) = fields {
                registry::index(&transaction, &snapshot, revision, &fields).await?;
            }
            transaction.commit().await?;
            return Ok(Revision {
                revision,
                created_at: row.try_get(0)?,
                snapshot,
            });
        }
        transaction.rollback().await?;
        self.replay(&client, &name, create, key, &hash)
            .await?
            .ok_or(Error::Conflict)
    }
}
