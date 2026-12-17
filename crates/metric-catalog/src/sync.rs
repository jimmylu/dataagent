//! 外部目录同步的目录层入口（059）。只依赖 `CatalogProvider`，不接触本地对象表。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::provider::{BoxFuture, CatalogProvider, ProviderInstance};
use crate::store::valid_key;
use crate::{Directory, Error, Session, valid_name};

mod executor;
pub(crate) mod transition;

/// 一次同步作业的可见摘要。不含对象名、游标或远端错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncRun {
    pub id: String,
    pub seq: i64,
    pub state: String,
    pub category: Option<String>,
    pub mode: String,
    pub phase: String,
    pub pages: i64,
    pub bytes: i64,
    pub objects: i64,
    pub duplicates: i64,
    pub probes: i64,
    pub details: i64,
    pub retries: i64,
    pub started_at: String,
    pub finished_at: Option<String>,
}

/// 实例的同步状态。运行期间 `last` 仍是序号最大的已结束作业。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncStatus {
    pub state: String,
    pub generation: i64,
    pub last: Option<SyncRun>,
    pub running: Option<SyncRun>,
    /// 已知待处理任务数；尚未枚举的部分不计。
    pub queue: Option<i64>,
    pub committed_at: Option<String>,
    pub full_at: Option<String>,
    pub drift: Option<i64>,
    /// 尚未被成功全量覆盖的隔离，按原因计数。
    pub blocks: BTreeMap<String, i64>,
    /// 已结束作业的错误类别计数。
    pub failures: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncEvent {
    pub seq: i64,
    pub created_at: String,
    pub run: Option<String>,
    pub actor: String,
    pub action: String,
    pub outcome: String,
    pub category: Option<String>,
    pub amount: i64,
}

/// 已提交索引中的一条外部引用。服务端只读投影，没有身份级入口；
/// 060/061 的读取入口必须先做本地授权，再只展示 `visible` 为真的描述。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalRef {
    pub ref_no: i64,
    pub identity: String,
    pub name: String,
    /// 已叠加实例级阻断后的状态。
    pub state: String,
    pub reason: Option<String>,
    pub observation: Option<i64>,
    pub digest: Option<String>,
    /// 仅在 `visible` 时给出。
    pub payload: Option<String>,
    pub observed_at: Option<String>,
    pub missing: i32,
    pub tombstone: bool,
    pub replaced: bool,
    pub blocked: bool,
    pub visible: bool,
}

/// 对调用者可见的一条外部描述。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalObject {
    pub ref_no: i64,
    pub name: String,
    pub observed_at: Option<String>,
    /// 规范化载荷；单条超过一页预算时为 `None`。
    pub payload: Option<String>,
}

/// 外部描述的一页。`snapshot` 是已提交作业的序号，翻页期间变化即冲突。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalPage {
    pub state: String,
    pub snapshot: i64,
    pub objects: Vec<ExternalObject>,
    /// 下一页的起点引用号；已读到末尾时为 `None`。
    pub next: Option<i64>,
}

/// 一页外部描述的载荷预算，留出客户端 256 KiB 应答上限内的包装余量。
const PAGE_BYTES: usize = 192 << 10;
/// 一次读取至多扫描的引用数；不可见引用也计入。
const PAGE_SCAN: usize = 10_000;
const SCAN_BATCH: i64 = 1000;

/// 测试用的写入点观察钩子。生产部署不设置。
#[doc(hidden)]
pub trait SyncHook: Send + Sync {
    fn reached<'a>(&'a self, point: &'a str) -> BoxFuture<'a, ()>;
}

pub(crate) struct Registered {
    pub(crate) instance: ProviderInstance,
    pub(crate) generation: i64,
    pub(crate) digest: [u8; 32],
    pub(crate) config: String,
    pub(crate) provider: Arc<dyn CatalogProvider>,
    pub(crate) wake: tokio::sync::Notify,
}

/// 执行者身份：作业、序号、纪元与固定的配置代次。
#[derive(Debug, Clone)]
pub(crate) struct Lease {
    pub(crate) workspace: String,
    pub(crate) instance: String,
    pub(crate) run: String,
    pub(crate) seq: i64,
    pub(crate) epoch: i64,
    pub(crate) holder: String,
    pub(crate) generation: i64,
    pub(crate) digest: [u8; 32],
    pub(crate) actor: String,
}

/// 执行者停止的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Halt {
    /// 已失权或截止已到：不再写入，也不补记失败，交控制端回收。
    Lost,
    Failed {
        category: &'static str,
        untrusted: bool,
    },
}

impl Halt {
    pub(crate) fn failed(category: &'static str) -> Self {
        Self::Failed {
            category,
            untrusted: false,
        }
    }

    pub(crate) fn untrusted(category: &'static str) -> Self {
        Self::Failed {
            category,
            untrusted: true,
        }
    }
}

