//! 执行者的写入事务。每个事务先锁实例行并按数据库时钟复核租约，
//! 条件不符即整笔放弃；事务总预算 5 秒，锁等待至多 2 秒。

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio_postgres::types::ToSql;
use tokio_postgres::{Client, Row, Transaction};

use super::{Block, Stamp, block, event, lock};
use crate::provider::{IdentityMode, ProviderInstance, RefState};
use crate::sync::transition::{
    Entry, Evidence, Frame, Pointer, Prior, Reach, carry, create, shrunk,
};
use crate::sync::{Halt, Lease};

const BUDGET: u128 = 5000;
const BATCH: i64 = 500;

/// 小检查点：只有阶段内的位置与一次性回退标记，游标与候选水位另列。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Checkpoint {
    pub(crate) kinds: Vec<String>,
    pub(crate) relisted: bool,
    pub(crate) fell_back: bool,
    pub(crate) seeded: bool,
    pub(crate) carried: bool,
    pub(crate) refs: i64,
    pub(crate) staged: i64,
    pub(crate) written: i64,
    pub(crate) drift: i64,
    pub(crate) mark: i64,
}

/// 作业在内存中的进度，与作业行保持一致。
#[derive(Debug, Clone)]
pub(crate) struct State {
    pub(crate) full: bool,
    pub(crate) phase: String,
    pub(crate) scan: i32,
    pub(crate) cursor: Option<Vec<u8>>,
    /// 上次提交的增量水位。
    pub(crate) base: Option<Vec<u8>>,
    pub(crate) point: Checkpoint,
}

#[derive(Debug, Clone)]
pub(crate) struct Task {
    pub(crate) position: i64,
    pub(crate) target: String,
    pub(crate) name: Option<String>,
}

/// 暂存的一行观测。
#[derive(Debug, Clone)]
pub(crate) struct Staged {
    pub(crate) identity: String,
    pub(crate) namespace: String,
    pub(crate) name: String,
    pub(crate) outcome: &'static str,
    pub(crate) digest: Option<Vec<u8>>,
    pub(crate) payload: Option<String>,
    pub(crate) contract: Option<Vec<u8>>,
    pub(crate) partial: bool,
    pub(crate) unknown: String,
    pub(crate) width: i32,
    pub(crate) duplicates: i64,
    pub(crate) conflict: bool,
}

impl Staged {
    pub(crate) fn negative(
        identity: String,
        namespace: String,
        name: String,
        outcome: &'static str,
    ) -> Self {
        Self {
            identity,
            namespace,
            name,
            outcome,
            digest: None,
            payload: None,
            contract: None,
            partial: false,
            unknown: String::new(),
            width: 0,
            duplicates: 0,
            conflict: false,
        }
    }

    fn pointer(&self) -> Option<Pointer> {
        Some(Pointer {
            id: 0,
            digest: self.digest.clone()?,
            partial: self.partial,
            unknown: self.unknown.clone(),
            width: self.width,
            contract: self.contract.clone(),
        })
    }
}

/// 一个带预算的执行者事务。
pub(crate) struct Unit<'a> {
    transaction: Transaction<'a>,
    started: Instant,
    cap: u128,
    pub(crate) block_seq: i64,
    /// 复核时作业截止的剩余时间。
    pub(crate) left: Duration,
}

