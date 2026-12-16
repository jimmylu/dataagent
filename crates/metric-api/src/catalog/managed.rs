use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::Bytes,
    response::{IntoResponse, Response},
};
use metric_catalog::{
    Deployment, Directory, Error, Lease, Outcome, Publication, QueryStatus, Session, Ticket,
};
use metric_compiler::contract::MAX_REQUEST_BYTES;
use metric_doris::{BoundReader, Control, Error as DorisError, control};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use uuid::{Uuid, Variant};

use crate::query::{
    Disconnect,
    registry::{Admission, CAPACITY, Registry},
};

pub(super) struct Managed {
    pub(super) deployment: Deployment,
    readers: BTreeMap<i64, BoundReader>,
    registry: Mutex<Registry>,
    checks: Arc<Semaphore>,
    quota: usize,
    lease: Lease,
    pub(super) audit_failures: AtomicU64,
}

pub async fn managed_routes(
    mut directory: Directory,
    workspace: String,
    source: String,
    source_version: i64,
    bindings: BTreeMap<i64, (BoundReader, Vec<u8>)>,
    quota: Option<usize>,
) -> Result<Router, Error> {
    let quota = quota.unwrap_or(CAPACITY);
    if !(1..=CAPACITY).contains(&quota) {
        return Err(Error::Invalid);
    }
    let mut hashes = BTreeMap::new();
    let mut readers = BTreeMap::new();
    for (version, (reader, config)) in bindings {
        let digest = Sha256::new()
            .chain_update(b"metric-doris/040/")
            .chain_update(config)
            .finalize()
            .to_vec();
        hashes.insert(version, digest);
        readers.insert(version, reader);
    }
    let deployment = Deployment::new(workspace, source, source_version, hashes)?;
    let lease = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        directory.check_managed(&deployment),
    )
    .await
    .map_err(|_| Error::Unavailable)??;
    let managed = Managed {
        deployment,
        readers,
        registry: Mutex::default(),
        checks: Arc::new(Semaphore::new(2)),
        lease,
        quota,
        audit_failures: AtomicU64::new(0),
    };
    super::routes(directory, Some(Arc::new(managed))).await
}

fn classify(error: DorisError) -> Error {
    match error {
        DorisError::InvalidRequest | DorisError::Rejected(_) | DorisError::Schema => Error::Policy,
        DorisError::Timeout => Error::Timeout,
        DorisError::Cancelled => Error::Cancelled,
        _ => Error::Backend,
    }
}

pub(super) fn query_id(raw: &str) -> Result<Uuid, Error> {
    Uuid::parse_str(raw)
        .ok()
        .filter(|id| {
            id.get_version_num() == 4
                && id.get_variant() == Variant::RFC4122
                && id.to_string() == raw
        })
        .ok_or(Error::Invalid)
}

