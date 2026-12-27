use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::Bytes,
    response::{IntoResponse, Response},
};
use metric_catalog::{
    Deployment, Directory, Error, Lease, Outcome, Publication, QueryStatus, Reason,
    RegisteredSource, Session, Ticket,
};
use metric_compiler::contract::MAX_REQUEST_BYTES;
use metric_doris::{BoundReader, Control, Error as DorisError, control};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use uuid::{Uuid, Variant};

use crate::query::{
    Disconnect,
    registry::{Admission, CAPACITY, Registry, UNBOUND},
};

#[derive(Clone, Copy)]
pub(super) enum Submission {
    Registered,
    Sql,
    Scoped,
}

pub(super) struct Managed {
    discovery: Option<Discovery>,
    pub(super) deployment: Deployment,
    readers: BTreeMap<(String, i64, i64), BoundReader>,
    registry: Mutex<Registry>,
    checks: Arc<Semaphore>,
    quota: usize,
    lease: Lease,
    pub(super) audit_failures: AtomicU64,
}

pub struct Discovery {
    pub connection: String,
    pub paths: Vec<[String; 3]>,
    pub reader: metric_doris::LocalReader,
}

/// 部署配置追加的登记来源 reader。
pub struct RegisteredReader {
    pub object_id: String,
    pub source_version: i64,
    pub source_id: String,
    pub version: i64,
    pub reader: BoundReader,
    pub config: Vec<u8>,
}

/// 受管服务的部署输入：内置来源绑定、登记来源绑定、配额与发现连接。
pub struct ManagedSetup {
    pub workspace: String,
    pub source: String,
    pub source_version: i64,
    pub bindings: BTreeMap<i64, (BoundReader, Vec<u8>)>,
    pub registered: Vec<RegisteredReader>,
    pub quota: Option<usize>,
    pub discovery: Option<Discovery>,
}

pub async fn managed_routes(directory: Directory, setup: ManagedSetup) -> Result<Router, Error> {
    managed_with_discovery(directory, setup).await
}

pub async fn managed_with_discovery(
    mut directory: Directory,
    setup: ManagedSetup,
) -> Result<Router, Error> {
    let ManagedSetup {
        workspace,
        source,
        source_version,
        bindings,
        registered,
        quota,
        discovery,
    } = setup;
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
        readers.insert((source.clone(), source_version, version), reader);
    }
    let mut deployment = Deployment::new(workspace, source, source_version, hashes)?;
    for entry in registered {
        if !entry.reader.is_registered() || entry.version < 1 {
            return Err(Error::Invalid);
        }
        let digest = Sha256::new()
            .chain_update(b"metric-doris/057/")
            .chain_update(&entry.config)
            .finalize()
            .to_vec();
        let key = (entry.source_id.clone(), entry.source_version, entry.version);
        readers.insert(key, entry.reader);
        deployment = deployment.registered(RegisteredSource {
            object_id: entry.object_id,
            source_version: entry.source_version,
            source_id: entry.source_id,
            fingerprints: BTreeMap::from([(entry.version, digest)]),
        })?;
    }
    let lease = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        directory.check_managed(&deployment),
    )
    .await
    .map_err(|_| Error::Unavailable)??;
    if let Some(config) = &discovery {
        if !metric_catalog::valid_name(&config.connection)
            || config.paths.is_empty()
            || config.paths.iter().any(|path| {
                path[0] != "internal" || !path.iter().all(|part| metric_catalog::valid_name(part))
            })
        {
            return Err(Error::Invalid);
        }
        directory.check_discovery().await?;
    }
    let managed = Managed {
        discovery,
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
        DorisError::InvalidRequest => Error::Policy(Reason::PolicyInvalidRequest),
        DorisError::Rejected(reason) => Error::Policy(Reason::PolicyRejected(reason)),
        DorisError::Schema => Error::Policy(Reason::PolicySchema),
        DorisError::Timeout => Error::Timeout,
        DorisError::Cancelled => Error::Cancelled,
        DorisError::RowLimit => Error::ReaderRowLimit,
        DorisError::ByteLimit => Error::ReaderByteLimit,
        _ => Error::Backend,
    }
}

/// 执行阶段的失败来源：读取器返回的 Doris 错误，或成功响应体超过请求上限。
enum Execution {
    Reader(DorisError),
    ResponseByteLimit,
}