impl<'a> Unit<'a> {
    /// 开启事务，锁实例行，复核全部作业条件并续期。
    pub(crate) async fn open(client: &'a mut Client, lease: &Lease) -> Result<Unit<'a>, Halt> {
        let started = Instant::now();
        let transaction = client.transaction().await?;
        let row = lock(&transaction, &lease.workspace, &lease.instance)
            .await?
            .ok_or(Halt::Lost)?;
        if !row.enabled
            || row.generation != lease.generation
            || row.digest.as_deref() != Some(&lease.digest[..])
            || row.current.as_deref() != Some(lease.run.as_str())
            || row.last_seq != lease.seq
            || row.committed_seq >= lease.seq
            || row.epoch != lease.epoch
        {
            return Err(Halt::Lost);
        }
        let renewed = transaction
            .query_opt(
                "UPDATE metric.sync_runs
                 SET lease_until=least(clock_timestamp()+interval '90 seconds',deadline)
                 WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid AND state='running'
                   AND run_seq=$4 AND lease_epoch=$5 AND holder=$6::text::uuid AND generation=$7
                   AND config_digest=$8 AND lease_until > clock_timestamp()
                   AND deadline > clock_timestamp()
                 RETURNING (extract(epoch FROM deadline-clock_timestamp())*1000)::bigint",
                &[
                    &lease.workspace,
                    &lease.instance,
                    &lease.run,
                    &lease.seq,
                    &lease.epoch,
                    &lease.holder,
                    &lease.generation,
                    &&lease.digest[..],
                ],
            )
            .await?
            .ok_or(Halt::Lost)?;
        let left = u64::try_from(renewed.try_get::<_, i64>(0)?).unwrap_or(0);
        Ok(Self {
            transaction,
            started,
            cap: BUDGET.min(u128::from(left)),
            block_seq: row.block_seq,
            left: Duration::from_millis(left),
        })
    }

    /// 把下一条语句限制在事务剩余预算内。
    async fn limit(&self) -> Result<(), Halt> {
        let spent = self.started.elapsed().as_millis();
        if spent >= self.cap {
            return Err(Halt::failed("db_timeout"));
        }
        if self.cap == BUDGET && spent < 100 {
            return Ok(());
        }
        let left = self.cap - spent;
        self.transaction
            .batch_execute(&format!(
                "SET LOCAL statement_timeout={left}; SET LOCAL lock_timeout={}",
                left.min(2000)
            ))
            .await?;
        Ok(())
    }

    async fn query(&self, sql: &str, values: &[&(dyn ToSql + Sync)]) -> Result<Vec<Row>, Halt> {
        self.limit().await?;
        Ok(self.transaction.query(sql, values).await?)
    }

    async fn execute(&self, sql: &str, values: &[&(dyn ToSql + Sync)]) -> Result<u64, Halt> {
        self.limit().await?;
        Ok(self.transaction.execute(sql, values).await?)
    }

    async fn one(&self, sql: &str, values: &[&(dyn ToSql + Sync)]) -> Result<Row, Halt> {
        self.limit().await?;
        Ok(self.transaction.query_one(sql, values).await?)
    }

    pub(crate) async fn commit(self) -> Result<(), Halt> {
        self.limit().await?;
        Ok(self.transaction.commit().await?)
    }

    async fn event(
        &self,
        lease: &Lease,
        action: &str,
        outcome: &str,
        category: Option<&str>,
        amount: i64,
    ) -> Result<(), Halt> {
        self.limit().await?;
        Ok(event(
            &self.transaction,
            &stamp(lease),
            action,
            outcome,
            category,
            amount,
        )
        .await?)
    }

    async fn isolate(&self, lease: &Lease, scan: i32, blocks: Vec<Block>) -> Result<(), Halt> {
        self.limit().await?;
        let origin = format!("{}/{scan}", lease.run);
        let stamp = stamp(lease);
        Ok(block(&self.transaction, &stamp, lease.generation, &origin, blocks).await?)
    }

    /// 写回进度并清除在途标记；累计字节或对象超限则放弃。
    async fn progress(
        &self,
        lease: &Lease,
        state: &State,
        limits: &ProviderInstance,
        spent: &Spent,
    ) -> Result<i64, Halt> {
        let point =
            serde_json::to_string(&state.point).map_err(|_| Halt::failed("storage_unavailable"))?;
        let mode = if state.full { "full" } else { "incremental" };
        let row = self
            .one(
                "UPDATE metric.sync_runs SET mode=$4,phase=$5,scan_id=$6,cursor=$7,checkpoint=$8,
                     bytes=bytes+$9,objects=objects+$10,duplicates=duplicates+$11,inflight=NULL,
                     candidate=CASE WHEN $12 THEN $13 ELSE candidate END
                 WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid
                 RETURNING bytes,objects,pages+details+probes",
                &[
                    &lease.workspace,
                    &lease.instance,
                    &lease.run,
                    &mode,
                    &state.phase,
                    &state.scan,
                    &state.cursor,
                    &point,
                    &spent.bytes,
                    &spent.objects,
                    &spent.duplicates,
                    &spent.candidate.is_some(),
                    &spent.candidate.clone().flatten(),
                ],
            )
            .await?;
        if row.try_get::<_, i64>(0)? > limits.max_bytes
            || row.try_get::<_, i64>(1)? > limits.max_objects
        {
            return Err(Halt::failed("resource_limit"));
        }
        Ok(row.try_get(2)?)
    }

    async fn enqueue(
        &self,
        lease: &Lease,
        scan: i32,
        kind: &str,
        state: &str,
        targets: &[String],
        names: &[Option<String>],
    ) -> Result<u64, Halt> {
        if targets.is_empty() {
            return Ok(0);
        }
        self.execute(
            "INSERT INTO metric.sync_work
                 (workspace,instance,run_id,scan_id,kind,position,target,name,state,epoch)
             SELECT $1,$2,$3::text::uuid,$4,$5,
                 (SELECT COALESCE(max(position),0) FROM metric.sync_work
                  WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid AND scan_id=$4
                    AND kind=$5) + t.n,t.target,t.name,$6,$7
             FROM UNNEST($8::text[],$9::text[]) WITH ORDINALITY AS t(target,name,n)
             ON CONFLICT (workspace,instance,run_id,scan_id,kind,target) DO NOTHING",
            &[
                &lease.workspace,
                &lease.instance,
                &lease.run,
                &scan,
                &kind,
                &state,
                &lease.epoch,
                &targets,
                &names,
            ],
        )
        .await
    }

    /// 同一扫描内同一游标再次出现即为循环。
    async fn turn(&self, lease: &Lease, scan: i32, key: Option<&String>) -> Result<(), Halt> {
        let Some(key) = key else {
            return Ok(());
        };
        let targets = std::slice::from_ref(key);
        if self
            .enqueue(lease, scan, "cursor", "done", targets, &[None])
            .await?
            == 0
        {
            return Err(Halt::untrusted("cursor_loop"));
        }
        Ok(())
    }

    async fn done(&self, lease: &Lease, scan: i32, kind: &str, task: &Task) -> Result<(), Halt> {
        self.execute(
            "UPDATE metric.sync_work SET state='done'
             WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid AND scan_id=$4
               AND kind=$5 AND position=$6 AND state='pending'",
            &[
                &lease.workspace,
                &lease.instance,
                &lease.run,
                &scan,
                &kind,
                &task.position,
            ],
        )
        .await
        .map(|_| ())
    }
}

fn stamp(lease: &Lease) -> Stamp<'_> {
    Stamp {
        workspace: &lease.workspace,
        instance: &lease.instance,
        run: Some(&lease.run),
        actor: &lease.actor,
    }
}

/// 一次调用结束后要记入作业的消耗。
#[derive(Debug, Clone, Default)]
pub(crate) struct Spent {
    pub(crate) bytes: i64,
    pub(crate) objects: i64,
    pub(crate) duplicates: i64,
    /// `Some` 时替换候选水位。
    pub(crate) candidate: Option<Option<Vec<u8>>>,
}

/// 读取作业进度，供新执行者或接管者继续。
pub(crate) async fn load(client: &mut Client, lease: &Lease) -> Result<State, Halt> {
    let unit = Unit::open(client, lease).await?;
    let row = unit
        .one(
            "SELECT r.mode,r.phase,r.scan_id,r.cursor,r.checkpoint,i.watermark
             FROM metric.sync_runs r JOIN metric.provider_instances i USING (workspace,instance)
             WHERE r.workspace=$1 AND r.instance=$2 AND r.run_id=$3::text::uuid",
            &[&lease.workspace, &lease.instance, &lease.run],
        )
        .await?;
    let point =
        serde_json::from_str(row.try_get(4)?).map_err(|_| Halt::failed("storage_unavailable"))?;
    let state = State {
        full: row.try_get::<_, &str>(0)? == "full",
        phase: row.try_get(1)?,
        scan: row.try_get(2)?,
        cursor: row.try_get(3)?,
        base: row.try_get(5)?,
        point,
    };
    unit.commit().await?;
    Ok(state)
}

