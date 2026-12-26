//! 外部目录同步的控制面存储：安装校验、登记、作业控制与只读投影（059）。
//! 每个事务先锁实例行，再读写作业行；不使用咨询锁。

use std::collections::BTreeMap;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio_postgres::{Row, Transaction};

use crate::provider::{InstanceState, RefState, canonical, visible};
use crate::sync::{ExternalRef, Lease, Registered, SyncEvent, SyncRun, SyncStatus};
use crate::{Directory, Error};

pub(crate) mod work;

const TABLES: [(&str, &str, &str); 8] = [
    ("sync_format", "singleton,version", "SELECT"),
    (
        "provider_instances",
        "workspace,instance,generation,config_digest,config,enabled,last_seq,current_run,
         lease_epoch,committed_seq,committed_run,committed_scan,committed_at,watermark,
         last_full_seq,last_full_at,block_seq,covered_block_seq,event_seq,last_ref,drift",
        "SELECT,INSERT,UPDATE",
    ),
    (
        "sync_runs",
        "workspace,instance,run_id,run_seq,actor,request_key,request_hash,generation,
         config_digest,config,state,category,mode,phase,scan_id,lease_epoch,holder,lease_until,
         deadline,inflight,cursor,candidate,checkpoint,sealed_block_seq,pages,bytes,objects,
         duplicates,probes,details,retries,drift,started_at,finished_at",
        "SELECT,INSERT,UPDATE",
    ),
    (
        "sync_work",
        "workspace,instance,run_id,scan_id,kind,position,target,name,state,epoch",
        "SELECT,INSERT,UPDATE",
    ),
    (
        "sync_blocks",
        "workspace,instance,block_seq,scope,target,reason,generation,origin,reset_missing,
         created_at",
        "SELECT,INSERT",
    ),
    (
        "external_observations",
        "observation_id,workspace,instance,run_id,scan_id,identity,namespace,name,outcome,
         digest,payload,contract,partial,unknown,width,duplicates,conflict,epoch,observed_at",
        "SELECT,INSERT,UPDATE",
    ),
    (
        "external_refs",
        "workspace,instance,run_id,scan_id,ref_no,identity,namespace,name,state,reason,
         observation_id,review_digest,missing_count,last_missing_full_seq,missing_generation,
         tombstone,replaced,last_seen,epoch",
        "SELECT,INSERT,UPDATE",
    ),
    (
        "sync_events",
        "workspace,instance,event_seq,created_at,run_id,actor,action,outcome,category,amount",
        "SELECT,INSERT",
    ),
];

const INDEXES: [&str; 4] = [
    "sync_runs_running",
    "external_observations_name",
    "external_refs_current",
    "external_refs_identity",
];

pub(crate) const RUN: &str = "run_id::text,run_seq,state,category,mode,phase,pages,bytes,objects,
    duplicates,probes,details,retries,started_at::text,finished_at::text";

pub(crate) fn run(row: &Row) -> Result<SyncRun, tokio_postgres::Error> {
    Ok(SyncRun {
        id: row.try_get(0)?,
        seq: row.try_get(1)?,
        state: row.try_get(2)?,
        category: row.try_get(3)?,
        mode: row.try_get(4)?,
        phase: row.try_get(5)?,
        pages: row.try_get(6)?,
        bytes: row.try_get(7)?,
        objects: row.try_get(8)?,
        duplicates: row.try_get(9)?,
        probes: row.try_get(10)?,
        details: row.try_get(11)?,
        retries: row.try_get(12)?,
        started_at: row.try_get(13)?,
        finished_at: row.try_get(14)?,
    })
}

/// 实例行。读取即加锁。
pub(crate) struct Instance {
    pub(crate) enabled: bool,
    pub(crate) generation: i64,
    pub(crate) digest: Option<Vec<u8>>,
    pub(crate) current: Option<String>,
    pub(crate) last_seq: i64,
    pub(crate) committed_seq: i64,
    pub(crate) epoch: i64,
    pub(crate) block_seq: i64,
}

pub(crate) async fn lock(
    transaction: &Transaction<'_>,
    workspace: &str,
    instance: &str,
) -> Result<Option<Instance>, tokio_postgres::Error> {
    let row = transaction
        .query_opt(
            "SELECT enabled,generation,config_digest,current_run::text,last_seq,committed_seq,
                 lease_epoch,block_seq
             FROM metric.provider_instances WHERE workspace=$1 AND instance=$2 FOR UPDATE",
            &[&workspace, &instance],
        )
        .await?;
    row.map(|row| {
        Ok(Instance {
            enabled: row.try_get(0)?,
            generation: row.try_get(1)?,
            digest: row.try_get(2)?,
            current: row.try_get(3)?,
            last_seq: row.try_get(4)?,
            committed_seq: row.try_get(5)?,
            epoch: row.try_get(6)?,
            block_seq: row.try_get(7)?,
        })
    })
    .transpose()
}

