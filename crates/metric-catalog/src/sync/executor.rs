//! 作业执行者：按阶段调用适配器，每一步先持久化再推进。所有写入都经 `work` 复核租约。

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::time::Instant;
use tokio_postgres::Client;

use super::{Halt, Lease, Registered};
use crate::Directory;
use crate::provider::{
    Capabilities, CatalogProvider, Change, ChangePage, IdentityMode, MAX_CURSOR_BYTES, Normalized,
    ObjectKey, ObjectRecord, Page, ProviderContext, ProviderError, Reaction, Site, backoff,
    canonical, identity, page_within, path, reaction, segment,
};
use crate::store::external::work::{self, Detail, Listing, Meter, Spent, Staged, State, Task};
use crate::store::external::{Block, marker};

const HEARTBEAT: Duration = Duration::from_secs(20);
const MAX_KINDS: usize = 32;
const MAX_KIND_BYTES: usize = 64;

/// 在后台驱动一个已取得租约的作业。等待者断开不影响它。
pub(crate) fn spawn(directory: Arc<Directory>, entry: Arc<Registered>, lease: Lease) {
    tokio::spawn(async move {
        run(&directory, &entry, lease).await;
        directory.external.reached("stopped").await;
        entry.wake.notify_waiters();
    });
}

async fn run(directory: &Arc<Directory>, entry: &Arc<Registered>, lease: Lease) {
    let Ok(mut client) = directory.connect().await else {
        return;
    };
    let Ok(state) = work::load(&mut client, &lease).await else {
        let _ = directory.reap_sync(&lease.workspace, &lease.instance).await;
        return;
    };
    let mut runner = Runner {
        directory: Arc::clone(directory),
        entry: Arc::clone(entry),
        lease,
        client,
        state,
    };
    if let Err(halt) = runner.drive().await {
        runner.close(halt).await;
    }
}

enum Request<'a> {
    Capabilities,
    Namespaces(&'a [String], Option<&'a [u8]>),
    Objects(&'a [String], Option<&'a [u8]>),
    Object(&'a ObjectKey),
    Changes(&'a [u8], Option<&'a [u8]>),
}

enum Reply {
    Capabilities(Capabilities),
    Namespaces(Page<String>),
    Objects(Page<ObjectRecord>),
    Object(Box<ObjectRecord>),
    Changes(ChangePage),
}

async fn send(
    provider: &dyn CatalogProvider,
    context: &ProviderContext,
    request: &Request<'_>,
) -> Result<Reply, ProviderError> {
    Ok(match *request {
        Request::Capabilities => Reply::Capabilities(provider.capabilities(context).await?),
        Request::Namespaces(parent, cursor) => Reply::Namespaces(
            provider
                .list_namespaces(context, Some(parent), cursor)
                .await?,
        ),
        Request::Objects(namespace, cursor) => {
            Reply::Objects(provider.list_objects(context, namespace, cursor).await?)
        }
        Request::Object(key) => Reply::Object(Box::new(provider.get_object(context, key).await?)),
        Request::Changes(watermark, cursor) => {
            Reply::Changes(provider.changes_since(context, watermark, cursor).await?)
        }
    })
}

fn malformed() -> Halt {
    Halt::untrusted("malformed")
}

fn broken() -> Halt {
    Halt::failed("storage_unavailable")
}

fn page(marker: String) -> Meter {
    Meter {
        marker,
        pages: 1,
        details: 0,
        probes: 0,
    }
}

fn count(bytes: usize) -> i64 {
    i64::try_from(bytes).unwrap_or(i64::MAX)
}

/// 游标与水位：非空且不超过上限。
fn bounded(token: Option<&Vec<u8>>) -> bool {
    token.is_none_or(|token| !token.is_empty() && token.len() <= MAX_CURSOR_BYTES)
}

