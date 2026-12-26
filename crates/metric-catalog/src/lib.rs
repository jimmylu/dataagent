use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use metric_compiler::backend::Reason as CompilerReason;
use metric_compiler::contract::{MAX_REQUEST_BYTES, Table};
use metric_db_host::{Address, Host, Resolver};
use serde::Deserialize;
use sha2::{Digest, Sha256};

mod change;
mod ddl;
pub mod domain;
pub mod provider;
mod snapshot;
mod store;
mod sync;

pub use change::Report;
pub use ddl::DdlResult;
use snapshot::{Draft, Snapshot};
pub use store::Registration;
pub use store::managed::{
    CatalogRead, Dependents, Deployment, Lease, Outcome, Publication, Query, QueryStatus,
    RegisteredSource, SourceBinding, Ticket,
};
pub use store::{ModelHead, RegisteredContract, Revision, Upgrade, VersionLineage};
pub use sync::{
    ExternalObject, ExternalPage, ExternalRef, SyncEvent, SyncHook, SyncRun, SyncStatus,
};

#[cfg(test)]
extern crate self as metric_catalog;

#[cfg(test)]
mod tests;

/// 失败与拒绝的判定原因。`Error::reason` 给出，`metric.events.reason` 落盘，
/// 使同一条错误码背后的不同判定可以在审计里还原。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    InvalidRequest,
    SemanticInvalid,
    RequestTooLarge,
    CredentialInvalid,
    Forbidden,
    NotAuthorized,
    PolicyBlocked,
    PolicyInvalidRequest,
    /// 读取器按编译器策略拒绝；携带编译器的 `Reason`，审计落它的变体名。
    PolicyRejected(CompilerReason),
    PolicySchema,
    LifecycleBlocked,
    NotFound,
    InvalidState,
    Conflict,
    ReaderRowLimit,
    ReaderByteLimit,
    ResponseByteLimit,
    BackendFailed,
    CatalogUnavailable,
    Timeout,
    Cancelled,
}