/// 心跳或取消唤醒时的续期。
pub(crate) async fn renew(client: &mut Client, lease: &Lease) -> Result<Duration, Halt> {
    let unit = Unit::open(client, lease).await?;
    let left = unit.left;
    unit.commit().await?;
    Ok(left)
}

/// 调用前登记在途位置并预扣调用配额。
pub(crate) struct Meter {
    pub(crate) marker: String,
    pub(crate) pages: i64,
    pub(crate) details: i64,
    pub(crate) probes: i64,
}

pub(crate) async fn precall(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    meter: &Meter,
) -> Result<Duration, Halt> {
    let unit = Unit::open(client, lease).await?;
    let row = unit
        .one(
            "UPDATE metric.sync_runs
             SET inflight=$4,pages=pages+$5,details=details+$6,probes=probes+$7
             WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid
             RETURNING pages,probes",
            &[
                &lease.workspace,
                &lease.instance,
                &lease.run,
                &meter.marker,
                &meter.pages,
                &meter.details,
                &meter.probes,
            ],
        )
        .await?;
    if row.try_get::<_, i64>(0)? > limits.max_pages || row.try_get::<_, i64>(1)? > limits.max_probes
    {
        return Err(Halt::failed("resource_limit"));
    }
    let left = unit.left;
    unit.commit().await?;
    Ok(left)
}

/// 暂时错误已安全处理：清除在途标记并记一次重试。
pub(crate) async fn retry(client: &mut Client, lease: &Lease, category: &str) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    unit.execute(
        "UPDATE metric.sync_runs SET inflight=NULL,retries=retries+1
         WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid",
        &[&lease.workspace, &lease.instance, &lease.run],
    )
    .await?;
    unit.event(lease, "retry", "retrying", Some(category), 1)
        .await?;
    unit.commit().await
}

pub(crate) async fn next(
    client: &Client,
    lease: &Lease,
    scan: i32,
    kind: &str,
) -> Result<Option<Task>, Halt> {
    let row = client
        .query_opt(
            "SELECT position,target,name FROM metric.sync_work
             WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid AND scan_id=$4
               AND kind=$5 AND state='pending' ORDER BY position LIMIT 1",
            &[&lease.workspace, &lease.instance, &lease.run, &scan, &kind],
        )
        .await?;
    row.map(|row| {
        Ok(Task {
            position: row.try_get(0)?,
            target: row.try_get(1)?,
            name: row.try_get(2)?,
        })
    })
    .transpose()
    .map_err(|error: tokio_postgres::Error| error.into())
}

/// 能力协商完成：决定全量或增量，全量写入授权根任务与候选水位。
pub(crate) async fn negotiated(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    state: &mut State,
    incremental: bool,
    spent: Spent,
) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    let age = (limits.stale_after / 2).min(43_200) as f64;
    let allowed: Option<bool> = unit
        .one(
            "SELECT watermark IS NOT NULL AND last_full_seq IS NOT NULL
                 AND block_seq = covered_block_seq
                 AND clock_timestamp()-last_full_at < make_interval(secs => $3)
             FROM metric.provider_instances WHERE workspace=$1 AND instance=$2",
            &[&lease.workspace, &lease.instance, &age],
        )
        .await?
        .try_get(0)?;
    let mut next = state.clone();
    next.full = !(incremental && state.scan == 1 && allowed == Some(true));
    next.cursor = None;
    next.point.carried = false;
    next.point.refs = 0;
    next.point.staged = 0;
    next.point.written = 0;
    next.point.drift = 0;
    next.point.seeded = !next.full;
    if next.full {
        next.phase = "namespaces".to_owned();
        let roots: Vec<String> = limits
            .scope
            .iter()
            .map(|root| crate::provider::canonical(&serde_json::json!(root)))
            .collect();
        let names = vec![Some("root".to_owned()); roots.len()];
        for kind in ["namespace", "objects"] {
            unit.enqueue(lease, next.scan, kind, "pending", &roots, &names)
                .await?;
        }
    } else {
        next.phase = "changes".to_owned();
    }
    next.point.mark = unit.progress(lease, &next, limits, &spent).await?;
    unit.commit().await?;
    *state = next;
    Ok(())
}

/// 整轮重开：新扫描号，丢弃旧扫描的正向结果、队列与候选水位，保留隔离、预算与审计。
pub(crate) async fn restart(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    state: &mut State,
    category: &str,
) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    let mut next = state.clone();
    if next.full {
        next.point.relisted = true;
    } else {
        next.point.fell_back = true;
        next.base = None;
        unit.execute(
            "UPDATE metric.provider_instances SET watermark=NULL
             WHERE workspace=$1 AND instance=$2",
            &[&lease.workspace, &lease.instance],
        )
        .await?;
    }
    next.full = true;
    next.scan += 1;
    next.phase = "capabilities".to_owned();
    next.cursor = None;
    let spent = Spent {
        candidate: Some(None),
        ..Spent::default()
    };
    unit.progress(lease, &next, limits, &spent).await?;
    unit.event(lease, "fallback", "restarted", Some(category), 1)
        .await?;
    unit.commit().await?;
    *state = next;
    Ok(())
}

/// 进入下一阶段，并按已完成阶段汇总调用次数。
pub(crate) async fn advance(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    state: &mut State,
    phase: &str,
) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    let mut next = state.clone();
    let finished = std::mem::replace(&mut next.phase, phase.to_owned());
    next.cursor = None;
    let calls = unit
        .progress(lease, &next, limits, &Spent::default())
        .await?;
    unit.event(lease, &finished, "ok", None, calls - next.point.mark)
        .await?;
    next.point.mark = calls;
    unit.progress(lease, &next, limits, &Spent::default())
        .await?;
    unit.commit().await?;
    *state = next;
    Ok(())
}

/// 命名空间页：登记子命名空间及其对象列举任务。
pub(crate) struct Listing<'a> {
    /// 列举任务；增量变更页没有任务。
    pub(crate) task: Option<&'a Task>,
    pub(crate) next: Option<Vec<u8>>,
    pub(crate) turn: Option<String>,
    pub(crate) spent: Spent,
}

