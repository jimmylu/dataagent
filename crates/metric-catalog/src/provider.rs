//! 外部目录只读适配接口（059）。适配器只交付观测，不接触本地存储。

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::{Error, valid_name};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// 游标与水位的字节上限。
pub const MAX_CURSOR_BYTES: usize = 4096;
/// 单页响应的字节上限。
pub const MAX_PAGE_BYTES: usize = 4 << 20;
/// 单个对象规范化载荷的字节上限。
pub const MAX_OBJECT_BYTES: usize = 256 << 10;
const MAX_SEGMENT_BYTES: usize = 255;
const MAX_DEPTH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityMode {
    StableId,
    Name,
}

impl IdentityMode {
    pub(crate) fn tag(self) -> &'static str {
        match self {
            Self::StableId => "stable_id",
            Self::Name => "name",
        }
    }
}

fn page_size() -> i64 {
    200
}
fn call_timeout() -> i64 {
    10
}
fn job_deadline() -> i64 {
    1800
}
fn max_pages() -> i64 {
    10_000
}
fn max_bytes() -> i64 {
    256 << 20
}
fn max_objects() -> i64 {
    50_000
}
fn max_retries() -> i64 {
    3
}
fn stale_after() -> i64 {
    86_400
}
fn confirm_runs() -> i64 {
    2
}
fn revision() -> i64 {
    1
}

/// 一个受信适配器实例的配置。由服务端组装，不含秘密正文。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderInstance {
    pub id: String,
    pub kind: String,
    pub scope: Vec<Vec<String>>,
    pub identity_mode: IdentityMode,
    #[serde(default = "page_size")]
    pub page_size: i64,
    #[serde(default = "call_timeout")]
    pub call_timeout: i64,
    #[serde(default = "job_deadline")]
    pub job_deadline: i64,
    #[serde(default = "max_pages")]
    pub max_pages: i64,
    #[serde(default = "max_bytes")]
    pub max_bytes: i64,
    #[serde(default = "max_objects")]
    pub max_objects: i64,
    #[serde(default = "max_objects")]
    pub max_probes: i64,
    #[serde(default = "max_retries")]
    pub max_retries: i64,
    #[serde(default = "stale_after")]
    pub stale_after: i64,
    #[serde(default = "confirm_runs")]
    pub missing_confirm_runs: i64,
    pub credential_ref: String,
    pub tls_roots: BTreeSet<String>,
    pub allowed_hosts: BTreeSet<String>,
    /// 服务端绑定修订号；凭据轮换等不改变其他字段的变化用它升代。
    #[serde(default = "revision")]
    pub revision: i64,
    /// 远端绑定的摘要（64 位小写十六进制），由服务端按端点等不在本结构内的配置计算。
    /// 未设置时不进入规范文本，059 登记的实例摘要不变。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<String>,
}