/// 一条隔离：实例、路径前缀或身份。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Block {
    pub(crate) scope: &'static str,
    pub(crate) target: String,
    pub(crate) reason: &'static str,
    /// 是否使旧的缺席计数失效。
    pub(crate) reset: bool,
}

impl Block {
    pub(crate) fn instance(reason: &'static str) -> Self {
        Self {
            scope: "instance",
            target: String::new(),
            reason,
            reset: true,
        }
    }
}

pub(crate) struct Stamp<'a> {
    pub(crate) workspace: &'a str,
    pub(crate) instance: &'a str,
    pub(crate) run: Option<&'a str>,
    pub(crate) actor: &'a str,
}

pub(crate) async fn event(
    transaction: &Transaction<'_>,
    stamp: &Stamp<'_>,
    action: &str,
    outcome: &str,
    category: Option<&str>,
    amount: i64,
) -> Result<(), tokio_postgres::Error> {
    transaction
        .execute(
            "WITH next AS (
                 UPDATE metric.provider_instances SET event_seq = event_seq + 1
                 WHERE workspace=$1 AND instance=$2 RETURNING event_seq)
             INSERT INTO metric.sync_events
                 (workspace,instance,event_seq,run_id,actor,action,outcome,category,amount)
             SELECT $1,$2,event_seq,$3::text::uuid,$4,$5,$6,$7,$8 FROM next",
            &[
                &stamp.workspace,
                &stamp.instance,
                &stamp.run,
                &stamp.actor,
                &action,
                &outcome,
                &category,
                &amount,
            ],
        )
        .await
        .map(|_| ())
}

/// 追加隔离并记审计。同一来源、范围、目标与原因只记一次。调用方已持有实例行锁。
pub(crate) async fn block(
    transaction: &Transaction<'_>,
    stamp: &Stamp<'_>,
    generation: i64,
    origin: &str,
    mut blocks: Vec<Block>,
) -> Result<(), tokio_postgres::Error> {
    blocks.sort();
    blocks.dedup();
    if blocks.is_empty() {
        return Ok(());
    }
    let scopes: Vec<_> = blocks.iter().map(|block| block.scope).collect();
    let targets: Vec<_> = blocks.iter().map(|block| block.target.as_str()).collect();
    let reasons: Vec<_> = blocks.iter().map(|block| block.reason).collect();
    let resets: Vec<_> = blocks.iter().map(|block| block.reset).collect();
    let rows = transaction
        .query(
            "WITH fresh AS (
                 SELECT t.scope,t.target,t.reason,t.reset,row_number() OVER () AS n
                 FROM UNNEST($5::text[],$6::text[],$7::text[],$8::boolean[])
                     AS t(scope,target,reason,reset)
                 WHERE NOT EXISTS (SELECT FROM metric.sync_blocks b
                     WHERE b.workspace=$1 AND b.instance=$2 AND b.origin=$3 AND b.scope=t.scope
                       AND b.target=t.target AND b.reason=t.reason)
             ), put AS (
                 INSERT INTO metric.sync_blocks (workspace,instance,block_seq,scope,target,reason,
                     generation,origin,reset_missing)
                 SELECT $1,$2,(SELECT block_seq FROM metric.provider_instances
                         WHERE workspace=$1 AND instance=$2) + n,scope,target,reason,$4,$3,reset
                 FROM fresh RETURNING reason
             ), bump AS (
                 UPDATE metric.provider_instances
                 SET block_seq = block_seq + (SELECT count(*) FROM put)
                 WHERE workspace=$1 AND instance=$2
             )
             SELECT reason,count(*) FROM put GROUP BY reason ORDER BY reason",
            &[
                &stamp.workspace,
                &stamp.instance,
                &origin,
                &generation,
                &scopes,
                &targets,
                &reasons,
                &resets,
            ],
        )
        .await?;
    for row in rows {
        let reason: &str = row.try_get(0)?;
        event(
            transaction,
            stamp,
            "isolate",
            "blocked",
            Some(reason),
            row.try_get(1)?,
        )
        .await?;
    }
    Ok(())
}

/// 在途调用位置：`{"scope":…,"target":…}`。
pub(crate) fn marker(scope: &str, target: &str) -> String {
    canonical(&json!({"scope":scope,"target":target}))
}