impl Reason {
    /// 判定性质决定的结果，不随 HTTP 状态码变化。
    pub fn outcome(self) -> &'static str {
        match self {
            Self::Forbidden | Self::NotAuthorized => "denied",
            Self::CredentialInvalid => "unauthenticated",
            Self::InvalidRequest
            | Self::SemanticInvalid
            | Self::RequestTooLarge
            | Self::PolicyBlocked
            | Self::PolicyInvalidRequest
            | Self::PolicyRejected(_)
            | Self::PolicySchema
            | Self::ResponseByteLimit
            | Self::NotFound
            | Self::InvalidState
            | Self::LifecycleBlocked
            | Self::Conflict => "rejected",
            Self::ReaderRowLimit
            | Self::ReaderByteLimit
            | Self::BackendFailed
            | Self::CatalogUnavailable => "failed",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
        }
    }

    /// 判定所属的类别：授权、认证、校验、状态或执行。
    pub fn error_class(self) -> &'static str {
        match self {
            Self::Forbidden | Self::NotAuthorized => "authz",
            Self::CredentialInvalid => "authn",
            Self::InvalidRequest
            | Self::SemanticInvalid
            | Self::RequestTooLarge
            | Self::PolicyBlocked
            | Self::PolicyInvalidRequest
            | Self::PolicyRejected(_)
            | Self::PolicySchema
            | Self::ResponseByteLimit => "validation",
            Self::NotFound | Self::InvalidState | Self::LifecycleBlocked | Self::Conflict => {
                "state"
            }
            Self::ReaderRowLimit
            | Self::ReaderByteLimit
            | Self::BackendFailed
            | Self::CatalogUnavailable
            | Self::Timeout
            | Self::Cancelled => "execution",
        }
    }

    /// 判定原因名：静态原因取变体名的 snake_case，编译器策略拒绝取编译器 `Reason` 的变体名。
    pub fn label(self) -> String {
        match self {
            Self::InvalidRequest => "invalid_request".into(),
            Self::SemanticInvalid => "semantic_invalid".into(),
            Self::RequestTooLarge => "request_too_large".into(),
            Self::CredentialInvalid => "credential_invalid".into(),
            Self::Forbidden => "forbidden".into(),
            Self::NotAuthorized => "not_authorized".into(),
            Self::PolicyBlocked => "policy_blocked".into(),
            Self::PolicyInvalidRequest => "policy_invalid_request".into(),
            Self::PolicyRejected(reason) => format!("{reason:?}"),
            Self::PolicySchema => "policy_schema".into(),
            Self::LifecycleBlocked => "lifecycle_blocked".into(),
            Self::NotFound => "not_found".into(),
            Self::InvalidState => "invalid_state".into(),
            Self::Conflict => "conflict".into(),
            Self::ReaderRowLimit => "reader_row_limit".into(),
            Self::ReaderByteLimit => "reader_byte_limit".into(),
            Self::ResponseByteLimit => "response_byte_limit".into(),
            Self::BackendFailed => "backend_failed".into(),
            Self::CatalogUnavailable => "catalog_unavailable".into(),
            Self::Timeout => "timeout".into(),
            Self::Cancelled => "cancelled".into(),
        }
    }

    /// 落盘取值：`<outcome>:<error_class>:<原因变体名>:<error_code>`，四段都可机器解析。
    pub fn audit(self, code: &str) -> String {
        format!(
            "{}:{}:{}:{}",
            self.outcome(),
            self.error_class(),
            self.label(),
            code
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Invalid,
    InvalidSql,
    InvalidQuery,
    DdlSyntax(usize),
    RetirementBlocked {
        publication: bool,
        dependency: bool,
        query: bool,
    },
    Unauthorized,
    Forbidden,
    NotFound,
    /// 授权拒绝，对外仍按 404 返回：模型不在主体的 access 列表，或跨工作区访问。
    NotAuthorized,
    /// 内部可区分信号：模型对主体不可见（被授权隐藏或按不存在处理）。
    /// 仅供新 definition 端点通过专用 helper 使用；对外仍按 404 返回，
    /// 现有路径继续使用精确的 `NotFound` / `NotAuthorized`。
    HiddenNotFound,
    /// 资源已退役，对外同样按 404 返回。
    Retired,
    Conflict,
    TooLarge,
    /// 受管读取器的结果行数超限。
    ReaderRowLimit,
    /// 受管读取器的结果字节数超限。
    ReaderByteLimit,
    /// 成功响应体超过请求上限。
    ResponseByteLimit,
    Model,
    Binding,
    /// 策略拒绝；`Reason` 区分目录策略闸门与读取器的三种拒绝。
    Policy(Reason),
    Breaking,
    Review,
    Backend,
    Timeout,
    Cancelled,
    Unavailable,
}

impl Error {
    /// 判定原因；每个变体都有对应原因，失败事件不会只带错误码。
    pub fn reason(self) -> Reason {
        match self {
            Self::Invalid => Reason::InvalidRequest,
            Self::InvalidSql
            | Self::InvalidQuery
            | Self::DdlSyntax(_)
            | Self::Model
            | Self::Binding => Reason::SemanticInvalid,
            Self::RetirementBlocked { .. } | Self::Breaking | Self::Review => {
                Reason::LifecycleBlocked
            }
            Self::Unauthorized => Reason::CredentialInvalid,
            Self::Forbidden => Reason::Forbidden,
            Self::NotFound => Reason::NotFound,
            Self::NotAuthorized => Reason::NotAuthorized,
            Self::HiddenNotFound => Reason::NotAuthorized,
            Self::Retired => Reason::InvalidState,
            Self::Conflict => Reason::Conflict,
            Self::TooLarge => Reason::RequestTooLarge,
            Self::ReaderRowLimit => Reason::ReaderRowLimit,
            Self::ReaderByteLimit => Reason::ReaderByteLimit,
            Self::ResponseByteLimit => Reason::ResponseByteLimit,
            Self::Policy(reason) => reason,
            Self::Backend => Reason::BackendFailed,
            Self::Timeout => Reason::Timeout,
            Self::Cancelled => Reason::Cancelled,
            Self::Unavailable => Reason::CatalogUnavailable,
        }
    }
}

pub fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= 63
        && matches!(bytes.next(), Some(b'a'..=b'z' | b'_'))
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn parse_request<'de, Body: Deserialize<'de>>(bytes: &'de [u8]) -> Result<Body, Error> {
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(Error::TooLarge);
    }
    let mut parser = serde_json::Deserializer::from_slice(bytes);
    let value = metric_compiler::contract::object(&mut parser).map_err(|_| Error::Invalid)?;
    parser.end().map_err(|_| Error::Invalid)?;
    Ok(value)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    database: Database,
    sources: Vec<Source>,
    identities: Vec<Identity>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Database {
    port: u16,
    user: String,
    dbname: String,
    #[serde(default)]
    host: Host,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    workspace: String,
    id: String,
    version: i64,
    table: Table,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    workspace: String,
    actor: String,
    token: String,
    write: bool,
    #[serde(default, deserialize_with = "access")]
    access: Option<Access>,
    #[serde(default, deserialize_with = "metric_compiler::contract::object")]
    managed: Grants,
    sources: BTreeSet<String>,
}

fn access<'de, Data: serde::Deserializer<'de>>(data: Data) -> Result<Option<Access>, Data::Error> {
    metric_compiler::contract::object(data).map(Some)
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Access {
    models: Vec<String>,
    discover: bool,
    read: bool,
    objects: Vec<ObjectGrant>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObjectGrant {
    id: String,
    #[serde(default)]
    reference: bool,
    #[serde(default)]
    discover: bool,
    #[serde(default)]
    describe: bool,
    #[serde(default)]
    history: bool,
}

fn valid_id(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok_and(|id| !id.is_nil() && id.to_string() == value)
}

impl Access {
    fn valid(&self) -> bool {
        let mut ids = BTreeSet::new();
        self.models.iter().all(|name| valid_name(name))
            && self.objects.iter().all(|grant| {
                (grant.discover || grant.describe || (grant.reference && !grant.history))
                    && valid_id(&grant.id)
                    && ids.insert(&grant.id)
            })
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Grants {
    register: bool,
    publish: bool,
    rollback: bool,
    execute: bool,
    sql: bool,
    dynamic_sql: bool,
    historical: bool,
    cancel_others: bool,
    revoke: bool,
    audit: bool,
    recover: bool,
    retire: bool,
    sync: bool,
    external: bool,
}

struct Principal {
    cursors: store::managed::Cursors,
    workspace: String,
    actor: String,
    write: bool,
    access: Option<Access>,
    managed: Grants,
    sources: BTreeSet<String>,
}

impl Principal {
    fn model(&self, name: &str) -> Result<(), Error> {
        if self
            .access
            .as_ref()
            .is_some_and(|access| !access.models.iter().any(|model| model == name))
        {
            // 授权拒绝对外仍按 404 返回，审计里必须记为 denied + authz。
            return Err(Error::NotAuthorized);
        }
        Ok(())
    }

    fn definition(&self, name: &str) -> Result<(), Error> {
        self.model(name)?;
        if self.access.as_ref().is_some_and(|access| !access.read) {
            return Err(Error::Forbidden);
        }
        Ok(())
    }

    /// 新 definition 端点专用：把 `model()` 的不可见结果转成内部可区分的 `HiddenNotFound`。
    /// `Principal::model` 本身与现有调用方（store/graph/lifecycle/evolution）保持精确变体不变，
    /// `definition()` 的 403 `Forbidden` 不经过这里。
    #[allow(dead_code)]
    pub(crate) fn hidden_model(&self, name: &str) -> Result<(), Error> {
        match self.model(name) {
            Ok(()) => Ok(()),
            Err(Error::NotFound) | Err(Error::NotAuthorized) => Err(Error::HiddenNotFound),
            Err(error) => Err(error),
        }
    }
}

pub struct Directory {
    namespaces: bool,
    lifecycle: bool,
    registry: bool,
    database: tokio_postgres::Config,
    identities: BTreeMap<[u8; 32], Arc<Principal>>,
    planners: Arc<tokio::sync::Semaphore>,
    sources: BTreeMap<(String, String, i64), Table>,
    external: sync::Registry,
}

impl Directory {
    pub fn new(config: &str, password: &str) -> Result<Self, Error> {
        let config: Config = serde_json::from_str(config).map_err(|_| Error::Invalid)?;
        let address = config.database.host.loopback().ok_or(Error::Invalid)?;
        Self::build(config, password, address)
    }

    pub async fn configured(
        config: &str,
        secret: &str,
        resolver: &mut Resolver,
    ) -> Result<Self, Error> {
        let config: Config = serde_json::from_str(config).map_err(|_| Error::Invalid)?;
        let address = resolver
            .resolve(&config.database.host)
            .await
            .map_err(|_| Error::Invalid)?;
        Self::build(config, secret, address)
    }

    fn build(config: Config, password: &str, address: Address) -> Result<Self, Error> {
        let database = config.database;
        if database.port == 0
            || !valid_name(&database.user)
            || !valid_name(&database.dbname)
            || password.is_empty()
            || config.identities.is_empty()
        {
            return Err(Error::Invalid);
        }
        let mut connection = tokio_postgres::Config::new();
        connection
            .host(address.ip().to_string())
            .port(database.port)
            .user(database.user)
            .password(password)
            .dbname(database.dbname)
            .connect_timeout(Duration::from_secs(3))
            .options("-c statement_timeout=5000 -c lock_timeout=2000 -c search_path=pg_catalog -c timezone=UTC -c datestyle=ISO");
        let mut sources = BTreeMap::new();
        for source in config.sources {
            if !valid_name(&source.workspace)
                || !valid_name(&source.id)
                || source.version < 1
                || sources
                    .insert((source.workspace, source.id, source.version), source.table)
                    .is_some()
            {
                return Err(Error::Invalid);
            }
        }
        let mut identities = BTreeMap::new();
        let mut actors = BTreeSet::new();
        for identity in config.identities {
            if !valid_name(&identity.workspace)
                || !valid_name(&identity.actor)
                || !actors.insert((identity.workspace.clone(), identity.actor.clone()))
                || !identity
                    .sources
                    .iter()
                    .all(|id| valid_name(id) || valid_id(id))
                || identity
                    .access
                    .as_ref()
                    .is_some_and(|access| !access.valid())
                || !(32..=128).contains(&identity.token.len())
                || !identity
                    .token
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric())
            {
                return Err(Error::Invalid);
            }
            let digest = Sha256::digest(identity.token).into();
            let principal = Principal {
                cursors: Default::default(),
                workspace: identity.workspace,
                actor: identity.actor,
                write: identity.write,
                access: identity.access,
                managed: identity.managed,
                sources: identity.sources,
            };
            if identities.insert(digest, Arc::new(principal)).is_some() {
                return Err(Error::Invalid);
            }
        }
        Ok(Self {
            namespaces: false,
            lifecycle: false,
            registry: false,
            database: connection,
            identities,
            sources,
            planners: Arc::new(tokio::sync::Semaphore::new(4)),
            external: sync::Registry::default(),
        })
    }

    fn authenticate(&self, token: &str) -> Result<&Arc<Principal>, Error> {
        let digest: [u8; 32] = Sha256::digest(token).into();
        self.identities.get(&digest).ok_or(Error::Unauthorized)
    }

    pub fn session(self: &Arc<Self>, token: &str) -> Result<Session, Error> {
        let identity = self.authenticate(token)?;
        Ok(Session {
            directory: Arc::clone(self),
            principal: Arc::clone(identity),
        })
    }
}

#[derive(Clone)]
pub struct Session {
    directory: Arc<Directory>,
    principal: Arc<Principal>,
}