fn alias(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn host(value: &str) -> bool {
    (1..=253).contains(&value.len())
        && value.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

pub(crate) fn segment(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_SEGMENT_BYTES && !value.chars().any(char::is_control)
}

pub(crate) fn path(value: &[String]) -> bool {
    (1..=MAX_DEPTH).contains(&value.len()) && value.iter().all(|part| segment(part))
}

impl ProviderInstance {
    /// 解析并校验配置；范围根按字节排序去重。
    pub fn parse(config: &str) -> Result<Self, Error> {
        serde_json::from_str::<Self>(config)
            .map_err(|_| Error::Invalid)?
            .validated()
    }

    pub fn validated(mut self) -> Result<Self, Error> {
        self.scope.sort();
        self.scope.dedup();
        let valid = valid_name(&self.id)
            && !self.kind.is_empty()
            && self.kind.len() <= 64
            && !self.kind.chars().any(char::is_control)
            && !self.scope.is_empty()
            && self.scope.iter().all(|root| path(root))
            && (1..=1000).contains(&self.page_size)
            && (1..=60).contains(&self.call_timeout)
            && (1..=7200).contains(&self.job_deadline)
            && self.call_timeout <= self.job_deadline
            && (1..=10_000).contains(&self.max_pages)
            && (1..=256 << 20).contains(&self.max_bytes)
            && (1..=50_000).contains(&self.max_objects)
            && (1..=50_000).contains(&self.max_probes)
            && (0..=5).contains(&self.max_retries)
            && (3600..=30 * 86_400).contains(&self.stale_after)
            && self.missing_confirm_runs == 2
            && alias(&self.credential_ref)
            && !self.tls_roots.is_empty()
            && self.tls_roots.iter().all(|root| alias(root))
            && !self.allowed_hosts.is_empty()
            && self.allowed_hosts.iter().all(|name| host(name))
            && self.revision >= 1
            && self.binding.as_deref().is_none_or(|binding| {
                binding.len() == 64
                    && binding
                        .bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            });
        if valid { Ok(self) } else { Err(Error::Invalid) }
    }

    /// 规范化配置文本，摘要覆盖除代次外的全部字段。
    pub(crate) fn canonical(&self) -> Result<String, Error> {
        serde_json::to_value(self)
            .map(|value| canonical(&value))
            .map_err(|_| Error::Unavailable)
    }

    pub fn digest(&self) -> Result<[u8; 32], Error> {
        Ok(Sha256::digest(self.canonical()?).into())
    }

    /// 路径是否落在某个授权根之内，按段比较。
    pub fn covers(&self, namespace: &[String]) -> bool {
        self.scope.iter().any(|root| namespace.starts_with(root))
    }
}

/// 无空白、键按字节升序的 JSON 文本。
pub fn canonical(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let items: Vec<_> = items.iter().map(canonical).collect();
            format!("[{}]", items.join(","))
        }
        Value::Object(entries) => {
            let mut keys: Vec<_> = entries.keys().collect();
            keys.sort();
            let items: Vec<_> = keys
                .into_iter()
                .map(|key| {
                    format!(
                        "{}:{}",
                        Value::String(key.clone()),
                        canonical(&entries[key])
                    )
                })
                .collect();
            format!("{{{}}}", items.join(","))
        }
        other => other.to_string(),
    }
}

/// 每次调用由引擎生成，不含凭据、主机或代理。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderContext {
    pub instance: String,
    pub generation: i64,
    pub scope: Vec<Vec<String>>,
    pub page_size: i64,
    /// 本次调用的时限。
    pub timeout: Duration,
    /// 重试序号，首次为 0。
    pub attempt: u32,
}

/// 未声明的能力视为不支持。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub kinds: BTreeSet<String>,
    pub listing: bool,
    pub paging: bool,
    pub details: bool,
    pub stable_ids: bool,
    pub versions: bool,
    pub definitions: bool,
    pub incremental: bool,
    /// 能覆盖本轮列举开始后变更的起始水位。
    pub watermark: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<Item> {
    pub items: Vec<Item>,
    /// 为空表示末页。
    pub next: Option<Vec<u8>>,
}

/// 一页是否在限额内：条数不超过页大小，估算字节不超过单页上限，游标非空且不超过上限。
pub fn page_within(
    limits: &ProviderInstance,
    items: usize,
    bytes: usize,
    next: Option<&[u8]>,
) -> bool {
    i64::try_from(items).is_ok_and(|items| items <= limits.page_size)
        && bytes <= MAX_PAGE_BYTES
        && next.is_none_or(|next| !next.is_empty() && next.len() <= MAX_CURSOR_BYTES)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Full,
    Partial,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub native_type: String,
    pub nullable: bool,
    pub position: u32,
}

/// 对象摘要与详情共用。缺失的字段、定义或依赖用 `None` 表示并进入 `unknown`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectRecord {
    pub namespace: Vec<String>,
    pub kind: String,
    pub name: String,
    pub id: Option<String>,
    pub version: Option<String>,
    pub fields: Option<Vec<Field>>,
    pub definition: Option<String>,
    pub dependencies: Option<Vec<Vec<String>>>,
    pub unknown: BTreeSet<String>,
    pub visibility: Visibility,
}