fn uncertain(marker: &str) -> Block {
    let value: Value = serde_json::from_str(marker).unwrap_or(Value::Null);
    let target = value["target"].as_str().unwrap_or_default().to_owned();
    match value["scope"].as_str() {
        Some("prefix") => Block {
            scope: "prefix",
            target,
            reason: "inflight",
            reset: true,
        },
        Some("identity") => Block {
            scope: "identity",
            target,
            reason: "inflight",
            reset: true,
        },
        _ => Block::instance("inflight"),
    }
}

struct Running {
    run: String,
    live: bool,
    overdue: bool,
    inflight: Option<String>,
}

async fn running(
    transaction: &Transaction<'_>,
    workspace: &str,
    instance: &str,
) -> Result<Option<Running>, tokio_postgres::Error> {
    let row = transaction
        .query_opt(
            "SELECT run_id::text,lease_until > clock_timestamp(),deadline <= clock_timestamp(),
                 inflight
             FROM metric.sync_runs WHERE workspace=$1 AND instance=$2 AND state='running'
             FOR UPDATE",
            &[&workspace, &instance],
        )
        .await?;
    row.map(|row| {
        Ok(Running {
            run: row.try_get(0)?,
            live: row.try_get(1)?,
            overdue: row.try_get(2)?,
            inflight: row.try_get(3)?,
        })
    })
    .transpose()
}

/// 控制端结束一个运行作业。未结的在途调用先按不确定范围保守隔离。
async fn settle(
    transaction: &Transaction<'_>,
    stamp: &Stamp<'_>,
    generation: i64,
    found: &Running,
    state: &str,
    category: Option<&str>,
) -> Result<(), tokio_postgres::Error> {
    if let Some(inflight) = &found.inflight {
        let origin = format!("control/{}", found.run);
        block(
            transaction,
            stamp,
            generation,
            &origin,
            vec![uncertain(inflight)],
        )
        .await?;
    }
    transaction
        .execute(
            "UPDATE metric.sync_runs SET state=$4,category=$5,finished_at=clock_timestamp(),
                 lease_until=least(lease_until,clock_timestamp()),inflight=NULL
             WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid AND state='running'",
            &[
                &stamp.workspace,
                &stamp.instance,
                &found.run,
                &state,
                &category,
            ],
        )
        .await?;
    transaction
        .execute(
            "UPDATE metric.provider_instances SET current_run=NULL
             WHERE workspace=$1 AND instance=$2",
            &[&stamp.workspace, &stamp.instance],
        )
        .await?;
    let action = match state {
        "cancelled" => "cancel",
        "superseded" => "supersede",
        _ => "fail",
    };
    let stamp = Stamp {
        run: Some(&found.run),
        ..*stamp
    };
    event(transaction, &stamp, action, state, category, 1).await
}

/// 截止已到的运行作业结为 `failed(timeout)`。只有控制端能回收。
async fn reap(
    transaction: &Transaction<'_>,
    workspace: &str,
    instance: &str,
    generation: i64,
) -> Result<(), tokio_postgres::Error> {
    if let Some(found) = running(transaction, workspace, instance).await?
        && found.overdue
    {
        let stamp = Stamp {
            workspace,
            instance,
            run: None,
            actor: "system",
        };
        settle(
            transaction,
            &stamp,
            generation,
            &found,
            "failed",
            Some("timeout"),
        )
        .await?;
    }
    Ok(())
}

fn request_hash(workspace: &str, actor: &str, entry: &Registered) -> Vec<u8> {
    let digest: String = entry
        .digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let request = json!({"workspace":workspace,"instance":entry.instance.id,"actor":actor,
        "generation":entry.generation,"digest":digest});
    Sha256::digest(canonical(&request)).to_vec()
}

impl Directory {
    /// 独立核对附加表：格式 5、版本标记、表列、关键索引与本角色授权。不修复。
    pub async fn check_external(&self) -> Result<(), Error> {
        let client = self.connect().await?;
        let format: i32 = client
            .query_one("SELECT version FROM metric.format", &[])
            .await?
            .try_get(0)?;
        let marks = client
            .query("SELECT version FROM metric.sync_format", &[])
            .await?;
        let [mark] = marks.as_slice() else {
            return Err(Error::Unavailable);
        };
        if format != 5 || mark.try_get::<_, i32>(0)? != 1 {
            return Err(Error::Unavailable);
        }
        for (table, columns, privileges) in TABLES {
            client
                .batch_execute(&format!("SELECT {columns} FROM metric.{table} LIMIT 0"))
                .await?;
            for privilege in privileges.split(',') {
                let granted: bool = client
                    .query_one(
                        "SELECT has_table_privilege(current_user,$1::text,$2::text)",
                        &[&format!("metric.{table}"), &privilege],
                    )
                    .await?
                    .try_get(0)?;
                if !granted {
                    return Err(Error::Unavailable);
                }
            }
        }
        let names: Vec<&str> = INDEXES.to_vec();
        let found: i64 = client
            .query_one(
                "SELECT count(*) FROM pg_indexes
                 WHERE schemaname='metric' AND indexname::text = ANY($1::text[])",
                &[&names],
            )
            .await?
            .try_get(0)?;
        if usize::try_from(found) != Ok(INDEXES.len()) {
            return Err(Error::Unavailable);
        }
        Ok(())
    }