pub(crate) async fn children(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    state: &mut State,
    page: Listing<'_>,
    targets: &[String],
) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    unit.turn(lease, state.scan, page.turn.as_ref()).await?;
    let names = vec![None; targets.len()];
    for kind in ["namespace", "objects"] {
        unit.enqueue(lease, state.scan, kind, "pending", targets, &names)
            .await?;
    }
    if let (None, Some(task)) = (&page.next, page.task) {
        unit.done(lease, state.scan, "namespace", task).await?;
    }
    let mut next = state.clone();
    next.cursor = page.next;
    unit.progress(lease, &next, limits, &page.spent).await?;
    unit.commit().await?;
    *state = next;
    Ok(())
}

/// 子树被拒或不可定位：隔离前缀，停止向下列举。
pub(crate) async fn deny(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    state: &mut State,
    target: &str,
    reason: &'static str,
) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    let blocks = vec![Block {
        scope: "prefix",
        target: target.to_owned(),
        reason,
        reset: true,
    }];
    unit.isolate(lease, state.scan, blocks).await?;
    let prefix = format!("{},", target.trim_end_matches(']'));
    unit.execute(
        "UPDATE metric.sync_work SET state='denied'
         WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid AND scan_id=$4
           AND kind IN ('namespace','objects') AND (target=$5 OR starts_with(target,$6))",
        &[
            &lease.workspace,
            &lease.instance,
            &lease.run,
            &state.scan,
            &target,
            &prefix,
        ],
    )
    .await?;
    let mut next = state.clone();
    next.cursor = None;
    unit.progress(lease, &next, limits, &Spent::default())
        .await?;
    unit.commit().await?;
    *state = next;
    Ok(())
}

/// 先于暂存持久化负向证据；`final_rows` 是已完整的载荷，与上次提交比较是否收缩。
pub(crate) async fn isolate(
    client: &mut Client,
    lease: &Lease,
    scan: i32,
    mut blocks: Vec<Block>,
    complete: &[&Staged],
) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    let identities: Vec<&str> = complete.iter().map(|row| row.identity.as_str()).collect();
    if !identities.is_empty() {
        let rows = unit
            .query(
                "SELECT r.identity,o.digest,o.partial,o.unknown,o.width
                 FROM metric.provider_instances i
                 JOIN metric.external_refs r ON r.workspace=i.workspace AND r.instance=i.instance
                    AND r.run_id=i.committed_run AND r.scan_id=i.committed_scan AND NOT r.replaced
                 JOIN metric.external_observations o ON o.observation_id=r.observation_id
                 WHERE i.workspace=$1 AND i.instance=$2 AND r.identity = ANY($3::text[])",
                &[&lease.workspace, &lease.instance, &identities],
            )
            .await?;
        for row in rows {
            let identity: &str = row.try_get(0)?;
            let old = Pointer {
                id: 0,
                digest: row.try_get(1)?,
                partial: row.try_get(2)?,
                unknown: row.try_get(3)?,
                width: row.try_get(4)?,
                contract: None,
            };
            let reduced = complete
                .iter()
                .filter(|staged| staged.identity == identity)
                .filter_map(|staged| staged.pointer())
                .any(|new| shrunk(&new, &old));
            if reduced {
                blocks.push(Block {
                    scope: "identity",
                    target: identity.to_owned(),
                    reason: "shrunk",
                    reset: true,
                });
            }
        }
    }
    unit.isolate(lease, scan, blocks).await?;
    unit.commit().await
}

/// 对象页或变更页：写私有暂存，按身份折叠重复并保留粘性冲突位。
pub(crate) async fn stage(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    state: &mut State,
    page: Listing<'_>,
    rows: &[Staged],
) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    unit.turn(lease, state.scan, page.turn.as_ref()).await?;
    let mut spent = page.spent;
    if !rows.is_empty() {
        let column = |pick: fn(&Staged) -> &str| -> Vec<&str> { rows.iter().map(pick).collect() };
        let digests: Vec<_> = rows.iter().map(|row| row.digest.as_deref()).collect();
        let payloads: Vec<_> = rows.iter().map(|row| row.payload.as_deref()).collect();
        let contracts: Vec<_> = rows.iter().map(|row| row.contract.as_deref()).collect();
        let partials: Vec<_> = rows.iter().map(|row| row.partial).collect();
        let widths: Vec<_> = rows.iter().map(|row| row.width).collect();
        let duplicates: Vec<_> = rows.iter().map(|row| row.duplicates).collect();
        let conflicts: Vec<_> = rows.iter().map(|row| row.conflict).collect();
        let written = unit
            .query(
                "INSERT INTO metric.external_observations AS o (workspace,instance,run_id,scan_id,
                     identity,namespace,name,outcome,digest,payload,contract,partial,unknown,
                     width,duplicates,conflict,epoch)
                 SELECT $1,$2,$3::text::uuid,$4,t.identity,t.namespace,t.name,t.outcome,t.digest,
                     t.payload,t.contract,t.partial,t.unknown,t.width,t.duplicates,t.conflict,$5
                 FROM UNNEST($6::text[],$7::text[],$8::text[],$9::text[],$10::bytea[],
                     $11::text[],$12::bytea[],$13::boolean[],$14::text[],$15::integer[],
                     $16::bigint[],$17::boolean[])
                     AS t(identity,namespace,name,outcome,digest,payload,contract,partial,
                          unknown,width,duplicates,conflict)
                 ON CONFLICT (workspace,instance,run_id,scan_id,identity) DO UPDATE SET
                     duplicates = o.duplicates + EXCLUDED.duplicates + 1,
                     conflict = o.conflict OR EXCLUDED.conflict
                         OR o.outcome <> EXCLUDED.outcome
                         OR o.digest IS DISTINCT FROM EXCLUDED.digest,
                     outcome = CASE WHEN o.outcome='seen' THEN EXCLUDED.outcome
                         ELSE o.outcome END,
                     digest = CASE WHEN o.outcome='seen' AND EXCLUDED.outcome='seen'
                         THEN o.digest END,
                     payload = CASE WHEN o.outcome='seen' AND EXCLUDED.outcome='seen'
                         THEN o.payload END,
                     contract = CASE WHEN o.outcome='seen' AND EXCLUDED.outcome='seen'
                         THEN o.contract END
                 RETURNING identity,name,unknown,outcome,(o.xmax = 0),duplicates",
                &[
                    &lease.workspace,
                    &lease.instance,
                    &lease.run,
                    &state.scan,
                    &lease.epoch,
                    &column(|row| &row.identity),
                    &column(|row| &row.namespace),
                    &column(|row| &row.name),
                    &column(|row| row.outcome),
                    &digests,
                    &payloads,
                    &contracts,
                    &partials,
                    &column(|row| &row.unknown),
                    &widths,
                    &duplicates,
                    &conflicts,
                ],
            )
            .await?;
        let mut targets = Vec::new();
        let mut names = Vec::new();
        for row in &written {
            if row.try_get(4)? {
                spent.objects += 1;
                if row.try_get::<_, &str>(3)? == "seen" && !row.try_get::<_, &str>(2)?.is_empty() {
                    targets.push(row.try_get::<_, String>(0)?);
                    names.push(Some(row.try_get::<_, String>(1)?));
                }
            } else {
                spent.duplicates += 1;
            }
        }
        spent.duplicates += rows.iter().map(|row| row.duplicates).sum::<i64>();
        unit.enqueue(lease, state.scan, "detail", "pending", &targets, &names)
            .await?;
    }
    if let (None, Some(task)) = (&page.next, page.task) {
        unit.done(lease, state.scan, "objects", task).await?;
    }
    let mut next = state.clone();
    next.cursor = page.next;
    unit.progress(lease, &next, limits, &spent).await?;
    unit.commit().await?;
    *state = next;
    Ok(())
}

