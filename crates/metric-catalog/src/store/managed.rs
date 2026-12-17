use std::collections::BTreeMap;

use metric_compiler::contract::{Catalog, CompileRequest, MetricViewInput, SEMANTIC_PROFILE};
use serde::Serialize;
use tokio_postgres::{GenericClient, Row};

use crate::{Directory, Error, Session, Snapshot, parse_request as parse, valid_name};

mod discovery;
mod governance;
mod objects;
mod publish;
mod query;
pub use governance::{Lease, Outcome, QueryStatus};
pub use objects::CatalogRead;
pub(crate) use objects::Cursors;
pub use query::{Query, Ticket};

pub struct Deployment {
    workspace: String,
    source: String,
    source_version: i64,
    fingerprints: BTreeMap<i64, Vec<u8>>,
}

impl Deployment {
    pub fn new(
        workspace: String,
        source: String,
        source_version: i64,
        fingerprints: BTreeMap<i64, Vec<u8>>,
    ) -> Result<Self, Error> {
        if !valid_name(&workspace)
            || !valid_name(&source)
            || source_version < 1
            || fingerprints.is_empty()
            || fingerprints
                .iter()
                .any(|(version, hash)| *version < 1 || hash.len() != 32)
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            workspace,
            source,
            source_version,
            fingerprints,
        })
    }

    fn verify(
        &self,
        snapshot: &Snapshot,
        version: i64,
        stored: Option<&[u8]>,
    ) -> Result<&[u8], Error> {
        let [source] = snapshot.sources.as_slice() else {
            return Err(Error::Binding);
        };
        let hash = self.fingerprints.get(&version).ok_or(Error::Binding)?;
        if snapshot.workspace != self.workspace
            || source.id != self.source
            || source.version != self.source_version
            || stored.is_some_and(|value| value != hash)
        {
            return Err(Error::Binding);
        }
        Ok(hash)
    }
}

impl Directory {
    pub(super) fn named_objects(&self) -> &'static str {
        if self.namespaces {
            "metric.named_objects"
        } else {
            "metric.objects"
        }
    }

    pub async fn check_managed(&mut self, deployment: &Deployment) -> Result<Lease, Error> {
        if self
            .identities
            .values()
            .any(|principal| principal.access.is_none())
        {
            return Err(Error::Invalid);
        }
        let key = (
            deployment.workspace.clone(),
            deployment.source.clone(),
            deployment.source_version,
        );
        if !self.sources.contains_key(&key) {
            return Err(Error::Binding);
        }
        let client = self.connect().await?;
        client
            .batch_execute(
                "SELECT * FROM metric.bindings LIMIT 0; SELECT * FROM metric.publications LIMIT 0;
                 SELECT workspace,name,revision,actor,request_key FROM metric.retirements LIMIT 0",
            )
            .await?;
        let lease = Lease::acquire(self, deployment, client).await?;
        self.registry = self.check_version(&[4, 5]).await? == 5;
        if self.registry {
            self.check_registry().await?;
            let client = self.connect().await?;
            self.namespaces = client
                .query_one(
                    "SELECT to_regclass('metric.named_objects') IS NOT NULL",
                    &[],
                )
                .await?
                .try_get(0)?;
            if self.namespaces {
                client.batch_execute("SELECT workspace,schema_id,object_id,local_name,kind,legacy_key FROM metric.named_objects LIMIT 0").await?;
            }
        }
        self.lifecycle = true;
        Ok(lease)
    }
}

impl Snapshot {
    fn request(&self, sql: &str) -> CompileRequest {
        CompileRequest {
            input_dialect: "postgresql".into(),
            semantic_profile: SEMANTIC_PROFILE.into(),
            metric_view: MetricViewInput {
                name: self.metric_view.name.clone(),
                definition: self.metric_view.definition.clone(),
            },
            catalog: Catalog {
                tables: self.catalog.tables.clone(),
            },
            query: sql.into(),
        }
    }
}

#[derive(Serialize)]
pub struct Publication {
    pub model: String,
    pub publication: i64,
    pub revision: i64,
    pub binding_version: i64,
    actor: String,
    rollback_to: Option<i64>,
    reason: Option<String>,
    reviewed: bool,
    removed_queries: Vec<String>,
    created_at: String,
    #[serde(skip)]
    fingerprint: Vec<u8>,
}

const SELECT: &str = "SELECT p.name,p.publication,p.revision,p.binding_version,p.actor,
    p.rollback_to,p.reason,p.reviewed,p.removed_queries,p.created_at::text,b.fingerprint,p.request_hash
    FROM metric.publications p JOIN metric.bindings b ON
    (p.workspace,p.source_id,p.source_version,p.binding_version)=(b.workspace,b.source_id,b.source_version,b.version)
    WHERE p.workspace=$1";

impl Publication {
    fn from_row(row: Row) -> Result<Self, Error> {
        Ok(Self {
            model: row.try_get(0)?,
            publication: row.try_get(1)?,
            revision: row.try_get(2)?,
            binding_version: row.try_get(3)?,
            actor: row.try_get(4)?,
            rollback_to: row.try_get(5)?,
            reason: row.try_get(6)?,
            reviewed: row.try_get(7)?,
            removed_queries: row.try_get(8)?,
            created_at: row.try_get(9)?,
            fingerprint: row.try_get(10)?,
        })
    }
}

impl Session {
    pub fn in_workspace(&self, deployment: &Deployment) -> bool {
        self.principal.workspace == deployment.workspace
    }

    fn authorize_managed(&self, deployment: &Deployment) -> Result<(), Error> {
        if self.principal.workspace != deployment.workspace {
            return Err(Error::NotFound);
        }
        if !self.principal.sources.contains(&deployment.source) {
            return Err(Error::Forbidden);
        }
        Ok(())
    }

    async fn publication(
        &self,
        client: &impl GenericClient,
        name: &str,
        number: Option<i64>,
    ) -> Result<Option<Publication>, Error> {
        client
            .query_opt(
                &format!(
                    "{SELECT} AND p.name=$2 AND ($3::bigint IS NULL OR p.publication=$3)
            ORDER BY p.publication DESC LIMIT 1"
                ),
                &[&self.principal.workspace, &name, &number],
            )
            .await?
            .map(Publication::from_row)
            .transpose()
    }

    pub async fn history(
        &self,
        deployment: &Deployment,
        name: &str,
    ) -> Result<Vec<Publication>, Error> {
        self.authorize_managed(deployment)?;
        self.principal.model(name)?;
        if !valid_name(name) {
            return Err(Error::Invalid);
        }
        let grants = &self.principal.managed;
        if !grants.publish && !grants.rollback {
            return Err(Error::Forbidden);
        }
        let client = self.directory.connect().await?;
        let rows=client.query(&format!("{SELECT} AND p.name=$2 AND p.source_id=$3 AND p.source_version=$4 ORDER BY p.publication DESC LIMIT 100"),
            &[&deployment.workspace,&name,&deployment.source,&deployment.source_version]).await?;
        rows.into_iter().map(Publication::from_row).collect()
    }
}