    pub(crate) async fn enroll(
        &self,
        workspace: &str,
        instance: &str,
        expected: i64,
        digest: &[u8; 32],
        config: &str,
    ) -> Result<i64, Error> {
        let mut client = self.connect().await?;
        let transaction = client.transaction().await?;
        transaction
            .execute(
                "INSERT INTO metric.provider_instances (workspace,instance) VALUES ($1,$2)
                 ON CONFLICT DO NOTHING",
                &[&workspace, &instance],
            )
            .await?;
        let row = lock(&transaction, workspace, instance)
            .await?
            .ok_or(Error::Unavailable)?;
        if row.enabled && row.digest.as_deref() == Some(&digest[..]) {
            transaction.commit().await?;
            return Ok(row.generation);
        }
        if row.generation != expected {
            return Err(Error::Conflict);
        }
        let generation = row.generation + 1;
        let stamp = Stamp {
            workspace,
            instance,
            run: None,
            actor: "system",
        };
        if let Some(found) = running(&transaction, workspace, instance).await? {
            settle(&transaction, &stamp, generation, &found, "superseded", None).await?;
        }
        if row.generation > 0 {
            let origin = format!("control/generation/{generation}");
            let blocks = vec![Block::instance("generation")];
            block(&transaction, &stamp, generation, &origin, blocks).await?;
        }
        transaction
            .execute(
                "UPDATE metric.provider_instances
                 SET generation=$3,config_digest=$4,config=$5,enabled=true,watermark=NULL
                 WHERE workspace=$1 AND instance=$2",
                &[&workspace, &instance, &generation, &&digest[..], &config],
            )
            .await?;
        event(&transaction, &stamp, "register", "ok", None, generation).await?;
        transaction.commit().await?;
        Ok(generation)
    }

