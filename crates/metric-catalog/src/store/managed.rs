use std::collections::BTreeMap;

use metric_compiler::contract::{Catalog, CompileRequest, MetricViewInput, SEMANTIC_PROFILE};
use serde::Serialize;
use tokio_postgres::{GenericClient, Row};

use crate::{Directory, Error, Session, Snapshot, parse_request as parse, valid_name};

mod discovery;
pub(crate) mod evolution;
mod governance;
mod objects;
mod publish;
mod query;
pub use evolution::Dependents;
pub use governance::{Lease, Outcome, QueryStatus};
pub use objects::CatalogRead;
pub(crate) use objects::Cursors;
pub use query::{Query, Ticket};

/// 一个来源版本的部署绑定；`reference` 是模型快照使用的来源标识，
/// `source_id` 是目录中的来源主键。
pub struct SourceBinding {
    reference: String,
    version: i64,
    source_id: String,
    fingerprints: BTreeMap<i64, Vec<u8>>,
    registered: bool,
}

/// 部署配置追加的 054 登记来源。
pub struct RegisteredSource {
    pub object_id: String,
    pub source_version: i64,
    pub source_id: String,
    pub fingerprints: BTreeMap<i64, Vec<u8>>,
}

pub struct Deployment {
    workspace: String,
    sources: BTreeMap<(String, i64), SourceBinding>,
}

fn valid_fingerprints(fingerprints: &BTreeMap<i64, Vec<u8>>) -> bool {
    !fingerprints.is_empty()
        && fingerprints
            .iter()
            .all(|(version, hash)| *version >= 1 && hash.len() == 32)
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
            || !valid_fingerprints(&fingerprints)
        {
            return Err(Error::Invalid);
        }
        let binding = SourceBinding {
            reference: source.clone(),
            version: source_version,
            source_id: source,
            fingerprints,
            registered: false,
        };
        Ok(Self {
            workspace,
            sources: BTreeMap::from([((binding.reference.clone(), binding.version), binding)]),
        })
    }

    /// 追加一个登记来源；同一表对象与来源版本的重复键直接拒绝。
    pub fn registered(mut self, entry: RegisteredSource) -> Result<Self, Error> {
        if !crate::valid_id(&entry.object_id)
            || entry.source_version < 1
            || !valid_name(&entry.source_id)
            || !valid_fingerprints(&entry.fingerprints)
        {
            return Err(Error::Invalid);
        }
        let key = (entry.object_id.clone(), entry.source_version);
        if let Some(binding) = self.sources.get_mut(&key) {
            if binding.source_id != entry.source_id {
                return Err(Error::Invalid);
            }
            for (version, hash) in entry.fingerprints {
                if binding.fingerprints.insert(version, hash).is_some() {
                    return Err(Error::Invalid);
                }
            }
            return Ok(self);
        }
        let binding = SourceBinding {
            reference: entry.object_id,
            version: entry.source_version,
            source_id: entry.source_id,
            fingerprints: entry.fingerprints,
            registered: true,
        };
        self.sources.insert(key, binding);
        Ok(self)
    }

    pub fn workspace(&self) -> &str {
        &self.workspace
    }

    pub(super) fn sources(&self) -> impl Iterator<Item = &SourceBinding> {
        self.sources.values()
    }

    pub(super) fn binding(&self, reference: &str, version: i64) -> Result<&SourceBinding, Error> {
        self.sources
            .get(&(reference.to_owned(), version))
            .ok_or(Error::Binding)
    }

    pub(super) fn by_source_id(&self, source_id: &str) -> Result<&SourceBinding, Error> {
        self.sources
            .values()
            .find(|binding| binding.source_id == source_id)
            .ok_or(Error::Binding)
    }

    pub(super) fn source_ids(&self) -> Vec<String> {
        self.sources
            .values()
            .map(|binding| binding.source_id.clone())
            .collect()
    }

    /// 部署中的全部绑定号与指纹，供发现接口核对当前发布。
    pub(super) fn deployed(&self) -> (Vec<String>, Vec<i64>, Vec<i64>, Vec<Vec<u8>>) {
        let mut rows = Vec::new();
        for binding in self.sources.values() {
            for (version, hash) in &binding.fingerprints {
                rows.push((
                    binding.source_id.clone(),
                    binding.version,
                    *version,
                    hash.clone(),
                ));
            }
        }
        rows.into_iter().fold(
            (Vec::new(), Vec::new(), Vec::new(), Vec::new()),
            |(mut ids, mut source_versions, mut versions, mut hashes),
             (id, source, version, hash)| {
                ids.push(id);
                source_versions.push(source);
                versions.push(version);
                hashes.push(hash);
                (ids, source_versions, versions, hashes)
            },
        )
    }

    fn verify(
        &self,
        snapshot: &Snapshot,
        version: i64,
        stored: Option<&[u8]>,
    ) -> Result<(&SourceBinding, &[u8]), Error> {
        let [source] = snapshot.sources.as_slice() else {
            return Err(Error::Binding);
        };
        let binding = self.binding(&source.id, source.version)?;
        let hash = binding.fingerprints.get(&version).ok_or(Error::Binding)?;
        if snapshot.workspace != self.workspace || stored.is_some_and(|value| value != hash) {
            return Err(Error::Binding);
        }
        Ok((binding, hash))
    }
}

impl SourceBinding {
    pub fn reference(&self) -> &str {
        &self.reference
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn source_id(&self) -> &str {
        &self.source_id
    }

    pub(super) fn fingerprints(&self) -> &BTreeMap<i64, Vec<u8>> {
        &self.fingerprints
    }

    pub(super) fn is_registered(&self) -> bool {
        self.registered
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
        for binding in deployment.sources() {
            let key = (
                deployment.workspace.clone(),
                binding.source_id.clone(),
                binding.version,
            );
            if !binding.is_registered() && !self.sources.contains_key(&key) {
                return Err(Error::Binding);
            }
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
    #[serde(skip)]
    pub source_id: String,
    #[serde(skip)]
    pub source_version: i64,
}

const SELECT: &str = "SELECT p.name,p.publication,p.revision,p.binding_version,p.actor,
    p.rollback_to,p.reason,p.reviewed,p.removed_queries,p.created_at::text,b.fingerprint,p.request_hash
    ,p.source_id,p.source_version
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
            source_id: row.try_get(12)?,
            source_version: row.try_get(13)?,
        })
    }
}

impl Session {
    pub fn in_workspace(&self, deployment: &Deployment) -> bool {
        self.principal.workspace == deployment.workspace
    }

    fn authorize_managed(&self, deployment: &Deployment) -> Result<(), Error> {
        if self.principal.workspace != deployment.workspace {
            // 跨工作区访问对外仍按 404 返回，审计里必须记为 denied + authz。
            return Err(Error::NotAuthorized);
        }
        if !deployment
            .sources()
            .any(|binding| self.principal.sources.contains(&binding.reference))
        {
            return Err(Error::Forbidden);
        }
        Ok(())
    }

    /// 使用某个来源的受管权限：身份 `sources` 必须包含该来源标识。
    pub(super) fn authorize_source(&self, binding: &SourceBinding) -> Result<(), Error> {
        if self.principal.sources.contains(&binding.reference) {
            Ok(())
        } else {
            Err(Error::Forbidden)
        }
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
        let sources = deployment.source_ids();
        let rows=client.query(&format!("{SELECT} AND p.name=$2 AND p.source_id=ANY($3) ORDER BY p.publication DESC LIMIT 100"),
            &[&deployment.workspace,&name,&sources]).await?;
        rows.into_iter().map(Publication::from_row).collect()
    }
}