/// 一次详情或缺席探测的结果。
pub(crate) struct Detail<'a> {
    pub(crate) task: &'a Task,
    pub(crate) row: &'a Staged,
    pub(crate) probe: bool,
    pub(crate) bytes: i64,
}

/// 详情替换暂存载荷，不算冲突；探测为未见身份新增一行。
pub(crate) async fn detailed(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    state: &State,
    detail: Detail<'_>,
) -> Result<(), Halt> {
    let Detail {
        task,
        row,
        probe,
        bytes,
    } = detail;
    let unit = Unit::open(client, lease).await?;
    let mut spent = Spent {
        bytes,
        ..Spent::default()
    };
    if probe {
        spent.objects = i64::try_from(
            unit.execute(
                "INSERT INTO metric.external_observations (workspace,instance,run_id,scan_id,
                     identity,namespace,name,outcome,digest,payload,contract,partial,unknown,
                     width,epoch)
                 VALUES ($1,$2,$3::text::uuid,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)
                 ON CONFLICT (workspace,instance,run_id,scan_id,identity) DO NOTHING",
                &[
                    &lease.workspace,
                    &lease.instance,
                    &lease.run,
                    &state.scan,
                    &row.identity,
                    &row.namespace,
                    &row.name,
                    &row.outcome,
                    &row.digest,
                    &row.payload,
                    &row.contract,
                    &row.partial,
                    &row.unknown,
                    &row.width,
                    &lease.epoch,
                ],
            )
            .await?,
        )
        .unwrap_or(0);
    } else {
        unit.execute(
            "UPDATE metric.external_observations
             SET outcome=$6,digest=$7,payload=$8,contract=$9,partial=$10,unknown=$11,width=$12,
                 name=$13,epoch=$14
             WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid AND scan_id=$4
               AND identity=$5 AND outcome='seen'",
            &[
                &lease.workspace,
                &lease.instance,
                &lease.run,
                &state.scan,
                &row.identity,
                &row.outcome,
                &row.digest,
                &row.payload,
                &row.contract,
                &row.partial,
                &row.unknown,
                &row.width,
                &row.name,
                &lease.epoch,
            ],
        )
        .await?;
    }
    let kind = if probe { "probe" } else { "detail" };
    unit.done(lease, state.scan, kind, task).await?;
    unit.progress(lease, state, limits, &spent).await?;
    unit.commit().await
}

/// 详情结束后、探测开始前：标出被同名新身份替换的旧身份、不再列出的子树，
/// 并为已成功列举的命名空间内未见的旧身份登记缺席探测。
pub(crate) async fn seed(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    state: &mut State,
) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    let keys: [&(dyn ToSql + Sync); 5] = [
        &lease.workspace,
        &lease.instance,
        &lease.run,
        &state.scan,
        &lease.epoch,
    ];
    const PRIOR: &str = "FROM metric.provider_instances i
         JOIN metric.external_refs r ON r.workspace=i.workspace AND r.instance=i.instance
            AND r.run_id=i.committed_run AND r.scan_id=i.committed_scan AND NOT r.replaced
         WHERE i.workspace=$1 AND i.instance=$2";
    const UNSEEN: &str = "NOT EXISTS (SELECT FROM metric.external_observations s
         WHERE s.workspace=$1 AND s.instance=$2 AND s.run_id=$3::text::uuid AND s.scan_id=$4
           AND s.identity=r.identity)";
    let mut blocks = Vec::new();
    for row in unit
        .query(
            &format!(
                "INSERT INTO metric.external_observations
                     (workspace,instance,run_id,scan_id,identity,namespace,name,outcome,epoch)
                 SELECT $1,$2,$3::text::uuid,$4,r.identity,r.namespace,r.name,'replaced',$5
                 {PRIOR} AND r.state NOT IN ('deleted','identity_changed') AND {UNSEEN}
                   AND EXISTS (SELECT FROM metric.external_observations s
                       WHERE s.workspace=$1 AND s.instance=$2 AND s.run_id=$3::text::uuid
                         AND s.scan_id=$4 AND s.namespace=r.namespace AND s.name=r.name
                         AND s.outcome='seen'
                         AND s.identity::jsonb->>1 = r.identity::jsonb->>1)
                 RETURNING identity"
            ),
            &keys,
        )
        .await?
    {
        blocks.push(Block {
            scope: "identity",
            target: row.try_get(0)?,
            reason: "identity_changed",
            reset: true,
        });
    }
    for row in unit
        .query(
            &format!(
                "SELECT DISTINCT r.namespace {PRIOR}
                   AND r.state NOT IN ('deleted','identity_changed','out_of_scope')
                   AND $5::bigint IS NOT NULL
                   AND NOT EXISTS (SELECT FROM metric.sync_work w
                       WHERE w.workspace=$1 AND w.instance=$2 AND w.run_id=$3::text::uuid
                         AND w.scan_id=$4 AND w.kind='objects' AND w.target=r.namespace)"
            ),
            &keys,
        )
        .await?
    {
        let target: String = row.try_get(0)?;
        let inside = serde_json::from_str::<Vec<String>>(&target)
            .is_ok_and(|namespace| limits.covers(&namespace));
        if inside {
            blocks.push(Block {
                scope: "prefix",
                target,
                reason: "subtree",
                reset: true,
            });
        }
    }
    unit.isolate(lease, state.scan, blocks).await?;
    let scheme = match limits.identity_mode {
        IdentityMode::StableId => "stable_id",
        IdentityMode::Name => "name",
    };
    unit.execute(
        &format!(
            "INSERT INTO metric.sync_work
                 (workspace,instance,run_id,scan_id,kind,position,target,name,epoch)
             SELECT $1,$2,$3::text::uuid,$4,'probe',row_number() OVER (ORDER BY r.identity),
                 r.identity,r.name,$5
             {PRIOR} AND {UNSEEN} AND r.identity::jsonb->>2 = $6
               AND (r.state IN ('active','unverified','permission_denied','review','absent')
                    OR (r.state='out_of_scope' AND NOT r.tombstone))
               AND EXISTS (SELECT FROM metric.sync_work w
                   WHERE w.workspace=$1 AND w.instance=$2 AND w.run_id=$3::text::uuid
                     AND w.scan_id=$4 AND w.kind='objects' AND w.target=r.namespace
                     AND w.state='done')"
        ),
        &[
            &lease.workspace,
            &lease.instance,
            &lease.run,
            &state.scan,
            &lease.epoch,
            &scheme,
        ],
    )
    .await?;
    let mut next = state.clone();
    next.point.seeded = true;
    unit.progress(lease, &next, limits, &Spent::default())
        .await?;
    unit.commit().await?;
    *state = next;
    Ok(())
}

