//! 进程内脚本化目录服务：内存世界模型、按操作与目标匹配的规则、调用记录与异步屏障。
//! 游标是偏移量文本；规则按登记顺序匹配，用尽即失效。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use metric_catalog::provider::{
    BoxFuture, Capabilities, CatalogProvider, Change, ChangePage, Field, ObjectKey, ObjectRecord,
    Page, ProviderContext, ProviderError, Visibility, canonical,
};
use serde_json::json;
use tokio::sync::Semaphore;

/// 异步屏障：调用到达后停住，测试放行后继续正常应答。
pub struct Gate {
    arrived: Semaphore,
    release: Semaphore,
}

impl Gate {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            arrived: Semaphore::new(0),
            release: Semaphore::new(0),
        })
    }

    /// 等到一次调用停在屏障上。
    pub async fn arrived(&self) {
        if let Ok(permit) = self.arrived.acquire().await {
            permit.forget();
        }
    }

    pub fn release(&self) {
        self.release.add_permits(1);
    }

    pub async fn hold(&self) {
        self.arrived.add_permits(1);
        if let Ok(permit) = self.release.acquire().await {
            permit.forget();
        }
    }
}

#[derive(Clone)]
pub enum Raw {
    Namespaces(Page<String>),
    Objects(Page<ObjectRecord>),
    Object(ObjectRecord),
    Changes(ChangePage),
}

#[derive(Clone)]
pub enum Action {
    Fail(ProviderError),
    Pause(Arc<Gate>),
    /// 永不返回，直到调用方放弃。
    Hang,
    /// 原样应答，绕过世界模型。
    Reply(Box<Raw>),
}

impl Action {
    pub fn reply(raw: Raw) -> Self {
        Self::Reply(Box::new(raw))
    }
}

struct Rule {
    operation: &'static str,
    target: Option<String>,
    left: usize,
    action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub operation: &'static str,
    pub target: String,
    pub cursor: Option<Vec<u8>>,
    pub attempt: u32,
}

struct Entry {
    listed: ObjectRecord,
    detail: Option<Result<ObjectRecord, ProviderError>>,
}

#[derive(Default)]
struct World {
    capabilities: Capabilities,
    /// 父路径到子命名空间名，按登记顺序。根路径也在其中。
    namespaces: BTreeMap<Vec<String>, Vec<String>>,
    objects: BTreeMap<Vec<String>, Vec<Entry>>,
    changes: Vec<ChangePage>,
    rules: Vec<Rule>,
    calls: Vec<Call>,
}

pub struct Script(Mutex<World>);

/// 完整可见的表对象，字段为 `(名称, 类型)`。
pub fn table(
    namespace: &[&str],
    name: &str,
    id: Option<&str>,
    fields: &[(&str, &str)],
) -> ObjectRecord {
    ObjectRecord {
        namespace: namespace.iter().map(|part| (*part).to_owned()).collect(),
        kind: "table".to_owned(),
        name: name.to_owned(),
        id: id.map(str::to_owned),
        version: Some("1".to_owned()),
        fields: Some(
            fields
                .iter()
                .zip(0u32..)
                .map(|((name, native), position)| Field {
                    name: (*name).to_owned(),
                    native_type: (*native).to_owned(),
                    nullable: true,
                    position,
                })
                .collect(),
        ),
        definition: Some(String::new()),
        dependencies: Some(Vec::new()),
        unknown: Default::default(),
        visibility: Visibility::Full,
    }
}