impl From<tokio_postgres::Error> for Halt {
    fn from(error: tokio_postgres::Error) -> Self {
        Self::failed(match error.code().map(|code| code.code()) {
            Some("55P03") => "lock_timeout",
            Some("57014") => "db_timeout",
            _ => "storage_unavailable",
        })
    }
}

type Entries = BTreeMap<(String, String), Arc<Registered>>;

#[derive(Default)]
pub(crate) struct Registry {
    entries: Mutex<Entries>,
    hook: Mutex<Option<Arc<dyn SyncHook>>>,
}

impl Registry {
    pub(crate) fn find(&self, workspace: &str, instance: &str) -> Option<Arc<Registered>> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(workspace.to_owned(), instance.to_owned()))
            .cloned()
    }

    pub(crate) fn put(&self, workspace: &str, entry: Option<Arc<Registered>>, instance: &str) {
        let key = (workspace.to_owned(), instance.to_owned());
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let previous = match entry {
            Some(entry) => entries.insert(key, entry),
            None => entries.remove(&key),
        };
        if let Some(previous) = previous {
            previous.wake.notify_waiters();
        }
    }

    pub(crate) async fn reached(&self, point: &str) {
        let hook = self
            .hook
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(hook) = hook {
            hook.reached(point).await;
        }
    }
}

impl Directory {
    /// 登记或更新受信实例。配置摘要不变时幂等；否则须给出当前代次，代次加一并阻断旧描述。
    pub async fn register_provider(
        &self,
        workspace: &str,
        instance: ProviderInstance,
        expected: i64,
        provider: Arc<dyn CatalogProvider>,
    ) -> Result<i64, Error> {
        let instance = instance.validated()?;
        if !valid_name(workspace) || expected < 0 {
            return Err(Error::Invalid);
        }
        self.check_external().await?;
        let digest = instance.digest()?;
        let config = instance.canonical()?;
        let generation = self
            .enroll(workspace, &instance.id, expected, &digest, &config)
            .await?;
        let id = instance.id.clone();
        let entry = Arc::new(Registered {
            instance,
            generation,
            digest,
            config,
            provider,
            wake: tokio::sync::Notify::new(),
        });
        self.external.put(workspace, Some(entry), &id);
        Ok(generation)
    }

    /// 停用实例：替代运行作业并立即阻断全部旧描述。
    pub async fn retire_provider(&self, workspace: &str, instance: &str) -> Result<(), Error> {
        if !valid_name(workspace) || !valid_name(instance) {
            return Err(Error::Invalid);
        }
        self.disable(workspace, instance).await?;
        self.external.put(workspace, None, instance);
        Ok(())
    }

    /// 已提交索引的只读投影，按引用号升序，每次至多 1000 行。
    pub async fn external_refs(
        &self,
        workspace: &str,
        instance: &str,
        after: i64,
        limit: i64,
    ) -> Result<Vec<ExternalRef>, Error> {
        if !valid_name(workspace) || !valid_name(instance) || !(1..=1000).contains(&limit) {
            return Err(Error::Invalid);
        }
        let entry = self
            .external
            .find(workspace, instance)
            .ok_or(Error::NotFound)?;
        Ok(self
            .committed_refs(&entry, workspace, after, limit)
            .await?
            .refs)
    }

    #[doc(hidden)]
    pub fn sync_hook(&self, hook: Option<Arc<dyn SyncHook>>) {
        *self
            .external
            .hook
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = hook;
    }
}

impl Session {
    fn external(&self, instance: &str, audit: bool) -> Result<Arc<Registered>, Error> {
        let grants = &self.principal.managed;
        if !(grants.sync || audit && grants.audit) {
            return Err(Error::Forbidden);
        }
        if !valid_name(instance) {
            return Err(Error::Invalid);
        }
        self.directory
            .external
            .find(&self.principal.workspace, instance)
            .ok_or(Error::NotFound)
    }

    /// 登记作业并在后台驱动；返回作业号与状态，不等待完成。
    pub async fn start_sync(&self, instance: &str, key: &str) -> Result<SyncRun, Error> {
        let entry = self.external(instance, false);
        if !valid_key(key) && !matches!(entry, Err(Error::Forbidden)) {
            return Err(Error::Invalid);
        }
        let entry = entry?;
        let principal = &self.principal;
        let (run, lease) = self
            .directory
            .begin_sync(&entry, &principal.workspace, &principal.actor, key)
            .await?;
        if let Some(lease) = lease {
            executor::spawn(Arc::clone(&self.directory), entry, lease);
        }
        Ok(run)
    }