/// `get_object` 的目标：稳定 ID 或名称路径。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectKey {
    pub namespace: Vec<String>,
    pub kind: String,
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Upsert(ObjectRecord),
    Delete(ObjectKey),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangePage {
    pub items: Vec<Change>,
    pub next: Option<Vec<u8>>,
    /// 末页给出的新水位。
    pub watermark: Option<Vec<u8>>,
}

/// 与传输无关的八类适配器错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderError {
    Auth,
    PermissionDenied,
    NotFound,
    CursorExpired,
    /// 远端建议的等待秒数。
    RateLimited(u16),
    Transient,
    Malformed,
    Unsupported,
}

impl ProviderError {
    pub fn category(self) -> &'static str {
        match self {
            Self::Auth => "auth",
            Self::PermissionDenied => "permission_denied",
            Self::NotFound => "not_found",
            Self::CursorExpired => "cursor_expired",
            Self::RateLimited(_) => "rate_limited",
            Self::Transient => "transient",
            Self::Malformed => "malformed",
            Self::Unsupported => "unsupported",
        }
    }

    /// 只有暂时类错误在原位置重试。
    pub fn retryable(self) -> bool {
        matches!(self, Self::Transient | Self::RateLimited(_))
    }
}

/// 第 `retry` 次重试（从 1 起）前的等待：1、2、4、8、16 秒，限流取与远端建议的较大值。
pub fn backoff(error: ProviderError, retry: u32) -> Duration {
    let base = 1u64 << retry.clamp(1, 5).saturating_sub(1);
    match error {
        ProviderError::RateLimited(hint) => Duration::from_secs(base.max(u64::from(hint))),
        _ => Duration::from_secs(base),
    }
}

pub trait CatalogProvider: Send + Sync {
    fn capabilities<'a>(
        &'a self,
        context: &'a ProviderContext,
    ) -> BoxFuture<'a, Result<Capabilities, ProviderError>>;

    /// 返回父命名空间下的子命名空间名（单段）。
    fn list_namespaces<'a>(
        &'a self,
        context: &'a ProviderContext,
        parent: Option<&'a [String]>,
        cursor: Option<&'a [u8]>,
    ) -> BoxFuture<'a, Result<Page<String>, ProviderError>>;

    /// 只列该命名空间自身的对象。
    fn list_objects<'a>(
        &'a self,
        context: &'a ProviderContext,
        namespace: &'a [String],
        cursor: Option<&'a [u8]>,
    ) -> BoxFuture<'a, Result<Page<ObjectRecord>, ProviderError>>;

    fn get_object<'a>(
        &'a self,
        context: &'a ProviderContext,
        key: &'a ObjectKey,
    ) -> BoxFuture<'a, Result<ObjectRecord, ProviderError>>;

    /// 可选的增量读取，默认不支持。
    fn changes_since<'a>(
        &'a self,
        _context: &'a ProviderContext,
        _watermark: &'a [u8],
        _cursor: Option<&'a [u8]>,
    ) -> BoxFuture<'a, Result<ChangePage, ProviderError>> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }
}

/// 对象无法规范化时的定位：单个对象可遮挡，其余按页畸形处理。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Object,
    Page,
}

const PARTS: [&str; 3] = ["definition", "dependencies", "fields"];

/// 引擎计算的规范化结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Normalized {
    pub identity: String,
    pub namespace: String,
    pub name: String,
    pub payload: String,
    pub digest: [u8; 32],
    /// 有序字段合同的摘要；字段未知时为空。
    pub contract: Option<[u8; 32]>,
    pub partial: bool,
    pub unknown: String,
    pub width: i32,
}

/// 身份键：`[命名空间段, 类型, 身份方案, 稳定 ID 或原名]`。
pub fn identity(namespace: &[String], kind: &str, mode: IdentityMode, key: &str) -> String {
    canonical(&json!([namespace, kind, mode.tag(), key]))
}