fn pointer(row: &Row, at: usize) -> Result<Option<Pointer>, tokio_postgres::Error> {
    let Some(digest) = row.try_get::<_, Option<Vec<u8>>>(at + 1)? else {
        return Ok(None);
    };
    Ok(Some(Pointer {
        id: row.try_get::<_, Option<i64>>(at)?.unwrap_or(0),
        digest,
        partial: row.try_get(at + 2)?,
        unknown: row.try_get(at + 3)?,
        width: row.try_get(at + 4)?,
        contract: row.try_get(at + 5)?,
    }))
}

fn evidence(row: &Row, at: usize) -> Result<Evidence, tokio_postgres::Error> {
    let outcome: Option<&str> = row.try_get(at + 6)?;
    Ok(match outcome {
        None => Evidence::None,
        Some("seen") => match pointer(row, at)? {
            Some(pointer) => Evidence::Seen {
                pointer,
                conflict: row.try_get(at + 7)?,
                name: row.try_get(at + 8)?,
            },
            None => Evidence::Malformed,
        },
        Some("not_found") => Evidence::NotFound,
        Some("denied") => Evidence::Denied,
        Some("unverified") => Evidence::Unverified,
        Some("deleted") => Evidence::Deleted,
        Some("replaced") => Evidence::Replaced,
        Some(_) => Evidence::Malformed,
    })
}

const STAGED: &str = "s.observation_id,s.digest,s.partial,s.unknown,s.width,s.contract,s.outcome,
    s.conflict,s.name";

fn reach(full: bool, inside: bool, listed: Option<&str>) -> Reach {
    match (full, inside, listed) {
        (false, _, _) | (true, true, Some("done")) => Reach::Listed,
        (true, false, _) => Reach::Outside,
        (true, true, _) => Reach::Denied,
    }
}

async fn write(
    unit: &Unit<'_>,
    lease: &Lease,
    scan: i32,
    mut rows: Vec<Entry>,
) -> Result<(), Halt> {
    let fresh = rows.iter().filter(|row| row.ref_no.is_none()).count();
    if fresh > 0 {
        let fresh = i64::try_from(fresh).map_err(|_| Halt::failed("storage_unavailable"))?;
        let last: i64 = unit
            .one(
                "UPDATE metric.provider_instances SET last_ref=last_ref+$3
                 WHERE workspace=$1 AND instance=$2 RETURNING last_ref",
                &[&lease.workspace, &lease.instance, &fresh],
            )
            .await?
            .try_get(0)?;
        let mut number = last - fresh;
        for row in rows.iter_mut().filter(|row| row.ref_no.is_none()) {
            number += 1;
            row.ref_no = Some(number);
        }
    }
    if rows.is_empty() {
        return Ok(());
    }
    let text = |pick: fn(&Entry) -> &str| -> Vec<&str> { rows.iter().map(pick).collect() };
    let numbers: Vec<_> = rows.iter().map(|row| row.ref_no).collect();
    let states: Vec<_> = rows.iter().map(|row| row.state.tag()).collect();
    let reasons: Vec<_> = rows.iter().map(|row| row.reason.as_deref()).collect();
    let observations: Vec<_> = rows.iter().map(|row| row.observation).collect();
    let reviews: Vec<_> = rows.iter().map(|row| row.review.as_deref()).collect();
    let missing: Vec<_> = rows.iter().map(|row| row.missing).collect();
    let sequences: Vec<_> = rows.iter().map(|row| row.missing_seq).collect();
    let generations: Vec<_> = rows.iter().map(|row| row.missing_generation).collect();
    let tombstones: Vec<_> = rows.iter().map(|row| row.tombstone).collect();
    let replaced: Vec<_> = rows.iter().map(|row| row.replaced).collect();
    let touched: Vec<_> = rows.iter().map(|row| row.touch).collect();
    let seen: Vec<_> = rows.iter().map(|row| row.seen.as_deref()).collect();
    unit.execute(
        "INSERT INTO metric.external_refs (workspace,instance,run_id,scan_id,ref_no,identity,
             namespace,name,state,reason,observation_id,review_digest,missing_count,
             last_missing_full_seq,missing_generation,tombstone,replaced,last_seen,epoch)
         SELECT $1,$2,$3::text::uuid,$4,t.ref_no,t.identity,t.namespace,t.name,t.state,t.reason,
             t.observation,t.review,t.missing,t.missing_seq,t.missing_generation,t.tombstone,
             t.replaced,
             CASE WHEN t.touch THEN clock_timestamp() ELSE t.seen::timestamptz END,$5
         FROM UNNEST($6::bigint[],$7::text[],$8::text[],$9::text[],$10::text[],$11::text[],
             $12::bigint[],$13::bytea[],$14::integer[],$15::bigint[],$16::bigint[],
             $17::boolean[],$18::boolean[],$19::boolean[],$20::text[])
             AS t(ref_no,identity,namespace,name,state,reason,observation,review,missing,
                  missing_seq,missing_generation,tombstone,replaced,touch,seen)",
        &[
            &lease.workspace,
            &lease.instance,
            &lease.run,
            &scan,
            &lease.epoch,
            &numbers,
            &text(|row| &row.identity),
            &text(|row| &row.namespace),
            &text(|row| &row.name),
            &states,
            &reasons,
            &observations,
            &reviews,
            &missing,
            &sequences,
            &generations,
            &tombstones,
            &replaced,
            &touched,
            &seen,
        ],
    )
    .await
    .map(|_| ())
}