/// 列表摘要：不带字段、定义与依赖，需要补详情。
pub fn summary(record: &ObjectRecord) -> ObjectRecord {
    ObjectRecord {
        fields: None,
        definition: None,
        dependencies: None,
        unknown: ["definition", "dependencies", "fields"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        ..record.clone()
    }
}

pub fn offset(value: usize) -> Vec<u8> {
    value.to_string().into_bytes()
}

fn start(cursor: Option<&[u8]>) -> Result<usize, ProviderError> {
    match cursor {
        None => Ok(0),
        Some(cursor) => std::str::from_utf8(cursor)
            .ok()
            .and_then(|text| text.parse().ok())
            .ok_or(ProviderError::CursorExpired),
    }
}

fn slice<Item: Clone>(
    items: &[Item],
    cursor: Option<&[u8]>,
    size: i64,
) -> Result<Page<Item>, ProviderError> {
    let from = start(cursor)?;
    let size = usize::try_from(size).map_err(|_| ProviderError::Malformed)?;
    let end = items.len().min(from.saturating_add(size));
    Ok(Page {
        items: items.get(from..end).unwrap_or_default().to_vec(),
        next: (end < items.len()).then(|| offset(end)),
    })
}

impl Script {
    pub fn new(capabilities: Capabilities) -> Arc<Self> {
        Arc::new(Self(Mutex::new(World {
            capabilities,
            ..World::default()
        })))
    }

    /// 全量必需能力齐备、只有表类型的默认能力。
    pub fn capabilities(stable_ids: bool) -> Capabilities {
        Capabilities {
            kinds: ["table".to_owned()].into_iter().collect(),
            listing: true,
            paging: true,
            details: true,
            stable_ids,
            ..Capabilities::default()
        }
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_capabilities(&self, capabilities: Capabilities) {
        self.world().capabilities = capabilities;
    }

    /// 登记路径；首段作为根，逐级补齐父子关系。
    pub fn namespace(&self, path: &[&str]) {
        let mut world = self.world();
        let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
        for depth in 1..=path.len() {
            let Some((name, parent)) = path.get(..depth).and_then(<[String]>::split_last) else {
                continue;
            };
            world
                .namespaces
                .entry(path.get(..depth).unwrap_or_default().to_vec())
                .or_default();
            if !parent.is_empty() {
                let children = world.namespaces.entry(parent.to_vec()).or_default();
                if !children.contains(name) {
                    children.push(name.clone());
                }
            }
        }
    }

    /// 移除命名空间及其下全部内容。
    pub fn drop_namespace(&self, path: &[&str]) {
        let mut world = self.world();
        let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
        world.namespaces.retain(|key, _| !key.starts_with(&path));
        world.objects.retain(|key, _| !key.starts_with(&path));
        if let Some((name, parent)) = path.split_last()
            && let Some(children) = world.namespaces.get_mut(parent)
        {
            children.retain(|child| child != name);
        }
    }

    /// 追加一个列表项，不去重；用于构造重复与冲突。
    pub fn push(&self, record: ObjectRecord) {
        let mut world = self.world();
        world
            .objects
            .entry(record.namespace.clone())
            .or_default()
            .push(Entry {
                listed: record,
                detail: None,
            });
    }

    /// 按（命名空间，类型，名称）新增或替换。
    pub fn put(&self, record: ObjectRecord) {
        self.remove(&record.namespace, &record.name);
        self.push(record);
    }

    pub fn remove(&self, namespace: &[String], name: &str) {
        let mut world = self.world();
        if let Some(entries) = world.objects.get_mut(namespace) {
            entries.retain(|entry| entry.listed.name != name);
        }
    }

    /// 指定 `get_object` 对该名称的应答；列表仍返回原摘要。
    pub fn detail(
        &self,
        namespace: &[&str],
        name: &str,
        reply: Result<ObjectRecord, ProviderError>,
    ) {
        let mut world = self.world();
        let namespace: Vec<String> = namespace.iter().map(|part| (*part).to_owned()).collect();
        for entry in world.objects.entry(namespace).or_default() {
            if entry.listed.name == name {
                entry.detail = Some(reply.clone());
            }
        }
    }

    pub fn set_changes(&self, pages: Vec<ChangePage>) {
        self.world().changes = pages;
    }

    /// 登记一条规则：`target` 为空匹配该操作的任何目标，命中 `times` 次后失效。
    pub fn rule(
        &self,
        operation: &'static str,
        target: Option<&str>,
        times: usize,
        action: Action,
    ) {
        self.world().rules.push(Rule {
            operation,
            target: target.map(str::to_owned),
            left: times,
            action,
        });
    }

    pub fn clear_rules(&self) {
        self.world().rules.clear();
    }

    pub fn calls(&self) -> Vec<Call> {
        self.world().calls.clone()
    }

    pub fn count(&self, operation: &str) -> usize {
        self.world()
            .calls
            .iter()
            .filter(|call| call.operation == operation)
            .count()
    }

    pub fn forget(&self) {
        self.world().calls.clear();
    }

    async fn enter(
        &self,
        context: &ProviderContext,
        operation: &'static str,
        target: &str,
        cursor: Option<&[u8]>,
    ) -> Result<Option<Raw>, ProviderError> {
        let action = {
            let mut world = self.world();
            world.calls.push(Call {
                operation,
                target: target.to_owned(),
                cursor: cursor.map(<[u8]>::to_vec),
                attempt: context.attempt,
            });
            world
                .rules
                .iter_mut()
                .find(|rule| {
                    rule.left > 0
                        && rule.operation == operation
                        && rule
                            .target
                            .as_deref()
                            .is_none_or(|expected| expected == target)
                })
                .map(|rule| {
                    rule.left -= 1;
                    rule.action.clone()
                })
        };
        match action {
            None => Ok(None),
            Some(Action::Fail(error)) => Err(error),
            Some(Action::Hang) => std::future::pending().await,
            Some(Action::Reply(raw)) => Ok(Some(*raw)),
            Some(Action::Pause(gate)) => {
                gate.hold().await;
                Ok(None)
            }
        }
    }
}

/// 命名空间路径在规则与调用记录中的写法。
pub fn target(path: &[&str]) -> String {
    canonical(&json!(path))
}

impl CatalogProvider for Script {
    fn capabilities<'a>(
        &'a self,
        context: &'a ProviderContext,
    ) -> BoxFuture<'a, Result<Capabilities, ProviderError>> {
        Box::pin(async move {
            self.enter(context, "capabilities", "", None).await?;
            Ok(self.world().capabilities.clone())
        })
    }

    fn list_namespaces<'a>(
        &'a self,
        context: &'a ProviderContext,
        parent: Option<&'a [String]>,
        cursor: Option<&'a [u8]>,
    ) -> BoxFuture<'a, Result<Page<String>, ProviderError>> {
        Box::pin(async move {
            let parent = parent.unwrap_or_default();
            let target = canonical(&json!(parent));
            match self.enter(context, "namespaces", &target, cursor).await? {
                Some(Raw::Namespaces(page)) => return Ok(page),
                Some(_) => return Err(ProviderError::Malformed),
                None => {}
            }
            let world = self.world();
            let children = world
                .namespaces
                .get(parent)
                .ok_or(ProviderError::NotFound)?;
            slice(children, cursor, context.page_size)
        })
    }

    fn list_objects<'a>(
        &'a self,
        context: &'a ProviderContext,
        namespace: &'a [String],
        cursor: Option<&'a [u8]>,
    ) -> BoxFuture<'a, Result<Page<ObjectRecord>, ProviderError>> {
        Box::pin(async move {
            let target = canonical(&json!(namespace));
            match self.enter(context, "objects", &target, cursor).await? {
                Some(Raw::Objects(page)) => return Ok(page),
                Some(_) => return Err(ProviderError::Malformed),
                None => {}
            }
            let world = self.world();
            if !world.namespaces.contains_key(namespace) {
                return Err(ProviderError::NotFound);
            }
            let listed: Vec<ObjectRecord> = world
                .objects
                .get(namespace)
                .map(|entries| entries.iter().map(|entry| entry.listed.clone()).collect())
                .unwrap_or_default();
            slice(&listed, cursor, context.page_size)
        })
    }

    fn get_object<'a>(
        &'a self,
        context: &'a ProviderContext,
        key: &'a ObjectKey,
    ) -> BoxFuture<'a, Result<ObjectRecord, ProviderError>> {
        Box::pin(async move {
            let target = key.id.as_deref().unwrap_or(&key.name);
            match self.enter(context, "object", target, None).await? {
                Some(Raw::Object(record)) => return Ok(record),
                Some(_) => return Err(ProviderError::Malformed),
                None => {}
            }
            let world = self.world();
            let entry = world
                .objects
                .get(&key.namespace)
                .into_iter()
                .flatten()
                .find(|entry| {
                    entry.listed.kind == key.kind
                        && match &key.id {
                            Some(id) => entry.listed.id.as_ref() == Some(id),
                            None => entry.listed.name == key.name,
                        }
                })
                .ok_or(ProviderError::NotFound)?;
            match &entry.detail {
                Some(reply) => reply.clone(),
                None => Ok(entry.listed.clone()),
            }
        })
    }

    fn changes_since<'a>(
        &'a self,
        context: &'a ProviderContext,
        watermark: &'a [u8],
        cursor: Option<&'a [u8]>,
    ) -> BoxFuture<'a, Result<ChangePage, ProviderError>> {
        Box::pin(async move {
            let target = String::from_utf8_lossy(watermark).into_owned();
            match self.enter(context, "changes", &target, cursor).await? {
                Some(Raw::Changes(page)) => return Ok(page),
                Some(_) => return Err(ProviderError::Malformed),
                None => {}
            }
            let world = self.world();
            if !world.capabilities.incremental {
                return Err(ProviderError::Unsupported);
            }
            let at = start(cursor)?;
            let mut page = world.changes.get(at).cloned().unwrap_or(ChangePage {
                items: Vec::new(),
                next: None,
                watermark: Some(watermark.to_vec()),
            });
            page.next = (at + 1 < world.changes.len()).then(|| offset(at + 1));
            Ok(page)
        })
    }
}

/// 变更页的简写。
pub fn upsert(record: ObjectRecord) -> Change {
    Change::Upsert(record)
}

pub fn delete(record: &ObjectRecord) -> Change {
    Change::Delete(ObjectKey {
        namespace: record.namespace.clone(),
        kind: record.kind.clone(),
        id: record.id.clone(),
        name: record.name.clone(),
    })
}