impl ObjectKey {
    /// 由身份键还原；`name` 为最近一次观测到的名称。
    pub fn from_identity(identity: &str, name: &str) -> Option<Self> {
        let (namespace, kind, scheme, key): (Vec<String>, String, String, String) =
            serde_json::from_str(identity).ok()?;
        let stable = scheme == "stable_id";
        Some(Self {
            namespace,
            kind,
            id: stable.then(|| key.clone()),
            name: if stable { name.to_owned() } else { key },
        })
    }
}

pub(crate) fn scheme(identity: &str) -> Option<IdentityMode> {
    let (_, _, scheme, _): (Vec<String>, String, String, String) =
        serde_json::from_str(identity).ok()?;
    match scheme.as_str() {
        "stable_id" => Some(IdentityMode::StableId),
        "name" => Some(IdentityMode::Name),
        _ => None,
    }
}

impl ObjectRecord {
    /// 固定投影的规范化载荷。
    pub fn payload(&self) -> Result<String, Fault> {
        Ok(self.normalize(IdentityMode::Name)?.payload)
    }

    /// 身份键与命名空间键。无法定位的对象按页畸形处理。
    pub fn locate(&self, mode: IdentityMode) -> Result<(String, String), Fault> {
        if !path(&self.namespace) || !segment(&self.kind) || !segment(&self.name) {
            return Err(Fault::Page);
        }
        let key = match (mode, &self.id) {
            (IdentityMode::StableId, Some(id)) if segment(id) => id.as_str(),
            (IdentityMode::StableId, _) => return Err(Fault::Page),
            (IdentityMode::Name, _) => self.name.as_str(),
        };
        Ok((
            identity(&self.namespace, &self.kind, mode, key),
            canonical(&json!(self.namespace)),
        ))
    }