/// 同一扫描内一次分页请求的摘要，用于循环检测。
fn turn(operation: &str, target: &str, cursor: Option<&[u8]>) -> String {
    let mut hash = Sha256::new();
    hash.update(operation);
    hash.update([0]);
    hash.update(target);
    hash.update([u8::from(cursor.is_some())]);
    hash.update(cursor.unwrap_or_default());
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// 响应大小的估算：全部文本字段的字节数。
fn weight(record: &ObjectRecord) -> usize {
    let text = |value: &Option<String>| value.as_ref().map_or(0, String::len);
    record.namespace.iter().map(String::len).sum::<usize>()
        + record.kind.len()
        + record.name.len()
        + text(&record.id)
        + text(&record.version)
        + text(&record.definition)
        + record
            .fields
            .iter()
            .flatten()
            .map(|field| field.name.len() + field.native_type.len() + 8)
            .sum::<usize>()
        + record
            .dependencies
            .iter()
            .flatten()
            .flatten()
            .map(String::len)
            .sum::<usize>()
}

fn seen(found: Normalized) -> Staged {
    Staged {
        identity: found.identity,
        namespace: found.namespace,
        name: found.name,
        outcome: "seen",
        digest: Some(found.digest.to_vec()),
        payload: Some(found.payload),
        contract: found.contract.map(|contract| contract.to_vec()),
        partial: found.partial,
        unknown: found.unknown,
        width: found.width,
        duplicates: 0,
        conflict: false,
    }
}

fn hide(target: &str, reason: &'static str, reset: bool) -> Block {
    Block {
        scope: "identity",
        target: target.to_owned(),
        reason,
        reset,
    }
}

/// 页内按身份折叠：保留首个摘要、重复数与粘性冲突位，规则与跨页合并一致。
#[derive(Default)]
struct Fold {
    rows: Vec<Staged>,
    index: BTreeMap<String, usize>,
    blocks: Vec<Block>,
}

impl Fold {
    fn push(&mut self, row: Staged) {
        let Some(old) = self
            .index
            .get(&row.identity)
            .and_then(|at| self.rows.get_mut(*at))
        else {
            self.index.insert(row.identity.clone(), self.rows.len());
            self.rows.push(row);
            return;
        };
        let both = old.outcome == "seen" && row.outcome == "seen";
        old.duplicates += 1;
        old.conflict |= row.conflict || old.outcome != row.outcome || old.digest != row.digest;
        if old.outcome == "seen" {
            old.outcome = row.outcome;
        }
        if !both {
            old.digest = None;
            old.payload = None;
            old.contract = None;
        }
    }
}

struct Runner {
    directory: Arc<Directory>,
    entry: Arc<Registered>,
    lease: Lease,
    client: Client,
    state: State,
}

impl Runner {
    async fn reached(&self, point: &str) {
        self.directory.external.reached(point).await;
    }

    /// 等待期间保持心跳；注册变更或取消的唤醒也立即复核租约。
    async fn tend<T>(&mut self, future: impl Future<Output = T>) -> Result<T, Halt> {
        let entry = Arc::clone(&self.entry);
        tokio::pin!(future);
        let mut beat = tokio::time::interval_at(Instant::now() + HEARTBEAT, HEARTBEAT);
        loop {
            tokio::select! {
                value = &mut future => return Ok(value),
                _ = beat.tick() => {}
                () = entry.wake.notified() => {}
            }
            self.reached("heartbeat").await;
            work::renew(&mut self.client, &self.lease).await?;
        }
    }

    /// 一次适配器调用。调用前登记在途位置并预扣配额；只有暂时错误、限流与单次超时
    /// 在原位置有限重试，其余错误交回调用方按位置处理。
    async fn call(
        &mut self,
        request: Request<'_>,
        meter: &Meter,
    ) -> Result<Result<Reply, ProviderError>, Halt> {
        let entry = Arc::clone(&self.entry);
        let limits = &entry.instance;
        let single = Duration::from_secs(u64::try_from(limits.call_timeout).unwrap_or(1));
        let mut attempt = 0u32;
        loop {
            self.reached("precall").await;
            let left = work::precall(&mut self.client, &self.lease, limits, meter).await?;
            let until = Instant::now() + left;
            let context = ProviderContext {
                instance: limits.id.clone(),
                generation: entry.generation,
                scope: limits.scope.clone(),
                page_size: limits.page_size,
                timeout: single.min(left),
                attempt,
            };
            let reply = {
                let exchange = send(&*entry.provider, &context, &request);
                self.tend(tokio::time::timeout(context.timeout, exchange))
                    .await?
            };
            let (category, error) = match reply {
                Ok(Ok(reply)) => return Ok(Ok(reply)),
                Ok(Err(error)) if !error.retryable() => return Ok(Err(error)),
                Ok(Err(error)) => (error.category(), error),
                Err(_) => ("timeout", ProviderError::Transient),
            };
            attempt += 1;
            if i64::from(attempt) > limits.max_retries {
                return Err(Halt::failed(category));
            }
            self.reached("retry").await;
            work::retry(&mut self.client, &self.lease, category).await?;
            let wait = backoff(error, attempt);
            if Instant::now() + wait >= until {
                return Err(Halt::failed("timeout"));
            }
            self.tend(tokio::time::sleep(wait)).await?;
        }
    }

    async fn drive(&mut self) -> Result<(), Halt> {
        loop {
            match self.state.phase.as_str() {
                "capabilities" => self.negotiate().await?,
                "namespaces" => self.list("namespace").await?,
                "objects" => self.list("objects").await?,
                "changes" => self.changes().await?,
                "details" => self.details().await?,
                "prepare" => self.prepare().await?,
                "commit" => {
                    self.reached("commit").await;
                    return work::commit(&mut self.client, &self.lease, &self.state).await;
                }
                _ => return Err(broken()),
            }
        }
    }

    async fn advance(&mut self, phase: &str) -> Result<(), Halt> {
        self.reached("stage").await;
        let limits = &self.entry.instance;
        work::advance(
            &mut self.client,
            &self.lease,
            limits,
            &mut self.state,
            phase,
        )
        .await
    }

    async fn negotiate(&mut self) -> Result<(), Halt> {
        let meter = Meter {
            marker: marker("instance", ""),
            pages: 0,
            details: 0,
            probes: 0,
        };
        let found = match self.call(Request::Capabilities, &meter).await? {
            Ok(Reply::Capabilities(found)) => found,
            Ok(_) => return Err(broken()),
            Err(error) => return Err(Halt::untrusted(error.category())),
        };
        let limits = &self.entry.instance;
        let stable = limits.identity_mode == IdentityMode::StableId;
        if !(found.listing && found.paging && found.details) || found.stable_ids != stable {
            return Err(Halt::untrusted("unsupported"));
        }
        let kinds = |kind: &String| segment(kind) && kind.len() <= MAX_KIND_BYTES;
        if found.kinds.len() > MAX_KINDS
            || !found.kinds.iter().all(kinds)
            || !bounded(found.watermark.as_ref())
        {
            return Err(malformed());
        }
        self.state.point.kinds = found.kinds.into_iter().collect();
        let spent = Spent {
            candidate: Some(found.watermark.filter(|_| found.incremental)),
            ..Spent::default()
        };
        self.reached("stage").await;
        work::negotiated(
            &mut self.client,
            &self.lease,
            limits,
            &mut self.state,
            found.incremental,
            spent,
        )
        .await
    }

    /// 逐个处理命名空间或对象列举任务；整轮重开后阶段改变，循环自然结束。
    async fn list(&mut self, kind: &'static str) -> Result<(), Halt> {
        let phase = self.state.phase.clone();
        while self.state.phase == phase {
            let scan = self.state.scan;
            let Some(task) = work::next(&self.client, &self.lease, scan, kind).await? else {
                let next = if kind == "namespace" {
                    "objects"
                } else {
                    "details"
                };
                return self.advance(next).await;
            };
            self.walk(kind, &task).await?;
        }
        Ok(())
    }

    async fn walk(&mut self, kind: &'static str, task: &Task) -> Result<(), Halt> {
        let namespace: Vec<String> = serde_json::from_str(&task.target).map_err(|_| broken())?;
        let site = if task.name.as_deref() == Some("root") {
            Site::Root
        } else {
            Site::Subtree
        };
        let meter = page(marker("prefix", &task.target));
        loop {
            let cursor = self.state.cursor.clone();
            let request = if kind == "namespace" {
                Request::Namespaces(&namespace, cursor.as_deref())
            } else {
                Request::Objects(&namespace, cursor.as_deref())
            };
            let reply = match self.call(request, &meter).await? {
                Ok(reply) => reply,
                Err(error) => return self.refused(error, site, &task.target).await,
            };
            let turn = turn(kind, &task.target, cursor.as_deref());
            let more = match reply {
                Reply::Namespaces(page) => self.children(task, &namespace, page, turn).await?,
                Reply::Objects(page) => {
                    let items = page.items.into_iter().map(Change::Upsert).collect();
                    let source = Source {
                        task: Some(task),
                        namespace: Some(&namespace),
                        candidate: None,
                        turn,
                    };
                    self.stage(source, items, page.next).await?
                }
                _ => return Err(broken()),
            };
            if !more {
                return Ok(());
            }
        }
    }

    /// 列举被拒、不可定位或游标过期。
    async fn refused(
        &mut self,
        error: ProviderError,
        site: Site,
        target: &str,
    ) -> Result<(), Halt> {
        match reaction(error, site) {
            Reaction::Isolate => {
                self.reached("block").await;
                let limits = &self.entry.instance;
                let state = &mut self.state;
                let reason = error.category();
                work::deny(&mut self.client, &self.lease, limits, state, target, reason).await
            }
            Reaction::Fallback => self.fallback(error).await,
            _ => Err(Halt::untrusted(error.category())),
        }
    }

    /// 同一作业内全量重列一次、增量转全量一次；再次发生即失败。
    async fn fallback(&mut self, error: ProviderError) -> Result<(), Halt> {
        let point = &self.state.point;
        let used = if self.state.full {
            point.relisted
        } else {
            point.fell_back
        };
        if used {
            return Err(Halt::failed(error.category()));
        }
        self.reached("stage").await;
        let limits = &self.entry.instance;
        let state = &mut self.state;
        work::restart(
            &mut self.client,
            &self.lease,
            limits,
            state,
            error.category(),
        )
        .await
    }

    async fn children(
        &mut self,
        task: &Task,
        parent: &[String],
        page: Page<String>,
        turn: String,
    ) -> Result<bool, Halt> {
        let limits = &self.entry.instance;
        let mut bytes = page.next.as_ref().map_or(0, Vec::len);
        let mut targets = BTreeSet::new();
        for item in &page.items {
            let mut child = parent.to_vec();
            child.push(item.clone());
            if !path(&child) {
                return Err(malformed());
            }
            bytes += item.len();
            targets.insert(canonical(&json!(child)));
        }
        if !page_within(limits, page.items.len(), bytes, page.next.as_deref()) {
            return Err(malformed());
        }
        let more = page.next.is_some();
        let listing = Listing {
            task: Some(task),
            next: page.next,
            turn: Some(turn),
            spent: Spent {
                bytes: count(bytes),
                ..Spent::default()
            },
        };
        let targets: Vec<String> = targets.into_iter().collect();
        self.reached("stage").await;
        let state = &mut self.state;
        work::children(
            &mut self.client,
            &self.lease,
            limits,
            state,
            listing,
            &targets,
        )
        .await?;
        Ok(more)
    }

    /// 校验并暂存一页对象或变更。负向证据与收缩先于暂存持久化。
    async fn stage(
        &mut self,
        source: Source<'_>,
        items: Vec<Change>,
        next: Option<Vec<u8>>,
    ) -> Result<bool, Halt> {
        let limits = &self.entry.instance;
        let mode = limits.identity_mode;
        let total = items.len();
        if !page_within(limits, total, 0, next.as_deref()) {
            return Err(malformed());
        }
        let kinds = &self.state.point.kinds;
        let mut fold = Fold::default();
        let mut bytes = next.as_ref().map_or(0, Vec::len);
        for item in items {
            match item {
                Change::Upsert(record) => {
                    bytes += weight(&record);
                    let inside = match source.namespace {
                        Some(namespace) => record.namespace == namespace,
                        None => limits.covers(&record.namespace),
                    };
                    if !inside || !kinds.contains(&record.kind) {
                        return Err(malformed());
                    }
                    match record.normalize(mode) {
                        Ok(found) => fold.push(seen(found)),
                        Err(crate::provider::Fault::Page) => return Err(malformed()),
                        Err(crate::provider::Fault::Object) => {
                            let (identity, namespace) =
                                record.locate(mode).map_err(|_| malformed())?;
                            fold.blocks.push(hide(&identity, "malformed", true));
                            fold.push(Staged::negative(
                                identity,
                                namespace,
                                record.name,
                                "malformed",
                            ));
                        }
                    }
                }
                Change::Delete(key) => {
                    bytes += key.name.len() + key.id.as_ref().map_or(0, String::len);
                    let id = match (mode, &key.id) {
                        (IdentityMode::StableId, Some(id)) => id,
                        (IdentityMode::StableId, None) => return Err(malformed()),
                        (IdentityMode::Name, _) => &key.name,
                    };
                    if source.namespace.is_some()
                        || !path(&key.namespace)
                        || !limits.covers(&key.namespace)
                        || !kinds.contains(&key.kind)
                        || !segment(&key.name)
                        || !segment(id)
                    {
                        return Err(malformed());
                    }
                    let identity = identity(&key.namespace, &key.kind, mode, id);
                    let namespace = canonical(&json!(key.namespace));
                    fold.blocks.push(hide(&identity, "deleted", true));
                    fold.push(Staged::negative(identity, namespace, key.name, "deleted"));
                }
            }
        }
        if !page_within(limits, total, bytes, next.as_deref()) {
            return Err(malformed());
        }
        let Fold { rows, blocks, .. } = fold;
        // 列表项只有在信息完整且部分可见时才可能比旧观测少；缺详情的项等详情结果。
        let complete: Vec<&Staged> = rows
            .iter()
            .filter(|row| row.outcome == "seen" && row.unknown.is_empty() && row.partial)
            .collect();
        if !(blocks.is_empty() && complete.is_empty()) {
            self.reached("block").await;
            let scan = self.state.scan;
            work::isolate(&mut self.client, &self.lease, scan, blocks, &complete).await?;
        }
        let more = next.is_some();
        let listing = Listing {
            task: source.task,
            next,
            turn: Some(source.turn),
            spent: Spent {
                bytes: count(bytes),
                candidate: source.candidate,
                ..Spent::default()
            },
        };
        self.reached("stage").await;
        let state = &mut self.state;
        work::stage(&mut self.client, &self.lease, limits, state, listing, &rows).await?;
        Ok(more)
    }

    async fn changes(&mut self) -> Result<(), Halt> {
        let Some(base) = self.state.base.clone() else {
            return self.fallback(ProviderError::Unsupported).await;
        };
        let meter = page(marker("instance", ""));
        while self.state.phase == "changes" {
            let cursor = self.state.cursor.clone();
            let request = Request::Changes(&base, cursor.as_deref());
            let page = match self.call(request, &meter).await? {
                Ok(Reply::Changes(page)) => page,
                Ok(_) => return Err(broken()),
                Err(error) => {
                    return match reaction(error, Site::Changes) {
                        Reaction::Fallback => self.fallback(error).await,
                        _ => Err(Halt::untrusted(error.category())),
                    };
                }
            };
            if !bounded(page.watermark.as_ref()) {
                return Err(malformed());
            }
            let source = Source {
                task: None,
                namespace: None,
                candidate: page.watermark.filter(|_| page.next.is_none()).map(Some),
                turn: turn("changes", "", cursor.as_deref()),
            };
            if !self.stage(source, page.items, page.next).await? {
                return self.advance("details").await;
            }
        }
        Ok(())
    }

    /// 补详情，再为可列举命名空间内未见的旧身份逐一探测。
    async fn details(&mut self) -> Result<(), Halt> {
        loop {
            let scan = self.state.scan;
            let Some(task) = work::next(&self.client, &self.lease, scan, "detail").await? else {
                break;
            };
            self.inspect(&task, false).await?;
        }
        if !self.state.point.seeded {
            self.reached("block").await;
            let limits = &self.entry.instance;
            work::seed(&mut self.client, &self.lease, limits, &mut self.state).await?;
        }
        loop {
            let scan = self.state.scan;
            let Some(task) = work::next(&self.client, &self.lease, scan, "probe").await? else {
                break;
            };
            self.inspect(&task, true).await?;
        }
        self.advance("prepare").await
    }

    async fn inspect(&mut self, task: &Task, probe: bool) -> Result<(), Halt> {
        let name = task.name.as_deref().unwrap_or_default();
        let key = ObjectKey::from_identity(&task.target, name).ok_or_else(broken)?;
        let namespace = canonical(&json!(key.namespace));
        let mode = self.entry.instance.identity_mode;
        let meter = Meter {
            marker: marker("identity", &task.target),
            pages: 0,
            details: i64::from(!probe),
            probes: i64::from(probe),
        };
        let negative = |outcome: &'static str| {
            Staged::negative(
                task.target.clone(),
                namespace.clone(),
                name.to_owned(),
                outcome,
            )
        };
        let mut bytes = 0;
        let (row, block) = match self.call(Request::Object(&key), &meter).await? {
            Ok(Reply::Object(record)) => {
                bytes = weight(&record);
                match record.normalize(mode) {
                    Ok(found) if found.identity == task.target => (seen(found), None),
                    _ => (negative("malformed"), Some(("malformed", true))),
                }
            }
            Ok(_) => return Err(broken()),
            Err(error) => match (reaction(error, Site::Object), probe) {
                (Reaction::Isolate, _) if error == ProviderError::PermissionDenied => {
                    (negative("denied"), Some((error.category(), true)))
                }
                (Reaction::Isolate, _) => (negative("malformed"), Some((error.category(), true))),
                (Reaction::Missing, true) => (negative("not_found"), Some(("absent", false))),
                (Reaction::Missing, false) => {
                    (negative("unverified"), Some(("detail_not_found", true)))
                }
                _ => return Err(Halt::untrusted(error.category())),
            },
        };
        let blocks: Vec<Block> = block
            .map(|(reason, reset)| hide(&task.target, reason, reset))
            .into_iter()
            .collect();
        let complete: Vec<&Staged> = Some(&row)
            .filter(|row| row.outcome == "seen")
            .into_iter()
            .collect();
        if !(blocks.is_empty() && complete.is_empty()) {
            self.reached("block").await;
            let scan = self.state.scan;
            work::isolate(&mut self.client, &self.lease, scan, blocks, &complete).await?;
        }
        let detail = Detail {
            task,
            row: &row,
            probe,
            bytes: count(bytes),
        };
        self.reached("stage").await;
        let limits = &self.entry.instance;
        work::detailed(&mut self.client, &self.lease, limits, &self.state, detail).await
    }

    async fn prepare(&mut self) -> Result<(), Halt> {
        loop {
            self.reached("prepare").await;
            let limits = &self.entry.instance;
            if work::prepare(&mut self.client, &self.lease, limits, &mut self.state).await? {
                break;
            }
        }
        self.reached("seal").await;
        let limits = &self.entry.instance;
        work::seal(&mut self.client, &self.lease, limits, &mut self.state).await
    }

    /// 记录失败终态。失权或截止已到时不写入，只请控制端回收；存储出错则重连再试一次。
    async fn close(&mut self, halt: Halt) {
        if let Halt::Failed {
            category,
            untrusted,
        } = halt
        {
            for _ in 0..2 {
                self.reached("fail").await;
                match self.record(category, untrusted).await {
                    Ok(()) => return,
                    Err(Halt::Lost) => break,
                    Err(Halt::Failed { .. }) => match self.directory.connect().await {
                        Ok(client) => self.client = client,
                        Err(_) => return,
                    },
                }
            }
        }
        let lease = &self.lease;
        let _ = self
            .directory
            .reap_sync(&lease.workspace, &lease.instance)
            .await;
    }

    async fn record(&mut self, category: &'static str, untrusted: bool) -> Result<(), Halt> {
        if untrusted {
            let scan = self.state.scan;
            work::distrust(&mut self.client, &self.lease, scan, category).await?;
        }
        work::fail(&mut self.client, &self.lease, category).await
    }
}

/// 一页暂存的来源：全量的对象列举任务，或增量变更。
struct Source<'a> {
    task: Option<&'a Task>,
    namespace: Option<&'a [String]>,
    candidate: Option<Option<Vec<u8>>>,
    turn: String,
}
