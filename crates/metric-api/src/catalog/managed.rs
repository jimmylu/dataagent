use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::Bytes,
    response::{IntoResponse, Response},
};
use metric_catalog::{Deployment, Directory, Error, Publication, Session, Ticket};
use metric_compiler::contract::MAX_REQUEST_BYTES;
use metric_doris::{BoundReader, Control, Error as DorisError, control};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use uuid::{Uuid, Variant};

use crate::query::{
    Disconnect,
    registry::{Admission, Registry},
};

pub(super) struct Managed {
    pub(super) deployment: Deployment,
    readers: BTreeMap<i64, BoundReader>,
    registry: Mutex<Registry>,
    checks: Arc<Semaphore>,
}

pub async fn managed_routes(
    directory: Directory,
    workspace: String,
    source: String,
    source_version: i64,
    bindings: BTreeMap<i64, (BoundReader, Vec<u8>)>,
) -> Result<Router, Error> {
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
    directory.check_managed(&deployment).await?;
    let managed = Managed {
        deployment,
        readers,
        registry: Mutex::default(),
        checks: Arc::new(Semaphore::new(2)),
    };
    super::routes(directory, Some(Arc::new(managed))).await
}

fn classify(error: DorisError) -> Error {
    match error {
        DorisError::InvalidRequest | DorisError::Rejected(_) | DorisError::Schema => Error::Policy,
        DorisError::Timeout => Error::Timeout,
        _ => Error::Backend,
    }
}

impl Managed {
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
    ) -> Result<Response, Error> {
        let id = Uuid::parse_str(raw)
            .ok()
            .filter(|id| {
                id.get_version_num() == 4
                    && id.get_variant() == Variant::RFC4122
                    && id.to_string() == raw
            })
            .ok_or(Error::Invalid)?;
        let (handle, control) = control();
        self.registry
            .lock()
            .map_err(|_| Error::Unavailable)?
            .register(id, handle.clone())
            .map_err(|status| match status {
                Admission::Duplicate => Error::Conflict,
                _ => Error::Unavailable,
            })?;
        let _disconnect = Disconnect(handle);
        let managed = Arc::clone(self);
        tokio::spawn(async move {
            let raw = id.to_string();
            let ticket = match session.admit(&managed.deployment, &raw, &bytes).await {
                Ok(ticket) => ticket,
                Err(error) => {
                    managed
                        .registry
                        .lock()
                        .map_err(|_| Error::Unavailable)?
                        .finish(id, Some(Ok(())));
                    return Err(error);
                }
            };
            let executor = Arc::clone(&managed);
            let result = tokio::task::spawn_blocking(move || executor.execute(id, ticket, control))
                .await
                .ok();
            let outcome = match &result {
                None | Some(Err(DorisError::CancelUnconfirmed)) => "unconfirmed",
                Some(Ok(_)) => "success",
                Some(Err(_)) => "failed",
            };
            let recorded = session.complete(&raw, outcome).await;
            managed
                .registry
                .lock()
                .map_err(|_| Error::Unavailable)?
                .finish(id, recorded.ok().and(result))
                .ok_or(Error::Unavailable)?
                .map_err(classify)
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
        let result = reader.execute_controlled(&ticket.request, control)?;
        let rows = result.text_rows()?;
        let body = json!({
            "query_id":id.to_string(),"model":publication.model,"query_name":ticket.name,
            "publication":publication.publication,"revision":publication.revision,
            "binding_version":publication.binding_version,"schema":result.schema,"rows":rows
        });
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