    pub fn normalize(&self, mode: IdentityMode) -> Result<Normalized, Fault> {
        let short = |value: &str| segment(value);
        let (identity, namespace) = self.locate(mode)?;
        if self.id.as_deref().is_some_and(|id| !short(id))
            || self
                .version
                .as_deref()
                .is_some_and(|version| !short(version))
        {
            return Err(Fault::Object);
        }
        let mut unknown = self.unknown.clone();
        for (part, missing) in [
            ("definition", self.definition.is_none()),
            ("dependencies", self.dependencies.is_none()),
            ("fields", self.fields.is_none()),
        ] {
            if !missing && unknown.contains(part) {
                return Err(Fault::Object);
            }
            if missing {
                unknown.insert(part.to_owned());
            }
        }
        if unknown.iter().any(|part| !PARTS.contains(&part.as_str())) {
            return Err(Fault::Object);
        }
        let mut contract = None;
        let mut width = 0;
        let fields = match &self.fields {
            None => Value::Null,
            Some(fields) => {
                let mut ordered: Vec<_> = fields.iter().collect();
                ordered.sort_by_key(|field| field.position);
                if ordered
                    .windows(2)
                    .any(|pair| pair[0].position == pair[1].position)
                    || ordered
                        .iter()
                        .any(|field| !short(&field.name) || field.native_type.is_empty())
                {
                    return Err(Fault::Object);
                }
                let items: Vec<_> = ordered
                    .iter()
                    .map(|field| {
                        json!({"name":field.name,"nullable":field.nullable,
                            "position":field.position,"type":field.native_type})
                    })
                    .collect();
                width = i32::try_from(items.len()).map_err(|_| Fault::Page)?;
                let value = Value::Array(items);
                contract = Some(Sha256::digest(canonical(&value)).into());
                value
            }
        };
        let dependencies = match &self.dependencies {
            None => Value::Null,
            Some(paths) => {
                if paths.iter().any(|item| !path(item)) {
                    return Err(Fault::Object);
                }
                let mut texts: BTreeSet<String> = BTreeSet::new();
                for item in paths {
                    texts.insert(canonical(&json!(item)));
                }
                Value::Array(
                    texts
                        .iter()
                        .filter_map(|text| serde_json::from_str(text).ok())
                        .collect(),
                )
            }
        };
        let mut body = Map::new();
        body.insert("definition".into(), json!(self.definition));
        body.insert("dependencies".into(), dependencies);
        body.insert("fields".into(), fields);
        body.insert("id".into(), json!(self.id));
        body.insert("kind".into(), json!(self.kind));
        body.insert("name".into(), json!(self.name));
        body.insert("namespace".into(), json!(self.namespace));
        body.insert("unknown".into(), json!(unknown));
        body.insert("version".into(), json!(self.version));
        body.insert("visibility".into(), json!(self.visibility));
        let payload = canonical(&Value::Object(body));
        if payload.len() > MAX_OBJECT_BYTES {
            return Err(Fault::Page);
        }
        Ok(Normalized {
            identity,
            namespace,
            name: self.name.clone(),
            digest: Sha256::digest(&payload).into(),
            payload,
            contract,
            partial: self.visibility == Visibility::Partial,
            unknown: unknown.into_iter().collect::<Vec<_>>().join(","),
            width,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceState {
    Fresh,
    Stale,
    Expired,
    NeverSynced,
    Untrusted,
}

impl InstanceState {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::Stale => "stale",
            Self::Expired => "expired",
            Self::NeverSynced => "never_synced",
            Self::Untrusted => "untrusted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefState {
    Active,
    Unverified,
    PermissionDenied,
    Review,
    Absent,
    Deleted,
    OutOfScope,
    IdentityChanged,
}

impl RefState {
    pub const ALL: [Self; 8] = [
        Self::Active,
        Self::Unverified,
        Self::PermissionDenied,
        Self::Review,
        Self::Absent,
        Self::Deleted,
        Self::OutOfScope,
        Self::IdentityChanged,
    ];

    pub fn tag(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Unverified => "unverified",
            Self::PermissionDenied => "permission_denied",
            Self::Review => "review",
            Self::Absent => "absent",
            Self::Deleted => "deleted",
            Self::OutOfScope => "out_of_scope",
            Self::IdentityChanged => "identity_changed",
        }
    }

    pub fn parse(tag: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.tag() == tag)
    }
}

/// 外部描述是否可以展示。060/061 的读取入口必须先做本地授权，再使用该判定。
pub fn visible(instance: InstanceState, reference: RefState, blocked: bool, current: bool) -> bool {
    matches!(instance, InstanceState::Fresh | InstanceState::Stale)
        && reference == RefState::Active
        && !blocked
        && current
}

/// 引擎处理适配器错误的方式，按调用位置区分。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    /// 原位置有限重试，耗尽后作业失败，旧索引保留。
    Retry,
    /// 停止作业并阻断整个实例。
    Untrusted,
    /// 隔离子树或对象，作业继续。
    Isolate,
    /// 记为缺席证据，不能直接断定删除。
    Missing,
    /// 按阶段有界回退。
    Fallback,
}

/// 调用位置：授权根、子树列举、对象详情或探测、增量读取、能力协商。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    Capabilities,
    Root,
    Subtree,
    Object,
    Changes,
}

pub fn reaction(error: ProviderError, site: Site) -> Reaction {
    use ProviderError as E;
    match (error, site) {
        (E::Transient | E::RateLimited(_), _) => Reaction::Retry,
        (E::Auth, _) => Reaction::Untrusted,
        (E::PermissionDenied | E::NotFound, Site::Capabilities | Site::Root | Site::Changes) => {
            Reaction::Untrusted
        }
        (E::PermissionDenied, Site::Subtree | Site::Object) => Reaction::Isolate,
        (E::NotFound, Site::Subtree) => Reaction::Isolate,
        (E::NotFound, Site::Object) => Reaction::Missing,
        (E::CursorExpired, Site::Root | Site::Subtree | Site::Changes) => Reaction::Fallback,
        (E::CursorExpired, _) => Reaction::Untrusted,
        (E::Malformed, Site::Object) => Reaction::Isolate,
        (E::Malformed, _) => Reaction::Untrusted,
        (E::Unsupported, Site::Changes) => Reaction::Fallback,
        (E::Unsupported, _) => Reaction::Untrusted,
    }
}