    pub(crate) async fn disable(&self, workspace: &str, instance: &str) -> Result<(), Error> {
        let mut client = self.connect().await?;
        let transaction = client.transaction().await?;
        let row = lock(&transaction, workspace, instance)
            .await?
            .ok_or(Error::NotFound)?;
        let stamp = Stamp {
            workspace,
            instance,
            run: None,
            actor: "system",
        };
        if let Some(found) = running(&transaction, workspace, instance).await? {
            settle(
                &transaction,
                &stamp,
                row.generation,
                &found,
                "superseded",
                None,
            )
            .await?;
        }
        if row.enabled {
            let origin = format!("control/retire/{}", row.generation);
            let blocks = vec![Block::instance("retired")];
            block(&transaction, &stamp, row.generation, &origin, blocks).await?;
            transaction
                .execute(
                    "UPDATE metric.provider_instances SET enabled=false,watermark=NULL
                     WHERE workspace=$1 AND instance=$2",
                    &[&workspace, &instance],
                )
                .await?;
            event(&transaction, &stamp, "retire", "ok", None, row.generation).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// 登记或接管作业。返回租约时由调用方启动执行者。
    pub(crate) async fn begin_sync(
        &self,
        entry: &Registered,
        workspace: &str,
        actor: &str,
        key: &str,
    ) -> Result<(SyncRun, Option<Lease>), Error> {
        let instance = entry.instance.id.as_str();
        let mut client = self.connect().await?;
        let transaction = client.transaction().await?;
        let row = lock(&transaction, workspace, instance)
            .await?
            .ok_or(Error::NotFound)?;
        if !row.enabled
            || row.generation != entry.generation
            || row.digest.as_deref() != Some(&entry.digest[..])
        {
            return Err(Error::Conflict);
        }
        reap(&transaction, workspace, instance, row.generation).await?;
        let hash = request_hash(workspace, actor, entry);
        let stamp = Stamp {
            workspace,
            instance,
            run: None,
            actor,
        };
        let same = transaction
            .query_opt(
                &format!(
                    "SELECT {RUN},request_hash,lease_until > clock_timestamp(),inflight
                     FROM metric.sync_runs
                     WHERE workspace=$1 AND instance=$2 AND actor=$3 AND request_key=$4
                     FOR UPDATE"
                ),
                &[&workspace, &instance, &actor, &key],
            )
            .await?;
        let holder = uuid::Uuid::new_v4().to_string();
        let epoch = row.epoch + 1;
        let mut lease = Lease {
            workspace: workspace.to_owned(),
            instance: instance.to_owned(),
            run: String::new(),
            seq: 0,
            epoch,
            holder,
            generation: entry.generation,
            digest: entry.digest,
            actor: actor.to_owned(),
        };
        if let Some(same) = same {
            let found = run(&same)?;
            if same.try_get::<_, &[u8]>(15)? != hash {
                return Err(Error::Conflict);
            }
            if found.state != "running" {
                transaction.commit().await?;
                return Ok((found, None));
            }
            if same.try_get(16)? {
                return Err(Error::Conflict);
            }
            let inflight: Option<String> = same.try_get(17)?;
            let charge = match &inflight {
                Some(inflight) => {
                    let unsure = uncertain(inflight);
                    let charge = if unsure.scope == "identity" {
                        crate::provider::MAX_OBJECT_BYTES
                    } else {
                        crate::provider::MAX_PAGE_BYTES
                    };
                    let origin = format!("control/{}/{epoch}", found.id);
                    block(&transaction, &stamp, row.generation, &origin, vec![unsure]).await?;
                    i64::try_from(charge).map_err(|_| Error::Unavailable)?
                }
                None => 0,
            };
            let taken = transaction
                .query_one(
                    &format!(
                        "UPDATE metric.sync_runs SET lease_epoch=$4,holder=$5::text::uuid,
                             lease_until=least(clock_timestamp()+interval '90 seconds',deadline),
                             inflight=NULL,bytes=bytes+$6,
                             scan_id=scan_id+$7,
                             phase=CASE WHEN $7=1 THEN 'capabilities' ELSE phase END,
                             mode=CASE WHEN $7=1 THEN 'full' ELSE mode END,
                             cursor=CASE WHEN $7=1 THEN NULL ELSE cursor END,
                             candidate=CASE WHEN $7=1 THEN NULL ELSE candidate END
                         WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid
                         RETURNING {RUN}"
                    ),
                    &[
                        &workspace,
                        &instance,
                        &found.id,
                        &epoch,
                        &lease.holder,
                        &charge,
                        &i32::from(inflight.is_some()),
                    ],
                )
                .await?;
            transaction
                .execute(
                    "UPDATE metric.provider_instances SET lease_epoch=$3
                     WHERE workspace=$1 AND instance=$2",
                    &[&workspace, &instance, &epoch],
                )
                .await?;
            let stamp = Stamp {
                run: Some(&found.id),
                ..stamp
            };
            event(&transaction, &stamp, "takeover", "running", None, epoch).await?;
            transaction.commit().await?;
            lease.run.clone_from(&found.id);
            lease.seq = found.seq;
            return Ok((run(&taken)?, Some(lease)));
        }
        if let Some(found) = running(&transaction, workspace, instance).await? {
            if found.live {
                return Err(Error::Conflict);
            }
            let system = Stamp {
                actor: "system",
                ..stamp
            };
            settle(
                &transaction,
                &system,
                row.generation,
                &found,
                "superseded",
                None,
            )
            .await?;
        }
        lease.run = uuid::Uuid::new_v4().to_string();
        lease.seq = row.last_seq + 1;
        let deadline = entry.instance.job_deadline as f64;
        let created = transaction
            .query_one(
                &format!(
                    "WITH t AS (SELECT clock_timestamp() AS now)
                     INSERT INTO metric.sync_runs (workspace,instance,run_id,run_seq,actor,
                         request_key,request_hash,generation,config_digest,config,state,
                         lease_epoch,holder,lease_until,deadline,started_at)
                     SELECT $1,$2,$3::text::uuid,$4,$5,$6,$7,$8,$9,$10,'running',$11,
                         $12::text::uuid,
                         least(now+interval '90 seconds',now+make_interval(secs => $13)),
                         now+make_interval(secs => $13),now FROM t
                     RETURNING {RUN}"
                ),
                &[
                    &workspace,
                    &instance,
                    &lease.run,
                    &lease.seq,
                    &actor,
                    &key,
                    &hash,
                    &entry.generation,
                    &&entry.digest[..],
                    &entry.config,
                    &epoch,
                    &lease.holder,
                    &deadline,
                ],
            )
            .await?;
        transaction
            .execute(
                "UPDATE metric.provider_instances
                 SET last_seq=$3,current_run=$4::text::uuid,lease_epoch=$5
                 WHERE workspace=$1 AND instance=$2",
                &[&workspace, &instance, &lease.seq, &lease.run, &epoch],
            )
            .await?;
        let stamp = Stamp {
            run: Some(&lease.run),
            ..stamp
        };
        event(&transaction, &stamp, "start", "running", None, lease.seq).await?;
        transaction.commit().await?;
        Ok((run(&created)?, Some(lease)))
    }

    /// 读取本操作者的作业；顺带回收已到截止的运行作业。
    pub(crate) async fn observe_sync(
        &self,
        workspace: &str,
        instance: &str,
        actor: &str,
        id: &str,
    ) -> Result<SyncRun, Error> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(Error::NotFound);
        }
        let mut client = self.connect().await?;
        let transaction = client.transaction().await?;
        let row = lock(&transaction, workspace, instance)
            .await?
            .ok_or(Error::NotFound)?;
        reap(&transaction, workspace, instance, row.generation).await?;
        let found = transaction
            .query_opt(
                &format!(
                    "SELECT {RUN} FROM metric.sync_runs WHERE workspace=$1 AND instance=$2
                       AND run_id=$3::text::uuid AND actor=$4"
                ),
                &[&workspace, &instance, &id, &actor],
            )
            .await?
            .ok_or(Error::NotFound)?;
        transaction.commit().await?;
        Ok(run(&found)?)
    }