    /// 等待本操作者的作业结束并取回终态。等待者断开不影响作业。
    pub async fn wait_sync(&self, instance: &str, run: &str) -> Result<SyncRun, Error> {
        let entry = self.external(instance, false)?;
        let principal = &self.principal;
        // 读取要等实例行锁（最多 2 秒），而一次切换可以合法地持锁到 5 秒预算：
        // 连续三次不可用才放弃等待，单次锁等待超时不算存储故障。
        let mut misses = 0;
        loop {
            let found = self
                .directory
                .observe_sync(&principal.workspace, instance, &principal.actor, run)
                .await;
            let found = match found {
                Err(Error::Unavailable) if misses < 3 => {
                    misses += 1;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    continue;
                }
                other => other?,
            };
            misses = 0;
            if found.state != "running" {
                return Ok(found);
            }
            let _ = tokio::time::timeout(Duration::from_millis(250), entry.wake.notified()).await;
        }
    }

    /// 取消本操作者的运行作业；已结束的作业返回原结果。
    pub async fn cancel_sync(&self, instance: &str, run: &str) -> Result<SyncRun, Error> {
        let entry = self.external(instance, false)?;
        let principal = &self.principal;
        let found = self
            .directory
            .stop_sync(&principal.workspace, instance, &principal.actor, run)
            .await?;
        entry.wake.notify_waiters();
        Ok(found)
    }

    /// 读取本操作者的一次作业，不等待。
    pub async fn sync_run(&self, instance: &str, run: &str) -> Result<SyncRun, Error> {
        self.external(instance, false)?;
        let principal = &self.principal;
        self.directory
            .observe_sync(&principal.workspace, instance, &principal.actor, run)
            .await
    }

    /// 已提交且当前可见的外部描述，按引用号升序。需要 `external` 授权；
    /// 不可见、被隔离或实例不可信时对应描述不出现，也不给出原因。
    pub async fn external_objects(
        &self,
        instance: &str,
        after: i64,
        limit: i64,
        snapshot: Option<i64>,
    ) -> Result<ExternalPage, Error> {
        if !self.principal.managed.external {
            return Err(Error::Forbidden);
        }
        if !valid_name(instance)
            || after < 0
            || !(1..=100).contains(&limit)
            || snapshot.is_some_and(|seq| seq < 0)
        {
            return Err(Error::Invalid);
        }
        let workspace = &self.principal.workspace;
        let entry = self
            .directory
            .external
            .find(workspace, instance)
            .ok_or(Error::NotFound)?;
        let mut page = ExternalPage {
            state: String::new(),
            snapshot: 0,
            objects: Vec::new(),
            next: None,
        };
        let (mut cursor, mut expected, mut scanned, mut bytes) = (after, snapshot, 0, 0);
        loop {
            let batch = self
                .directory
                .committed_refs(&entry, workspace, cursor, SCAN_BATCH)
                .await?;
            if expected.is_some_and(|seq| seq != batch.seq) {
                return Err(Error::Conflict);
            }
            expected = Some(batch.seq);
            page.snapshot = batch.seq;
            page.state = batch.state.tag().to_owned();
            let exhausted = batch.refs.len() < SCAN_BATCH as usize;
            for found in batch.refs {
                if let (true, Some(payload)) = (found.visible, found.payload) {
                    let full = page.objects.len() as i64 == limit
                        || (!page.objects.is_empty() && bytes + payload.len() > PAGE_BYTES);
                    if full {
                        page.next = Some(cursor);
                        return Ok(page);
                    }
                    let payload = (payload.len() <= PAGE_BYTES).then_some(payload);
                    bytes += payload.as_ref().map_or(0, String::len);
                    page.objects.push(ExternalObject {
                        ref_no: found.ref_no,
                        name: found.name,
                        observed_at: found.observed_at,
                        payload,
                    });
                }
                cursor = found.ref_no;
                scanned += 1;
            }
            if exhausted {
                return Ok(page);
            }
            if scanned >= PAGE_SCAN {
                page.next = Some(cursor);
                return Ok(page);
            }
        }
    }

    pub async fn sync_status(&self, instance: &str) -> Result<SyncStatus, Error> {
        let entry = self.external(instance, true)?;
        self.directory
            .instance_status(&entry, &self.principal.workspace)
            .await
    }

    /// 脱敏审计，按事件序号升序，每次 1—100 行。
    pub async fn sync_events(
        &self,
        instance: &str,
        after: i64,
        limit: i64,
    ) -> Result<Vec<SyncEvent>, Error> {
        if !self.principal.managed.audit {
            return Err(Error::Forbidden);
        }
        if !valid_name(instance) || after < 0 || !(1..=100).contains(&limit) {
            return Err(Error::Invalid);
        }
        self.directory
            .external
            .find(&self.principal.workspace, instance)
            .ok_or(Error::NotFound)?;
        self.directory
            .audit_events(&self.principal.workspace, instance, after, limit)
            .await
    }
}