fn inside(limits: &ProviderInstance, namespace: &str) -> bool {
    serde_json::from_str::<Vec<String>>(namespace).is_ok_and(|path| limits.covers(&path))
}

/// 候选索引的一批：先合并上一索引的全部行，再为没有当前引用的身份建立新引用。
/// 返回是否已全部写完。
pub(crate) async fn prepare(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    state: &mut State,
) -> Result<bool, Halt> {
    let unit = Unit::open(client, lease).await?;
    let head = unit
        .one(
            "SELECT committed_run::text,committed_scan,covered_block_seq,
                 CASE WHEN committed_run IS NOT NULL AND (SELECT r.generation
                     FROM metric.sync_runs r WHERE r.workspace=i.workspace
                       AND r.instance=i.instance AND r.run_seq=i.last_full_seq) = i.generation
                     THEN last_full_seq END
             FROM metric.provider_instances i WHERE workspace=$1 AND instance=$2",
            &[&lease.workspace, &lease.instance],
        )
        .await?;
    let run: Option<String> = head.try_get(0)?;
    let scan: Option<i32> = head.try_get(1)?;
    let covered: i64 = head.try_get(2)?;
    let frame = Frame {
        full: state.full,
        stable: limits.identity_mode == IdentityMode::StableId,
        generation: lease.generation,
        seq: lease.seq,
        last_full: head.try_get(3)?,
    };
    let mut next = state.clone();
    let mut rows = Vec::new();
    let done = if !next.point.carried && run.is_some() {
        let batch = unit
            .query(
                &format!(
                    "SELECT r.ref_no,r.identity,r.namespace,r.name,r.state,r.reason,
                         r.review_digest,r.missing_count,r.last_missing_full_seq,
                         r.missing_generation,r.tombstone,r.replaced,r.last_seen::text,
                         r.observation_id,o.digest,o.partial,o.unknown,o.width,o.contract,
                         {STAGED},w.state,
                         EXISTS (SELECT FROM metric.sync_blocks b
                             WHERE b.workspace=$1 AND b.instance=$2 AND b.block_seq > $7
                               AND b.reset_missing AND (b.scope='instance'
                                 OR (b.scope='identity' AND b.target=r.identity)
                                 OR (b.scope='prefix' AND (b.target=r.namespace
                                     OR starts_with(r.namespace,left(b.target,-1) || ',')))))
                     FROM metric.external_refs r
                     LEFT JOIN metric.external_observations o
                         ON o.observation_id=r.observation_id
                     LEFT JOIN metric.external_observations s ON s.workspace=$1
                        AND s.instance=$2 AND s.run_id=$5::text::uuid AND s.scan_id=$6
                        AND s.identity=r.identity
                     LEFT JOIN metric.sync_work w ON w.workspace=$1 AND w.instance=$2
                        AND w.run_id=$5::text::uuid AND w.scan_id=$6 AND w.kind='objects'
                        AND w.target=r.namespace
                     WHERE r.workspace=$1 AND r.instance=$2 AND r.run_id=$3::text::uuid
                       AND r.scan_id=$4 AND r.ref_no > $8
                     ORDER BY r.ref_no LIMIT {BATCH}"
                ),
                &[
                    &lease.workspace,
                    &lease.instance,
                    &run,
                    &scan,
                    &lease.run,
                    &state.scan,
                    &covered,
                    &next.point.refs,
                ],
            )
            .await?;
        for row in &batch {
            let identity: String = row.try_get(1)?;
            let namespace: String = row.try_get(2)?;
            let stored: &str = row.try_get(4)?;
            let stable = crate::provider::scheme(&identity) == Some(IdentityMode::StableId);
            let prior = Prior {
                entry: Entry {
                    ref_no: Some(row.try_get(0)?),
                    name: row.try_get(3)?,
                    state: RefState::parse(stored).ok_or(Halt::failed("storage_unavailable"))?,
                    reason: row.try_get(5)?,
                    observation: row.try_get(13)?,
                    review: row.try_get(6)?,
                    missing: row.try_get(7)?,
                    missing_seq: row.try_get(8)?,
                    missing_generation: row.try_get(9)?,
                    tombstone: row.try_get(10)?,
                    replaced: row.try_get(11)?,
                    seen: row.try_get(12)?,
                    touch: false,
                    identity,
                    namespace,
                },
                pointer: pointer(row, 13)?,
                stable,
                reset: row.try_get(29)?,
            };
            next.point.refs = prior.entry.ref_no.unwrap_or(next.point.refs);
            let found = reach(
                state.full,
                inside(limits, &prior.entry.namespace),
                row.try_get(28)?,
            );
            let (entry, fresh, drift) = carry(prior, evidence(row, 19)?, found, &frame);
            next.point.drift += i64::from(drift);
            rows.push(entry);
            rows.extend(fresh);
        }
        next.point.carried = i64::try_from(batch.len()).unwrap_or(BATCH) < BATCH;
        false
    } else {
        next.point.carried = true;
        let batch = unit
            .query(
                &format!(
                    "SELECT s.identity,s.namespace,{STAGED},w.state
                     FROM metric.external_observations s
                     LEFT JOIN metric.sync_work w ON w.workspace=$1 AND w.instance=$2
                        AND w.run_id=$3::text::uuid AND w.scan_id=$4 AND w.kind='objects'
                        AND w.target=s.namespace
                     WHERE s.workspace=$1 AND s.instance=$2 AND s.run_id=$3::text::uuid
                       AND s.scan_id=$4 AND s.observation_id > $5
                       AND NOT EXISTS (SELECT FROM metric.external_refs r
                           WHERE r.workspace=$1 AND r.instance=$2 AND r.run_id=$6::text::uuid
                             AND r.scan_id=$7 AND r.identity=s.identity AND NOT r.replaced)
                     ORDER BY s.observation_id LIMIT {BATCH}"
                ),
                &[
                    &lease.workspace,
                    &lease.instance,
                    &lease.run,
                    &state.scan,
                    &next.point.staged,
                    &run,
                    &scan,
                ],
            )
            .await?;
        for row in &batch {
            let identity: &str = row.try_get(0)?;
            let namespace: &str = row.try_get(1)?;
            next.point.staged = row.try_get(2)?;
            let found = reach(state.full, inside(limits, namespace), row.try_get(11)?);
            let staged: &str = row.try_get(10)?;
            rows.extend(create(
                identity,
                namespace,
                staged,
                evidence(row, 2)?,
                found,
                state.full,
            ));
        }
        i64::try_from(batch.len()).unwrap_or(BATCH) < BATCH
    };
    next.point.written += i64::try_from(rows.len()).unwrap_or(0);
    write(&unit, lease, state.scan, rows).await?;
    unit.progress(lease, &next, limits, &Spent::default())
        .await?;
    unit.commit().await?;
    *state = next;
    Ok(done)
}