impl Execution {
    /// 供作业注册表与终态判定使用的读取器错误；响应体超限按字节超限处理。
    fn reader(self) -> DorisError {
        match self {
            Self::Reader(error) => error,
            Self::ResponseByteLimit => DorisError::ByteLimit,
        }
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
    fn reader(
        &self,
        source_id: &str,
        source_version: i64,
        version: i64,
    ) -> Result<&BoundReader, Error> {
        self.readers
            .get(&(source_id.to_owned(), source_version, version))
            .ok_or(Error::Binding)
    }

    pub(super) async fn register(
        self: &Arc<Self>,
        session: &Session,
        key: &str,
        bytes: &[u8],
    ) -> Result<serde_json::Value, Error> {
        session.authorize_registration(&self.deployment)?;
        let discovery = self.discovery.as_ref().ok_or(Error::Forbidden)?;
        let input = metric_catalog::Registration::parse(bytes)?;
        if input.connection() != discovery.connection || !discovery.paths.contains(input.path()) {
            return Err(Error::Forbidden);
        }
        let path = input.path().clone();
        let managed = Arc::clone(self);
        session
            .register_table(&self.deployment, key, input, async move || {
                let slot = managed
                    .checks
                    .clone()
                    .try_acquire_owned()
                    .map_err(|_| Error::Unavailable)?;
                tokio::task::spawn_blocking(move || {
                    let _slot = slot;
                    let reader = &managed.discovery.as_ref().ok_or(Error::Forbidden)?.reader;
                    let metadata = reader.metadata(&path).map_err(|err| match err {
                        DorisError::Schema => Error::Binding,
                        other => classify(other),
                    })?;
                    serde_json::to_value(metadata).map_err(|_| Error::Unavailable)
                })
                .await
                .map_err(|_| Error::Unavailable)?
            })
            .await
    }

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
            managed.jobs()?.cancel(id, UNBOUND);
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
                jobs.cancel(query_id(&raw)?, UNBOUND);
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
                move |source_id, source_version, version, requests| {
                    let _slot = managed
                        .checks
                        .try_acquire()
                        .map_err(|_| Error::Unavailable)?;
                    let reader = managed.reader(&source_id, source_version, version)?;
                    if reader.is_registered() {
                        reader.preflight_registered(&requests).map_err(classify)
                    } else {
                        reader.preflight(&requests).map_err(classify)
                    }
                },
            )
            .await
    }

    pub(super) async fn submit(
        self: &Arc<Self>,
        session: Session,
        raw: &str,
        bytes: Bytes,
        submission: Submission,
    ) -> Result<Response, Error> {
        let id = query_id(raw)?;
        let sql = !matches!(submission, Submission::Registered);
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
                if matches!(submission, Submission::Scoped) {
                    principal.authorize_scoped_sql(&managed.deployment, &bytes)
                } else {
                    principal.authorize_sql(&managed.deployment, &bytes)
                }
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
            jobs.register(id, handle.clone(), UNBOUND)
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
            let executed =
                if dispatch.is_ok() && !managed.lease.blocked() && !managed.jobs()?.blocked() {
                    let executor = Arc::clone(&managed);
                    tokio::task::spawn_blocking(move || executor.execute(id, ticket, control))
                        .await
                        .ok()
                } else {
                    Some(Err(Execution::Reader(DorisError::Configuration)))
                };
            let response_limit = matches!(executed, Some(Err(Execution::ResponseByteLimit)));
            let result = executed.map(|item| item.map_err(Execution::reader));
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
                DorisError::ByteLimit if response_limit => Error::ResponseByteLimit,
                // 拆分前编译语法拒绝走 `InvalidRequest`：受管 SQL 提交仍为 422 INVALID_QUERY。
                DorisError::Rejected(metric_compiler::backend::Reason::UnsupportedSyntax)
                    if sql =>
                {
                    Error::InvalidQuery
                }
                // 拆分前多表目录与表名不符同为 `Rejected(ReadBlocked)`：仍为 422 POLICY_BLOCKED，
                // 审计原因改为新变体名。
                DorisError::Rejected(
                    reason @ (metric_compiler::backend::Reason::MultiSourceUnsupported
                    | metric_compiler::backend::Reason::SourceMismatch),
                ) => Error::Policy(Reason::PolicyRejected(reason)),
                DorisError::InvalidRequest if sql => Error::InvalidQuery,
                other => classify(other),
            })
        })
        .await
        .map_err(|_| Error::Unavailable)?
    }

    fn execute(&self, id: Uuid, ticket: Ticket, control: Control) -> Result<Response, Execution> {
        let publication = ticket.publication;
        let reader = self
            .readers
            .get(&(
                publication.source_id.clone(),
                publication.source_version,
                publication.binding_version,
            ))
            .ok_or(Execution::Reader(DorisError::Configuration))?;
        let result = if reader.is_registered() {
            reader.execute_registered_controlled(&ticket.request, &ticket.registered, control)
        } else if ticket.dynamic_sql {
            reader.execute_dynamic_controlled(&ticket.request, control)
        } else {
            reader.execute_controlled(&ticket.request, control)
        }
        .map_err(Execution::Reader)?;
        let rows = result.text_rows().map_err(Execution::Reader)?;
        let mut body = json!({
            "query_id":id.to_string(),"model":publication.model,
            "publication":publication.publication,"revision":publication.revision,
            "binding_version":publication.binding_version,"schema":result.schema,"rows":rows
        });
        if let Some(name) = ticket.name {
            body["query_name"] = json!(name);
        }
        let bytes = serde_json::to_vec(&body).map_err(|_| Execution::Reader(DorisError::Value))?;
        if bytes.len() > MAX_REQUEST_BYTES {
            // 成功响应体超限与读取器字节超限对外同为 413，审计里必须可区分。
            return Err(Execution::ResponseByteLimit);
        }
        Ok((
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            bytes,
        )
            .into_response())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;

    /// H4004：受管路径的读取器行数、字节超限返回 413 `RESOURCE_LIMIT`，不归为 502 后端失败。
    #[test]
    fn reader_limits_map_to_resource_limit() {
        for (error, expected) in [
            (DorisError::RowLimit, Error::ReaderRowLimit),
            (DorisError::ByteLimit, Error::ReaderByteLimit),
        ] {
            assert_eq!(classify(error), expected);
            assert_eq!(
                crate::catalog::classification(expected),
                (StatusCode::PAYLOAD_TOO_LARGE, "RESOURCE_LIMIT")
            );
        }
        // 成功响应体超限与读取器字节超限对外同为 413，判定原因必须可区分。
        assert_eq!(
            crate::catalog::classification(Error::ResponseByteLimit),
            (StatusCode::PAYLOAD_TOO_LARGE, "RESOURCE_LIMIT")
        );
        for (error, reason) in [
            (Error::ReaderRowLimit, Reason::ReaderRowLimit),
            (Error::ReaderByteLimit, Reason::ReaderByteLimit),
            (Error::ResponseByteLimit, Reason::ResponseByteLimit),
        ] {
            assert_eq!(error.reason(), reason);
        }
        // 真正的后端失败仍是 502。
        assert_eq!(classify(DorisError::Connection), Error::Backend);
    }

    /// 拆分后的策略与授权/状态变体对外仍沿用原状态码与码串。
    #[test]
    fn audit_reason_keeps_external_classification() {
        for (error, expected) in [
            (
                Error::Policy(Reason::PolicyBlocked),
                (StatusCode::UNPROCESSABLE_ENTITY, "POLICY_BLOCKED"),
            ),
            (
                Error::Policy(Reason::PolicyInvalidRequest),
                (StatusCode::UNPROCESSABLE_ENTITY, "POLICY_BLOCKED"),
            ),
            (
                Error::Policy(Reason::PolicySchema),
                (StatusCode::UNPROCESSABLE_ENTITY, "POLICY_BLOCKED"),
            ),
            (
                Error::Policy(Reason::PolicyRejected(
                    metric_compiler::backend::Reason::ReadBlocked,
                )),
                (StatusCode::UNPROCESSABLE_ENTITY, "POLICY_BLOCKED"),
            ),
            (Error::NotAuthorized, (StatusCode::NOT_FOUND, "NOT_FOUND")),
            (Error::HiddenNotFound, (StatusCode::NOT_FOUND, "NOT_FOUND")),
            (Error::Retired, (StatusCode::NOT_FOUND, "NOT_FOUND")),
            (
                Error::TooLarge,
                (StatusCode::PAYLOAD_TOO_LARGE, "RESOURCE_LIMIT"),
            ),
        ] {
            assert_eq!(crate::catalog::classification(error), expected);
        }
        assert_eq!(
            Error::NotAuthorized.reason().audit("NOT_FOUND"),
            "denied:authz:not_authorized:NOT_FOUND"
        );
        assert_eq!(
            Error::HiddenNotFound.reason().audit("NOT_FOUND"),
            "denied:authz:not_authorized:NOT_FOUND"
        );
        assert_eq!(
            Error::Retired.reason().audit("NOT_FOUND"),
            "rejected:state:invalid_state:NOT_FOUND"
        );
        // 读取器的新判定原因：受管路径对外码串不变，审计原因可区分。
        for (reason, code) in [
            (
                metric_compiler::backend::Reason::MultiSourceUnsupported,
                "POLICY_BLOCKED",
            ),
            (
                metric_compiler::backend::Reason::SourceMismatch,
                "POLICY_BLOCKED",
            ),
            (
                metric_compiler::backend::Reason::UnsupportedSyntax,
                "POLICY_BLOCKED",
            ),
        ] {
            let error = Error::Policy(Reason::PolicyRejected(reason));
            assert_eq!(
                crate::catalog::classification(error),
                (StatusCode::UNPROCESSABLE_ENTITY, "POLICY_BLOCKED")
            );
            assert_eq!(
                error.reason().audit(code),
                format!("rejected:validation:{reason:?}:POLICY_BLOCKED")
            );
        }
    }
}