    /// 截止回收，供执行者在本地时钟到期时请控制端处理。
    pub(crate) async fn reap_sync(&self, workspace: &str, instance: &str) -> Result<(), Error> {
        let mut client = self.connect().await?;
        let transaction = client.transaction().await?;
        if let Some(row) = lock(&transaction, workspace, instance).await? {
            reap(&transaction, workspace, instance, row.generation).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) async fn stop_sync(
        &self,
        workspace: &str,
        instance: &str,
        actor: &str,
        id: &str,
    ) -> Result<SyncRun, Error> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(Error::NotFound);
        }
        let mut client = self.connect().await?;
        let transaction = client.transaction().await?;
        let row = lock(&transaction, workspace, instance)
            .await?
            .ok_or(Error::NotFound)?;
        reap(&transaction, workspace, instance, row.generation).await?;
        let select = format!(
            "SELECT {RUN} FROM metric.sync_runs WHERE workspace=$1 AND instance=$2
               AND run_id=$3::text::uuid AND actor=$4"
        );
        let found = transaction
            .query_opt(&select, &[&workspace, &instance, &id, &actor])
            .await?
            .ok_or(Error::NotFound)?;
        if run(&found)?.state == "running"
            && let Some(active) = running(&transaction, workspace, instance).await?
            && active.run == id
        {
            let stamp = Stamp {
                workspace,
                instance,
                run: None,
                actor,
            };
            let category = Some("cancelled");
            settle(
                &transaction,
                &stamp,
                row.generation,
                &active,
                "cancelled",
                category,
            )
            .await?;
        }
        let found = transaction
            .query_one(&select, &[&workspace, &instance, &id, &actor])
            .await?;
        transaction.commit().await?;
        Ok(run(&found)?)
    }

    pub(crate) async fn instance_status(
        &self,
        entry: &Registered,
        workspace: &str,
    ) -> Result<SyncStatus, Error> {
        let instance = entry.instance.id.as_str();
        self.reap_sync(workspace, instance).await?;
        let mut client = self.connect().await?;
        let transaction = client
            .build_transaction()
            .isolation_level(tokio_postgres::IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .await?;
        let head = transaction
            .query_opt(
                "SELECT generation,committed_at::text,last_full_at::text,drift,
                     enabled AND NOT EXISTS (SELECT FROM metric.sync_blocks b
                         WHERE b.workspace=i.workspace AND b.instance=i.instance
                           AND b.block_seq > i.covered_block_seq AND b.scope='instance'),
                     last_full_at IS NOT NULL,
                     COALESCE(extract(epoch FROM clock_timestamp()-last_full_at),0)::bigint
                 FROM metric.provider_instances i WHERE workspace=$1 AND instance=$2",
                &[&workspace, &instance],
            )
            .await?
            .ok_or(Error::NotFound)?;
        let runs = transaction
            .query(
                &format!(
                    "(SELECT {RUN},scan_id FROM metric.sync_runs
                      WHERE workspace=$1 AND instance=$2 AND state='running')
                     UNION ALL
                     (SELECT {RUN},scan_id FROM metric.sync_runs
                      WHERE workspace=$1 AND instance=$2 AND state<>'running'
                      ORDER BY run_seq DESC LIMIT 1)"
                ),
                &[&workspace, &instance],
            )
            .await?;
        let mut status = SyncStatus {
            state: String::new(),
            generation: head.try_get(0)?,
            last: None,
            running: None,
            queue: None,
            committed_at: head.try_get(1)?,
            full_at: head.try_get(2)?,
            drift: head.try_get(3)?,
            blocks: BTreeMap::new(),
            failures: BTreeMap::new(),
        };
        for row in &runs {
            let found = run(row)?;
            if found.state == "running" {
                let scan: i32 = row.try_get(15)?;
                let queue = transaction
                    .query_one(
                        "SELECT count(*) FROM metric.sync_work
                         WHERE workspace=$1 AND instance=$2 AND run_id=$3::text::uuid
                           AND scan_id=$4 AND state='pending'",
                        &[&workspace, &instance, &found.id, &scan],
                    )
                    .await?;
                status.queue = Some(queue.try_get(0)?);
                status.running = Some(found);
            } else {
                status.last = Some(found);
            }
        }
        let trusted: bool = head.try_get(4)?;
        let synced: bool = head.try_get(5)?;
        let age: i64 = head.try_get(6)?;
        let completed = status
            .last
            .as_ref()
            .is_some_and(|last| last.state == "completed");
        status.state = instance_state(trusted, synced, age, entry, completed)
            .tag()
            .to_owned();
        for row in transaction
            .query(
                "SELECT b.reason,count(*) FROM metric.sync_blocks b
                 JOIN metric.provider_instances i USING (workspace,instance)
                 WHERE b.workspace=$1 AND b.instance=$2 AND b.block_seq > i.covered_block_seq
                 GROUP BY b.reason",
                &[&workspace, &instance],
            )
            .await?
        {
            status.blocks.insert(row.try_get(0)?, row.try_get(1)?);
        }
        for row in transaction
            .query(
                "SELECT category,count(*) FROM metric.sync_runs
                 WHERE workspace=$1 AND instance=$2 AND category IS NOT NULL GROUP BY category",
                &[&workspace, &instance],
            )
            .await?
        {
            status.failures.insert(row.try_get(0)?, row.try_get(1)?);
        }
        Ok(status)
    }

    pub(crate) async fn audit_events(
        &self,
        workspace: &str,
        instance: &str,
        after: i64,
        limit: i64,
    ) -> Result<Vec<SyncEvent>, Error> {
        let client = self.connect().await?;
        let rows = client
            .query(
                "SELECT event_seq,created_at::text,run_id::text,actor,action,outcome,category,amount
                 FROM metric.sync_events
                 WHERE workspace=$1 AND instance=$2 AND event_seq > $3
                 ORDER BY event_seq LIMIT $4",
                &[&workspace, &instance, &after, &limit],
            )
            .await?;
        rows.iter()
            .map(|row| {
                Ok(SyncEvent {
                    seq: row.try_get(0)?,
                    created_at: row.try_get(1)?,
                    run: row.try_get(2)?,
                    actor: row.try_get(3)?,
                    action: row.try_get(4)?,
                    outcome: row.try_get(5)?,
                    category: row.try_get(6)?,
                    amount: row.try_get(7)?,
                })
            })
            .collect()
    }

    /// 在一个语句快照内读取实例、隔离、在途标记与已提交指针。
    pub(crate) async fn committed_refs(
        &self,
        entry: &Registered,
        workspace: &str,
        after: i64,
        limit: i64,
    ) -> Result<Committed, Error> {
        let instance = entry.instance.id.as_str();
        let client = self.connect().await?;
        let rows = client
            .query(
                "WITH i AS (
                     SELECT i.*,
                         NOT EXISTS (SELECT FROM metric.sync_blocks b
                             WHERE b.workspace=i.workspace AND b.instance=i.instance
                               AND b.block_seq > i.covered_block_seq AND b.scope='instance')
                             AS trusted,
                         COALESCE(extract(epoch FROM clock_timestamp()-i.last_full_at),0)::bigint
                             AS age,
                         (SELECT r.inflight FROM metric.sync_runs r
                          WHERE r.workspace=i.workspace AND r.instance=i.instance
                            AND r.state='running') AS inflight,
                         (SELECT r.state FROM metric.sync_runs r
                          WHERE r.workspace=i.workspace AND r.instance=i.instance
                            AND r.state<>'running' ORDER BY r.run_seq DESC LIMIT 1) AS last
                     FROM metric.provider_instances i WHERE workspace=$1 AND instance=$2
                 )
                 SELECT i.enabled,i.generation,i.config_digest,i.trusted,
                     i.last_full_at IS NOT NULL,i.age,i.inflight,i.last,
                     r.ref_no,r.identity,r.namespace,r.name,r.state,r.reason,r.observation_id,
                     encode(o.digest,'hex'),o.payload,o.observed_at::text,r.missing_count,
                     r.tombstone,r.replaced,
                     EXISTS (SELECT FROM metric.sync_blocks b
                         WHERE b.workspace=i.workspace AND b.instance=i.instance
                           AND b.block_seq > i.covered_block_seq
                           AND (b.scope='instance'
                             OR (b.scope='identity' AND b.target=r.identity)
                             OR (b.scope='prefix' AND (b.target=r.namespace
                                 OR starts_with(r.namespace,left(b.target,-1) || ','))))),
                     i.committed_seq
                 FROM i LEFT JOIN metric.external_refs r
                     ON r.workspace=i.workspace AND r.instance=i.instance
                    AND r.run_id=i.committed_run AND r.scan_id=i.committed_scan AND r.ref_no > $3
                 LEFT JOIN metric.external_observations o ON o.observation_id=r.observation_id
                 ORDER BY r.ref_no LIMIT $4",
                &[&workspace, &instance, &after, &limit],
            )
            .await?;
        let head = rows.first().ok_or(Error::NotFound)?;
        if head.try_get::<_, i64>(1)? != entry.generation
            || head.try_get::<_, Option<&[u8]>>(2)? != Some(&entry.digest[..])
        {
            return Err(Error::Conflict);
        }
        let trusted = head.try_get::<_, bool>(0)? && head.try_get::<_, bool>(3)?;
        let completed = head.try_get::<_, Option<&str>>(7)? == Some("completed");
        let state = instance_state(
            trusted,
            head.try_get(4)?,
            head.try_get(5)?,
            entry,
            completed,
        );
        let inflight = head.try_get::<_, Option<&str>>(6)?.map(uncertain);
        let seq = head.try_get(22)?;
        let mut found = Vec::new();
        for row in &rows {
            let Some(ref_no) = row.try_get::<_, Option<i64>>(8)? else {
                continue;
            };
            let identity: String = row.try_get(9)?;
            let namespace: &str = row.try_get(10)?;
            let stored: &str = row.try_get(12)?;
            let observation: Option<i64> = row.try_get(14)?;
            let replaced: bool = row.try_get(20)?;
            let pending = inflight.as_ref().is_some_and(|block| match block.scope {
                "identity" => block.target == identity,
                "prefix" => {
                    let prefix = format!("{},", block.target.trim_end_matches(']'));
                    block.target == namespace || namespace.starts_with(&prefix)
                }
                _ => true,
            });
            let blocked = row.try_get::<_, bool>(21)? || pending;
            let reference = RefState::parse(stored).ok_or(Error::Unavailable)?;
            let shown = !replaced && visible(state, reference, blocked, observation.is_some());
            let effective = if state == InstanceState::Untrusted && reference == RefState::Active {
                RefState::Unverified.tag()
            } else {
                stored
            };
            found.push(ExternalRef {
                ref_no,
                identity,
                name: row.try_get(11)?,
                state: effective.to_owned(),
                reason: row.try_get(13)?,
                observation,
                digest: row.try_get(15)?,
                payload: if shown { row.try_get(16)? } else { None },
                observed_at: row.try_get(17)?,
                missing: row.try_get(18)?,
                tombstone: row.try_get(19)?,
                replaced,
                blocked,
                visible: shown,
            });
        }
        Ok(Committed {
            state,
            seq,
            refs: found,
        })
    }
}

/// 一次语句快照里的实例状态、已提交作业序号与一批引用。
pub(crate) struct Committed {
    pub(crate) state: InstanceState,
    pub(crate) seq: i64,
    pub(crate) refs: Vec<ExternalRef>,
}

/// 实例阻断优先，其次从未成功全量、全量到期，最后看最近终态。
fn instance_state(
    trusted: bool,
    synced: bool,
    age: i64,
    entry: &Registered,
    completed: bool,
) -> InstanceState {
    if !trusted {
        InstanceState::Untrusted
    } else if !synced {
        InstanceState::NeverSynced
    } else if age >= entry.instance.stale_after {
        InstanceState::Expired
    } else if completed {
        InstanceState::Fresh
    } else {
        InstanceState::Stale
    }
}