impl Managed {
    fn jobs(&self) -> Result<std::sync::MutexGuard<'_, Registry>, Error> {
        self.registry.lock().map_err(|_| Error::Unavailable)
    }

    pub(super) async fn audit(&self, session: &Session) -> Result<serde_json::Value, Error> {
        let events = session.audit().await?;
        let mut report = json!({"events":events});
        if session.in_workspace(&self.deployment) {
            let jobs = self.jobs()?;
            report["runtime"] = json!({"active":jobs.count(),"quota":self.quota,
                "blocked":jobs.blocked() || self.lease.blocked(),
                "pending_review":self.lease.pending_review()?,
                "audit_failures":self.audit_failures.load(Ordering::Relaxed)});
        }
        Ok(report)
    }

    pub(super) async fn status(&self, session: &Session, raw: &str) -> Result<QueryStatus, Error> {
        let active = self.jobs()?.active(query_id(raw)?);
        session
            .status(&self.deployment, &self.lease, raw, active)
            .await
    }

    pub(super) async fn recover(
        &self,
        session: &Session,
        raw: &str,
        bytes: &[u8],
    ) -> Result<(), Error> {
        query_id(raw)?;
        session
            .recover(&self.deployment, &self.lease, raw, bytes)
            .await
    }

    pub(super) async fn cancel(self: &Arc<Self>, session: Session, raw: &str) -> Result<(), Error> {
        let id = query_id(raw)?;
        let managed = Arc::clone(self);
        tokio::spawn(async move {
            let active = managed.jobs()?.active(id);
            session
                .cancel(&managed.deployment, &id.to_string(), active)
                .await?;
            managed.jobs()?.cancel(id);
            Ok(())
        })
        .await
        .map_err(|_| Error::Unavailable)?
    }

    pub(super) async fn revoke(
        self: &Arc<Self>,
        session: Session,
        model: String,
        bytes: Bytes,
    ) -> Result<(), Error> {
        let managed = Arc::clone(self);
        tokio::spawn(async move {
            let ids = session.revoke(&managed.deployment, &model, &bytes).await?;
            let mut jobs = managed.jobs()?;
            for raw in ids {
                jobs.cancel(query_id(&raw)?);
            }
            Ok(())
        })
        .await
        .map_err(|_| Error::Unavailable)?
    }

    pub(super) async fn publish(
        self: &Arc<Self>,
        session: &Session,
        name: &str,
        key: &str,
        rollback: bool,
        bytes: &[u8],
    ) -> Result<Publication, Error> {
        let managed = Arc::clone(self);
        session
            .publish(
                &self.deployment,
                name,
                key,
                rollback,
                bytes,
                move |version, requests| {
                    let _slot = managed
                        .checks
                        .try_acquire()
                        .map_err(|_| Error::Unavailable)?;
                    managed
                        .readers
                        .get(&version)
                        .ok_or(Error::Binding)?
                        .preflight(requests)
                        .map_err(classify)
                },
            )
            .await
    }

    pub(super) async fn submit(
        self: &Arc<Self>,
        session: Session,
        raw: &str,
        bytes: Bytes,
        sql: bool,
    ) -> Result<Response, Error> {
        let id = query_id(raw)?;
        let query = if sql {
            let slot = self
                .checks
                .clone()
                .try_acquire_owned()
                .map_err(|_| Error::Unavailable)?;
            let managed = Arc::clone(self);
            let principal = session.clone();
            tokio::task::spawn_blocking(move || {
                let _slot = slot;
                principal.authorize_sql(&managed.deployment, &bytes)
            })
            .await
            .map_err(|_| Error::Unavailable)??
        } else {
            session.authorize_query(&self.deployment, &bytes)?
        };
        if self.lease.blocked() {
            return Err(Error::Unavailable);
        }
        let (handle, control) = control();
        {
            let mut jobs = self.jobs()?;
            if jobs.count() >= self.quota && !jobs.active(id) {
                return Err(Error::Unavailable);
            }
            jobs.register(id, handle.clone())
                .map_err(|status| match status {
                    Admission::Duplicate => Error::Conflict,
                    _ => Error::Unavailable,
                })?;
        }
        let _disconnect = Disconnect(handle);
        let managed = Arc::clone(self);
        tokio::spawn(async move {
            let raw = id.to_string();
            let ticket = match session.admit(&managed.deployment, &raw, query).await {
                Ok(ticket) => ticket,
                Err(error) => {
                    managed.jobs()?.finish(id, Some(Ok(())));
                    return Err(error);
                }
            };
            let dispatch = session.begin_execution(&managed.deployment, &raw).await;
            let result =
                if dispatch.is_ok() && !managed.lease.blocked() && !managed.jobs()?.blocked() {
                    let executor = Arc::clone(&managed);
                    tokio::task::spawn_blocking(move || executor.execute(id, ticket, control))
                        .await
                        .ok()
                } else {
                    Some(Err(DorisError::Configuration))
                };
            let outcome = match &result {
                None | Some(Err(DorisError::CancelUnconfirmed)) => Outcome::Unconfirmed,
                Some(Ok(_)) => Outcome::Success,
                Some(Err(DorisError::Cancelled)) => Outcome::Cancelled,
                Some(Err(_)) => Outcome::Failed,
            };
            let recorded = session.complete(&managed.deployment, &raw, outcome).await;
            if recorded.is_err() {
                managed.audit_failures.fetch_add(1, Ordering::Relaxed);
            }
            let result = managed
                .jobs()?
                .finish(id, recorded.ok().and(result))
                .ok_or(Error::Unavailable)?;
            if recorded == Ok(Outcome::Cancelled) {
                return Err(Error::Cancelled);
            }
            dispatch?;
            result.map_err(|error| match error {
                DorisError::InvalidRequest if sql => Error::InvalidQuery,
                other => classify(other),
            })
        })
        .await
        .map_err(|_| Error::Unavailable)?
    }

    fn execute(&self, id: Uuid, ticket: Ticket, control: Control) -> Result<Response, DorisError> {
        let publication = ticket.publication;
        let reader = self
            .readers
            .get(&publication.binding_version)
            .ok_or(DorisError::Configuration)?;
        let result = if ticket.dynamic_sql {
            reader.execute_dynamic_controlled(&ticket.request, control)?
        } else {
            reader.execute_controlled(&ticket.request, control)?
        };
        let rows = result.text_rows()?;
        let mut body = json!({
            "query_id":id.to_string(),"model":publication.model,
            "publication":publication.publication,"revision":publication.revision,
            "binding_version":publication.binding_version,"schema":result.schema,"rows":rows
        });
        if let Some(name) = ticket.name {
            body["query_name"] = json!(name);
        }
        let bytes = serde_json::to_vec(&body).map_err(|_| DorisError::Value)?;
        if bytes.len() > MAX_REQUEST_BYTES {
            return Err(DorisError::ByteLimit);
        }
        Ok((
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            bytes,
        )
            .into_response())
    }
}