/// 队列清空、候选行数核对后封存，并记下此刻的隔离序号。
pub(crate) async fn seal(
    client: &mut Client,
    lease: &Lease,
    limits: &ProviderInstance,
    state: &mut State,
) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    let row = unit
        .one(
            "SELECT (SELECT count(*) FROM metric.sync_work
                     WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid AND scan_id=$4
                       AND state='pending'),
                 (SELECT count(*) FROM metric.external_refs
                     WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid
                       AND scan_id=$4)",
            &[&lease.workspace, &lease.instance, &lease.run, &state.scan],
        )
        .await?;
    if row.try_get::<_, i64>(0)? != 0 || row.try_get::<_, i64>(1)? != state.point.written {
        return Err(Halt::failed("storage_unavailable"));
    }
    unit.execute(
        "UPDATE metric.sync_runs SET sealed_block_seq=$4
         WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid",
        &[
            &lease.workspace,
            &lease.instance,
            &lease.run,
            &unit.block_seq,
        ],
    )
    .await?;
    let mut next = state.clone();
    let finished = std::mem::replace(&mut next.phase, "commit".to_owned());
    unit.progress(lease, &next, limits, &Spent::default())
        .await?;
    unit.event(lease, &finished, "ok", None, next.point.written)
        .await?;
    unit.commit().await?;
    *state = next;
    Ok(())
}

/// 原子切换：只改实例行的快照指针、水位与全量边界，写终态与提交事件。
pub(crate) async fn commit(client: &mut Client, lease: &Lease, state: &State) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    let row = unit
        .one(
            "SELECT sealed_block_seq,candidate FROM metric.sync_runs
             WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid",
            &[&lease.workspace, &lease.instance, &lease.run],
        )
        .await?;
    if row.try_get::<_, Option<i64>>(0)? != Some(unit.block_seq) {
        return Err(Halt::failed("storage_unavailable"));
    }
    let watermark: Option<Vec<u8>> = row.try_get(1)?;
    unit.execute(
        "UPDATE metric.provider_instances
         SET committed_run=$3::text::uuid,committed_scan=$4,committed_seq=$5,
             committed_at=clock_timestamp(),watermark=$6,drift=$7,current_run=NULL,
             last_full_seq=CASE WHEN $8 THEN $5 ELSE last_full_seq END,
             last_full_at=CASE WHEN $8 THEN clock_timestamp() ELSE last_full_at END,
             covered_block_seq=CASE WHEN $8 THEN block_seq ELSE covered_block_seq END
         WHERE workspace=$1 AND instance=$2",
        &[
            &lease.workspace,
            &lease.instance,
            &lease.run,
            &state.scan,
            &lease.seq,
            &watermark,
            &state.point.drift,
            &state.full,
        ],
    )
    .await?;
    unit.execute(
        "UPDATE metric.sync_runs
         SET state='completed',finished_at=clock_timestamp(),drift=$4,inflight=NULL,
             lease_until=least(lease_until,clock_timestamp())
         WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid",
        &[
            &lease.workspace,
            &lease.instance,
            &lease.run,
            &state.point.drift,
        ],
    )
    .await?;
    unit.event(lease, "commit", "completed", None, state.point.written)
        .await?;
    unit.commit().await
}

/// 不可信类失败先阻断整个实例。
pub(crate) async fn distrust(
    client: &mut Client,
    lease: &Lease,
    scan: i32,
    category: &'static str,
) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    unit.isolate(lease, scan, vec![Block::instance(category)])
        .await?;
    unit.commit().await
}

/// 执行者在租约有效时记录失败终态。
pub(crate) async fn fail(client: &mut Client, lease: &Lease, category: &str) -> Result<(), Halt> {
    let unit = Unit::open(client, lease).await?;
    unit.execute(
        "UPDATE metric.sync_runs
         SET state='failed',category=$4,finished_at=clock_timestamp(),inflight=NULL,
             lease_until=least(lease_until,clock_timestamp())
         WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid",
        &[&lease.workspace, &lease.instance, &lease.run, &category],
    )
    .await?;
    unit.execute(
        "UPDATE metric.provider_instances SET current_run=NULL
         WHERE workspace=$1 AND instance=$2",
        &[&lease.workspace, &lease.instance],
    )
    .await?;
    unit.event(lease, "fail", "failed", Some(category), 1)
        .await?;
    unit.commit().await
}
