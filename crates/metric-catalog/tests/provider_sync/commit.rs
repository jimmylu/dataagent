//! H5906：安装检查、原子切换、超时注入、规模、授权边界、审计与离线清理。

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use metric_catalog::Error;
use metric_catalog::provider::{ProviderError, Visibility};

use super::script::{Action, table};
use super::*;

const FIELDS: &[(&str, &str)] = &[("k", "STRING"), ("v", "BIGINT")];
/// 名称特意带可辨认的片段，便于核对审计脱敏。
const LAKE: &[&str] = &["lakehouse_x"];
const SCALE: usize = 50_000;

fn world(count: usize, version: &str) -> Arc<Script> {
    let script = Script::new(Script::capabilities(true));
    fill(&script, count, version);
    script
}

fn fill(script: &Script, count: usize, version: &str) {
    script.namespace(LAKE);
    for index in 1..=count {
        let id = index.to_string();
        let mut record = table(LAKE, &format!("tbl_{index}"), Some(&id), FIELDS);
        record.version = Some(version.to_owned());
        script.push(record);
    }
}

async fn count(owner: &Client, table: &str, run: &str) -> TestResult<i64> {
    let sql = format!("SELECT count(*) FROM metric.{table} WHERE run_id=$1::text::uuid");
    Ok(owner.query_one(&sql, &[&run]).await?.try_get(0)?)
}

fn pointers(refs: &[ExternalRef]) -> Vec<(i64, Option<i64>, bool)> {
    refs.iter()
        .map(|item| (item.ref_no, item.observation, item.visible))
        .collect()
}

/// 未安装附加表：检查与登记都不可用，同步入口找不到实例，既有升级检查不受影响。
async fn absent(fixture: &Fixture, directory: &Arc<Directory>) -> TestResult<Upgrade> {
    assert_eq!(
        directory.check_external().await.err(),
        Some(Error::Unavailable)
    );
    let script = world(1, "1");
    let config = instance("early", "stable_id", json!([LAKE]));
    let parsed = ProviderInstance::parse(&config.to_string())?;
    let refused = directory
        .register_provider("shop", parsed, 0, script.clone())
        .await;
    assert_eq!(refused.err(), Some(Error::Unavailable));
    let session = directory.session(TOKEN)?;
    assert_eq!(
        session.start_sync("early", "k").await.err(),
        Some(Error::NotFound)
    );
    assert_eq!(
        session.sync_status("early").await.err(),
        Some(Error::NotFound)
    );
    let owner = Directory::new(&fixture.config("postgres").to_string(), "temporary")?;
    Ok(owner.upgrade_registry(false).await?)
}

/// 安装不完整或版本不符时拒绝启用；重复安装修复缺失索引且不改数据。
async fn installed(fixture: &Fixture, directory: &Arc<Directory>, owner: &Client) -> TestResult {
    directory.check_external().await?;
    let breaks = [
        (
            "missing table",
            "ALTER TABLE metric.sync_work RENAME TO sync_work_x",
            "ALTER TABLE metric.sync_work_x RENAME TO sync_work",
        ),
        (
            "missing column",
            "ALTER TABLE metric.sync_events RENAME COLUMN amount TO amount_x",
            "ALTER TABLE metric.sync_events RENAME COLUMN amount_x TO amount",
        ),
        (
            "missing mark",
            "DELETE FROM metric.sync_format",
            "INSERT INTO metric.sync_format (version) VALUES (1)",
        ),
        (
            "wrong version",
            "UPDATE metric.sync_format SET version = 2",
            "UPDATE metric.sync_format SET version = 1",
        ),
        (
            "missing grant",
            "REVOKE UPDATE ON metric.sync_runs FROM catalog_test",
            "GRANT UPDATE ON metric.sync_runs TO catalog_test",
        ),
        (
            "missing index",
            "DROP INDEX metric.external_refs_identity",
            "",
        ),
    ];
    let script = world(1, "1");
    let config = instance("early", "stable_id", json!([LAKE]));
    for (name, damage, repair) in breaks {
        owner.batch_execute(damage).await?;
        assert_eq!(
            directory.check_external().await.err(),
            Some(Error::Unavailable),
            "{name}"
        );
        let parsed = ProviderInstance::parse(&config.to_string())?;
        let refused = directory
            .register_provider("shop", parsed, 0, script.clone())
            .await;
        assert_eq!(refused.err(), Some(Error::Unavailable), "{name}");
        if name == "wrong version" {
            // 未知版本上重复安装必须中止，不能覆盖标记。
            assert!(fixture.file("external").is_err());
        }
        if repair.is_empty() {
            fixture.install()?;
        } else {
            owner.batch_execute(repair).await?;
        }
        directory.check_external().await?;
    }
    let registered: i64 = value(owner, "SELECT count(*) FROM metric.provider_instances").await?;
    assert_eq!(registered, 0);
    // 服务角色在任何附加表上都没有删除或清空权。
    let tables: Vec<String> = TABLES.iter().map(|name| format!("metric.{name}")).collect();
    let deletable: i64 = owner
        .query_one(
            "SELECT count(*) FROM unnest($1::text[]) AS t(name)
             WHERE has_table_privilege('catalog_test', t.name, 'DELETE')
                OR has_table_privilege('catalog_test', t.name, 'TRUNCATE')",
            &[&tables],
        )
        .await?
        .try_get(0)?;
    assert_eq!(deletable, 0);
    Ok(())
}

/// 空的外部根：成功完成，没有引用。
async fn empty(directory: &Arc<Directory>) -> TestResult<(Value, Arc<Script>)> {
    let session = directory.session(TOKEN)?;
    let script = world(0, "1");
    let config = instance("empty", "stable_id", json!([LAKE]));
    assert_eq!(enroll(directory, &config, 0, &script).await?, 1);
    let run = completed(&session, "empty", "e1").await?;
    assert_eq!((run.pages, run.objects), (2, 0));
    assert!(refs(directory, "empty").await?.is_empty());
    let status = session.sync_status("empty").await?;
    assert_eq!((status.state.as_str(), status.drift), ("fresh", Some(0)));
    Ok((config, script))
}

/// 切换前注入错误：整笔回滚、隔离仍在、重放不重复、历史不丢失；再注入语句与锁超时。
async fn atomic(
    fixture: &Fixture,
    directory: &Arc<Directory>,
    owner: &Client,
    hook: &Hook,
) -> TestResult<SyncRun> {
    let session = directory.session(TOKEN)?;
    let script = world(3, "1");
    let mut config = instance("atomic", "stable_id", json!([LAKE]));
    config["page_size"] = json!(10);
    enroll(directory, &config, 0, &script).await?;
    let first = completed(&session, "atomic", "a1").await?;
    let one = refs(directory, "atomic").await?;
    assert_eq!(one.iter().filter(|item| item.visible).count(), 3);

    // tbl_1 换字段类型（结构漂移），tbl_2 收缩为部分可见。
    script.put(table(
        LAKE,
        "tbl_1",
        Some("1"),
        &[("k", "STRING"), ("v", "DOUBLE")],
    ));
    let mut narrow = table(LAKE, "tbl_2", Some("2"), &[("k", "STRING")]);
    narrow.visibility = Visibility::Partial;
    script.put(narrow);
    owner
        .batch_execute(
            "CREATE FUNCTION metric.inject() RETURNS trigger LANGUAGE plpgsql
                 AS $f$ BEGIN RAISE EXCEPTION 'injected'; END $f$;
             CREATE TRIGGER inject BEFORE INSERT ON metric.sync_events FOR EACH ROW
                 WHEN (NEW.action = 'commit') EXECUTE FUNCTION metric.inject()",
        )
        .await?;
    let broken = failed(&session, "atomic", "a2", "storage_unavailable").await?;
    let head = owner
        .query_one(
            "SELECT committed_run::text,committed_seq,drift,current_run IS NULL
             FROM metric.provider_instances WHERE instance='atomic'",
            &[],
        )
        .await?;
    let head: (String, i64, Option<i64>, bool) = (
        head.try_get(0)?,
        head.try_get(1)?,
        head.try_get(2)?,
        head.try_get(3)?,
    );
    assert_eq!(head, (first.id.clone(), 1, Some(0), true));
    // 候选索引已写完并封存，但没有被选中。
    let sealed: bool = owner
        .query_one(
            "SELECT sealed_block_seq IS NOT NULL FROM metric.sync_runs
             WHERE run_id=$1::text::uuid",
            &[&broken.id],
        )
        .await?
        .try_get(0)?;
    assert!(sealed);
    assert_eq!(count(owner, "external_refs", &broken.id).await?, 3);
    let two = refs(directory, "atomic").await?;
    let flags: Vec<(bool, bool)> = two
        .iter()
        .map(|item| (item.blocked, item.visible))
        .collect();
    assert_eq!(flags, [(false, true), (true, false), (false, true)]);
    for (old, new) in one.iter().zip(&two) {
        assert_eq!((new.ref_no, new.observation), (old.ref_no, old.observation));
    }
    let status = session.sync_status("atomic").await?;
    assert_eq!((status.state.as_str(), status.drift), ("stale", Some(0)));
    assert_eq!(status.blocks.get("shrunk"), Some(&1));
    assert_eq!(status.last.as_ref(), Some(&broken));

    // 重放同键：不再执行，不再写入，提交事件仍只有第一次的那一条。
    let calls = script.calls().len();
    let before = fingerprint(owner).await?;
    assert_eq!(session.start_sync("atomic", "a2").await?, broken);
    assert_eq!(session.wait_sync("atomic", &broken.id).await?, broken);
    assert_eq!(script.calls().len(), calls);
    assert_eq!(fingerprint(owner).await?, before);
    let commits: i64 = value(
        owner,
        "SELECT count(*) FROM metric.sync_events WHERE instance='atomic' AND action='commit'",
    )
    .await?;
    assert_eq!(commits, 1);

    owner
        .batch_execute("DROP TRIGGER inject ON metric.sync_events")
        .await?;
    completed(&session, "atomic", "a3").await?;
    let three = refs(directory, "atomic").await?;
    let states: Vec<(&str, Option<&str>, bool)> = three
        .iter()
        .map(|item| (item.state.as_str(), item.reason.as_deref(), item.visible))
        .collect();
    assert_eq!(
        states,
        [
            ("active", None, true),
            ("review", Some("shrunk"), false),
            ("active", None, true)
        ]
    );
    assert_ne!(three[0].observation, one[0].observation);
    assert_eq!(three[2].observation, one[2].observation);
    let status = session.sync_status("atomic").await?;
    assert_eq!((status.state.as_str(), status.drift), ("fresh", Some(1)));
    assert!(status.blocks.is_empty());
    // 第一轮的索引与观测仍可追溯。
    assert_eq!(count(owner, "external_refs", &first.id).await?, 3);
    assert_eq!(count(owner, "external_observations", &first.id).await?, 3);

    // 语句超时：切换语句被拖过预算，事务回滚，类别为 db_timeout。
    owner
        .batch_execute(
            "CREATE FUNCTION metric.slow() RETURNS trigger LANGUAGE plpgsql
                 AS $f$ BEGIN PERFORM pg_sleep(7); RETURN NEW; END $f$;
             CREATE TRIGGER slow BEFORE UPDATE ON metric.provider_instances FOR EACH ROW
                 WHEN (NEW.committed_seq IS DISTINCT FROM OLD.committed_seq)
                 EXECUTE FUNCTION metric.slow()",
        )
        .await?;
    let clock = Instant::now();
    failed(&session, "atomic", "a4", "db_timeout").await?;
    let spent = clock.elapsed();
    assert!(
        spent >= Duration::from_secs(4) && spent < Duration::from_secs(7),
        "{spent:?}"
    );
    owner
        .batch_execute("DROP TRIGGER slow ON metric.provider_instances")
        .await?;
    assert_eq!(
        pointers(&refs(directory, "atomic").await?),
        pointers(&three)
    );

    // 锁超时：另一连接持有实例行锁，切换等两秒后放弃，类别为 lock_timeout。
    let held = "BEGIN; SELECT 1 FROM metric.provider_instances WHERE instance='atomic' FOR UPDATE";
    let gate = hook.stop("commit", 1);
    let started = session.start_sync("atomic", "a5").await?;
    gate.arrived().await;
    let failures = hook.count("fail");
    owner.batch_execute(held).await?;
    let clock = Instant::now();
    gate.release();
    hook.wait("fail", failures + 1).await;
    let waited = clock.elapsed();
    owner.batch_execute("COMMIT").await?;
    assert!(
        waited >= Duration::from_millis(1900) && waited < Duration::from_secs(4),
        "{waited:?}"
    );
    let locked = session.wait_sync("atomic", &started.id).await?;
    assert_eq!(
        (locked.state.as_str(), locked.category.as_deref()),
        ("failed", Some("lock_timeout"))
    );
    // 入口同样只等两秒，没有建立作业。
    owner.batch_execute(held).await?;
    let clock = Instant::now();
    let refused = session.start_sync("atomic", "other").await;
    let waited = clock.elapsed();
    owner.batch_execute("COMMIT").await?;
    assert_eq!(refused.err(), Some(Error::Unavailable));
    assert!(
        waited >= Duration::from_millis(1900) && waited < Duration::from_secs(4),
        "{waited:?}"
    );
    let created: i64 = value(
        owner,
        "SELECT count(*) FROM metric.sync_runs WHERE instance='atomic' AND request_key='other'",
    )
    .await?;
    assert_eq!(created, 0);
    assert_eq!(
        pointers(&refs(directory, "atomic").await?),
        pointers(&three)
    );
    let last = completed(&session, "atomic", "a6").await?;

    // 状态指标：失败按类别计数，漂移取最近一次提交。
    let status = session.sync_status("atomic").await?;
    let expected: BTreeMap<String, i64> = ["db_timeout", "lock_timeout", "storage_unavailable"]
        .into_iter()
        .map(|category| (category.to_owned(), 1))
        .collect();
    assert_eq!(status.failures, expected);
    // 第二次成功全量得到同一份收缩后的投影，tbl_2 才推进到新观测，并记一次结构漂移。
    assert_eq!((status.state.as_str(), status.drift), ("fresh", Some(1)));
    let six = refs(directory, "atomic").await?;
    assert!(
        six.iter()
            .all(|item| item.state == "active" && item.visible)
    );
    assert_eq!(six[0].observation, three[0].observation);
    assert!(six[1].observation > three[1].observation);
    assert_eq!(status.last.as_ref(), Some(&last));
    assert!(fixture.log()?.contains("injected"));
    Ok(first)
}

/// 跨工作区与他人作业不可见，缺授权被拒，非法参数被拒。
async fn access(directory: &Arc<Directory>, run: &str) -> TestResult {
    let other = directory.session(OTHER)?;
    assert_eq!(
        other.start_sync("atomic", "k").await.err(),
        Some(Error::NotFound)
    );
    assert_eq!(
        other.wait_sync("atomic", run).await.err(),
        Some(Error::NotFound)
    );
    assert_eq!(
        other.cancel_sync("atomic", run).await.err(),
        Some(Error::NotFound)
    );
    assert_eq!(
        other.sync_status("atomic").await.err(),
        Some(Error::NotFound)
    );
    assert_eq!(
        other.sync_events("atomic", 0, 10).await.err(),
        Some(Error::NotFound)
    );
    let foreign = directory.external_refs("other", "atomic", 0, 10).await;
    assert_eq!(foreign.err(), Some(Error::NotFound));

    // 同工作区的另一操作者：看不到别人的作业，没有审计权。
    let peer = directory.session(PEER)?;
    assert_eq!(
        peer.wait_sync("atomic", run).await.err(),
        Some(Error::NotFound)
    );
    assert_eq!(
        peer.cancel_sync("atomic", run).await.err(),
        Some(Error::NotFound)
    );
    assert_eq!(
        peer.sync_events("atomic", 0, 10).await.err(),
        Some(Error::Forbidden)
    );
    assert_eq!(peer.sync_status("atomic").await?.state, "fresh");

    // 只有审计：能看状态与事件，不能启动、等待或取消。
    let viewer = directory.session(VIEWER)?;
    assert_eq!(
        viewer.start_sync("atomic", "k").await.err(),
        Some(Error::Forbidden)
    );
    assert_eq!(
        viewer.wait_sync("atomic", run).await.err(),
        Some(Error::Forbidden)
    );
    assert_eq!(
        viewer.cancel_sync("atomic", run).await.err(),
        Some(Error::Forbidden)
    );
    assert_eq!(viewer.sync_status("atomic").await?.state, "fresh");
    assert!(!viewer.sync_events("atomic", 0, 10).await?.is_empty());

    let guest = directory.session(GUEST)?;
    assert_eq!(
        guest.start_sync("atomic", "bad key").await.err(),
        Some(Error::Forbidden)
    );
    assert_eq!(
        guest.wait_sync("atomic", run).await.err(),
        Some(Error::Forbidden)
    );
    assert_eq!(
        guest.cancel_sync("atomic", run).await.err(),
        Some(Error::Forbidden)
    );
    assert_eq!(
        guest.sync_status("atomic").await.err(),
        Some(Error::Forbidden)
    );
    assert_eq!(
        guest.sync_events("atomic", 0, 10).await.err(),
        Some(Error::Forbidden)
    );

    let session = directory.session(TOKEN)?;
    assert_eq!(
        session.start_sync("atomic", "bad key").await.err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        session.start_sync("atomic", "").await.err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        session.start_sync("Atomic", "k").await.err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        session.start_sync("unknown", "k").await.err(),
        Some(Error::NotFound)
    );
    assert_eq!(
        session.wait_sync("atomic", "not-a-run").await.err(),
        Some(Error::NotFound)
    );
    let nobody = uuid::Uuid::new_v4().to_string();
    assert_eq!(
        session.wait_sync("atomic", &nobody).await.err(),
        Some(Error::NotFound)
    );
    for (after, limit) in [(0, 0), (0, 101), (-1, 10)] {
        let refused = session.sync_events("atomic", after, limit).await;
        assert_eq!(refused.err(), Some(Error::Invalid));
    }
    for limit in [0, 1001] {
        let refused = directory.external_refs("shop", "atomic", 0, limit).await;
        assert_eq!(refused.err(), Some(Error::Invalid));
    }
    Ok(())
}

/// 审计按事件序号分页，内容只有动作、结果、类别与计数。
async fn audit(directory: &Arc<Directory>) -> TestResult {
    let session = directory.session(VIEWER)?;
    let all = session.sync_events("atomic", 0, 100).await?;
    assert!(all.len() > 20 && all.len() < 100, "{}", all.len());
    let mut paged = Vec::new();
    loop {
        let after = paged.last().map_or(0, |event: &SyncEvent| event.seq);
        let page = session.sync_events("atomic", after, 2).await?;
        let last = page.len() < 2;
        assert!(page.len() <= 2);
        paged.extend(page);
        if last {
            break;
        }
    }
    assert_eq!(paged, all);
    let seqs: Vec<i64> = all.iter().map(|event| event.seq).collect();
    let expected: Vec<i64> = (1..=i64::try_from(all.len())?).collect();
    assert_eq!(seqs, expected);
    let actions: Vec<&str> = all.iter().map(|event| event.action.as_str()).collect();
    for action in ["register", "start", "objects", "prepare", "commit", "fail"] {
        assert!(actions.contains(&action), "{action}: {actions:?}");
    }
    assert!(
        all.iter()
            .all(|event| event.actor == "owner" || event.actor == "system")
    );
    let text = format!("{all:?}");
    for secret in [
        "tbl_",
        "lakehouse",
        "injected",
        "pg_sleep",
        "STRING",
        "catalog.test",
    ] {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
    Ok(())
}

struct Timing {
    statements: usize,
    /// 最慢语句与最长事务，毫秒。
    slowest: f64,
    longest: f64,
    waits: usize,
}

/// 日志里一行的时刻（当天毫秒）。
fn moment(clock: &str) -> Option<f64> {
    let mut parts = clock.split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    Some(((hours * 60.0 + minutes) * 60.0 + seconds) * 1000.0)
}

/// 从语句日志统计语句数、最慢语句、最长事务与锁等待。
fn timing(log: &str) -> Timing {
    let mut found = Timing {
        statements: 0,
        slowest: 0.0,
        longest: 0.0,
        waits: 0,
    };
    let mut open: BTreeMap<&str, f64> = BTreeMap::new();
    for line in log.lines() {
        if line.contains("still waiting for") {
            found.waits += 1;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let [
            _,
            clock,
            _,
            process,
            "LOG:",
            "duration:",
            spent,
            "ms",
            rest @ ..,
        ] = parts.as_slice()
        else {
            continue;
        };
        let (Ok(spent), Some(at)) = (spent.parse::<f64>(), moment(clock)) else {
            continue;
        };
        found.statements += 1;
        found.slowest = found.slowest.max(spent);
        match rest {
            ["statement:", "BEGIN" | "START", ..] => {
                open.insert(process, at - spent);
            }
            ["statement:", "COMMIT" | "ROLLBACK"] => {
                if let Some(from) = open.remove(process) {
                    let day = 86_400_000.0;
                    found.longest = found.longest.max((at - from + day) % day);
                }
            }
            _ => {}
        }
    }
    found
}

/// 停在切换前，放行后数切换事务的语句数。
async fn switch(
    fixture: &Fixture,
    session: &Session,
    hook: &Hook,
    instance: &str,
) -> TestResult<usize> {
    let gate = hook.stop("commit", 1);
    session.start_sync(instance, "switch").await?;
    gate.arrived().await;
    released(fixture, hook, &gate).await
}

/// 放行切换并等执行者退出，返回这段时间里的语句数。
async fn released(fixture: &Fixture, hook: &Hook, gate: &Gate) -> TestResult<usize> {
    let from = fixture.log()?.len();
    let stopped = hook.count("stopped");
    gate.release();
    hook.wait("stopped", stopped + 1).await;
    let log = fixture.log()?;
    Ok(timing(log.get(from..).unwrap_or_default()).statements)
}

/// 50000 个对象、每页 1000：初次全量后全部换版本再全量。
async fn scale(
    fixture: &Fixture,
    directory: &Arc<Directory>,
    owner: &Client,
    hook: &Hook,
) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = world(SCALE, "1");
    let mut config = instance("scale", "stable_id", json!([LAKE]));
    config["page_size"] = json!(1000);
    enroll(directory, &config, 0, &script).await?;
    let from = fixture.log()?.len();
    let clock = Instant::now();
    let first = completed(&session, "scale", "s1").await?;
    let initial = clock.elapsed();
    let total = i64::try_from(SCALE)?;
    assert_eq!(
        (first.pages, first.objects, first.duplicates),
        (51, total, 0)
    );
    let one = refs(directory, "scale").await?;
    assert_eq!(one.iter().filter(|item| item.visible).count(), SCALE);

    script.drop_namespace(LAKE);
    fill(&script, SCALE, "2");
    let clock = Instant::now();
    let sealing = hook.stop("seal", 1);
    let gate = hook.stop("commit", 1);
    let run = session.start_sync("scale", "s2").await?.id;
    sealing.arrived().await;
    // 候选索引已全部写完，尚未封存与切换：读者看到的仍是第一轮的完整集合。
    assert_eq!(count(owner, "external_refs", &run).await?, total);
    assert_eq!(pointers(&refs(directory, "scale").await?), pointers(&one));
    sealing.release();
    gate.arrived().await;
    assert_eq!(pointers(&refs(directory, "scale").await?), pointers(&one));
    let large = released(fixture, hook, &gate).await?;
    let log = fixture.log()?;
    let second = session.wait_sync("scale", &run).await?;
    let changed = clock.elapsed();
    assert_eq!(
        (second.state.as_str(), second.pages, second.objects),
        ("completed", 51, total)
    );
    let measured = timing(log.get(from..).unwrap_or_default());

    // 50000 个当前指针全部换成第二轮的观测，引用号不变；第一轮的索引与观测原样保留。
    let two = refs(directory, "scale").await?;
    assert_eq!(two.len(), SCALE);
    for (old, new) in one.iter().zip(&two) {
        assert!(new.visible && new.ref_no == old.ref_no && new.observation > old.observation);
    }
    let payload: Value = serde_json::from_str(two[0].payload.as_deref().unwrap_or_default())?;
    assert_eq!(payload["version"], "2");
    assert_eq!(count(owner, "external_refs", &first.id).await?, total);
    assert_eq!(
        count(owner, "external_observations", &first.id).await?,
        total
    );
    let kept: i64 = owner
        .query_one(
            "SELECT count(*) FROM metric.external_refs r JOIN metric.external_observations o
                 ON o.observation_id=r.observation_id
             WHERE r.run_id=$1::text::uuid AND o.payload::jsonb->>'version'='1'",
            &[&first.id],
        )
        .await?
        .try_get(0)?;
    assert_eq!(kept, total);

    // 切换语句数不随对象数增长：与三个对象的实例相同。
    let small = world(3, "1");
    enroll(
        directory,
        &instance("tiny", "stable_id", json!([LAKE])),
        0,
        &small,
    )
    .await?;
    let few = switch(fixture, &session, hook, "tiny").await?;
    assert!(few > 0);
    assert_eq!(large, few);

    // 每条语句与每个事务都在 5 秒预算内，没有锁等待。
    println!(
        "scale: objects={SCALE} initial={initial:?} changed={changed:?} statements={} \
         slowest_ms={:.1} longest_transaction_ms={:.1} lock_waits={} switch_statements={large}",
        measured.statements, measured.slowest, measured.longest, measured.waits
    );
    assert!(measured.slowest > 0.0 && measured.longest >= measured.slowest);
    assert!(measured.slowest < 5000.0 && measured.longest < 5000.0);
    assert_eq!(measured.waits, 0);
    Ok(())
}

async fn total(owner: &Client, table: &str, runs: &[&SyncRun]) -> TestResult<i64> {
    let mut sum = 0;
    for run in runs {
        sum += count(owner, table, &run.id).await?;
    }
    Ok(sum)
}

/// 脚本输出里各表的清理批次与合计。
fn cleaned(output: &str) -> TestResult<BTreeMap<String, (i64, i64)>> {
    let mut found: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for line in output.lines() {
        let Some((_, rest)) = line.split_once("NOTICE:  cleanup ") else {
            continue;
        };
        let parts: Vec<&str> = rest.split_whitespace().collect();
        let [kind, table, rows] = parts.as_slice() else {
            return Err(Failure(format!("notice {line}")));
        };
        let rows: i64 = rows.parse()?;
        let entry = found.entry((*table).to_owned()).or_default();
        if *kind == "batch" {
            assert!((1..=500).contains(&rows), "{line}");
            entry.0 += rows;
        } else {
            entry.1 = rows;
        }
    }
    Ok(found)
}

/// 离线清理：只动终态满 7 天的作业与满 90 天的事件，每批不超过 500 行。
async fn cleanup(
    fixture: &Fixture,
    directory: &Arc<Directory>,
    owner: &Client,
    hook: &Hook,
) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = world(1200, "1");
    let mut config = instance("clean", "stable_id", json!([LAKE]));
    config["page_size"] = json!(500);
    enroll(directory, &config, 0, &script).await?;
    // c1 成功；c2 在切换处失败，留下候选索引、暂存与任务；c3 第二页游标过期，重列后成功；
    // c4 成功但未满 7 天。
    let first = completed(&session, "clean", "c1").await?;
    owner
        .batch_execute(
            "CREATE TRIGGER inject BEFORE INSERT ON metric.sync_events FOR EACH ROW
                 WHEN (NEW.action = 'commit') EXECUTE FUNCTION metric.inject()",
        )
        .await?;
    let second = failed(&session, "clean", "c2", "storage_unavailable").await?;
    owner
        .batch_execute("DROP TRIGGER inject ON metric.sync_events")
        .await?;
    let open = Gate::new();
    open.release();
    script.rule("objects", None, 1, Action::Pause(open));
    script.rule(
        "objects",
        None,
        1,
        Action::Fail(ProviderError::CursorExpired),
    );
    let third = completed(&session, "clean", "c3").await?;
    let fourth = completed(&session, "clean", "c4").await?;
    let old = [&first, &second, &third];
    assert_eq!(count(owner, "external_refs", &second.id).await?, 1200);
    assert_eq!(
        count(owner, "external_observations", &third.id).await?,
        1700
    );

    // 另一个实例上有运行中的作业，开始时间再早也不清理。
    let busy = world(3, "1");
    enroll(
        directory,
        &instance("busy", "stable_id", json!([LAKE])),
        0,
        &busy,
    )
    .await?;
    let gate = hook.stop("precall", 4);
    let running = session.start_sync("busy", "b1").await?;
    gate.arrived().await;

    for (runs, age) in [
        (vec![&first.id, &second.id, &third.id], "7 days 1 minute"),
        (vec![&fourth.id], "6 days 23 hours 59 minutes"),
    ] {
        for run in runs {
            let sql = format!(
                "UPDATE metric.sync_runs SET finished_at = clock_timestamp() - interval '{age}',
                     started_at = started_at - interval '8 days' WHERE run_id=$1::text::uuid"
            );
            assert_eq!(owner.execute(&sql, &[run]).await?, 1);
        }
    }
    owner
        .execute(
            "UPDATE metric.sync_runs SET started_at = started_at - interval '30 days'
             WHERE run_id=$1::text::uuid",
            &[&running.id],
        )
        .await?;
    // 事件：c1 的刚满 90 天，c2 的差一小时。
    for (run, age) in [
        (&first.id, "90 days 1 minute"),
        (&second.id, "89 days 23 hours"),
    ] {
        let sql = format!(
            "UPDATE metric.sync_events SET created_at = clock_timestamp() - interval '{age}'
             WHERE run_id=$1::text::uuid"
        );
        assert!(owner.execute(&sql, &[run]).await? > 0);
    }
    let events = |run: &str| {
        let run = run.to_owned();
        async move { count(owner, "sync_events", &run).await }
    };
    let expired = events(&first.id).await?;
    let recent = events(&second.id).await?;

    let work = total(owner, "sync_work", &old).await?;
    let kept = [
        count(owner, "sync_work", &fourth.id).await?,
        count(owner, "external_observations", &fourth.id).await?,
        count(owner, "sync_work", &running.id).await?,
        count(owner, "external_observations", &running.id).await?,
    ];
    assert!(kept.iter().all(|rows| *rows > 0), "{kept:?}");
    let untouched = "SELECT md5(string_agg(t::text, '|' ORDER BY t::text)) FROM metric.";
    let stable = async || -> TestResult<(String, String, String)> {
        Ok((
            value(owner, &format!("{untouched}provider_instances t")).await?,
            value(owner, &format!("{untouched}sync_blocks t")).await?,
            value(
                owner,
                "SELECT md5(string_agg(checkpoint || COALESCE(encode(cursor,'hex'),''), '|'
                     ORDER BY run_seq))
                 FROM metric.sync_runs WHERE instance IN ('busy','scale','atomic')",
            )
            .await?,
        ))
    };
    let frozen = stable().await?;
    // 回拨时间之后的终态摘要，清理前后重放同键应原样返回。
    let mut summaries = Vec::new();
    for run in old {
        summaries.push(session.wait_sync("clean", &run.id).await?);
    }
    let before = refs(directory, "clean").await?;

    let found = cleaned(&fixture.script("external-cleanup")?)?;
    let expected: BTreeMap<String, (i64, i64)> = [
        ("sync_work", work),
        ("external_refs", 1200),
        // c2 的 1200 行暂存、c3 废弃扫描的 500 行与最终扫描里未被选中的 1200 行。
        ("external_observations", 2900),
        ("sync_runs", 3),
        ("sync_events", expired),
    ]
    .into_iter()
    .map(|(table, rows)| (table.to_owned(), (rows, rows)))
    .collect();
    assert_eq!(found, expected);

    // 清掉的：旧作业的任务、失败作业的候选与暂存、废弃扫描、检查点内容、过期事件。
    assert_eq!(total(owner, "sync_work", &old).await?, 0);
    assert_eq!(count(owner, "external_refs", &second.id).await?, 0);
    assert_eq!(count(owner, "external_observations", &second.id).await?, 0);
    assert_eq!(count(owner, "external_observations", &third.id).await?, 0);
    assert_eq!(
        (events(&first.id).await?, events(&second.id).await?),
        (0, recent)
    );
    let cleared: i64 = owner
        .query_one(
            "SELECT count(*) FROM metric.sync_runs WHERE instance='clean'
               AND checkpoint='{}' AND cursor IS NULL AND candidate IS NULL",
            &[],
        )
        .await?
        .try_get(0)?;
    assert_eq!(cleared, 3);
    // 留下的：成功作业的最终快照及其指向的观测、作业行与终态、隔离、实例行、
    // 未满期限的作业、运行中的作业。
    assert_eq!(count(owner, "external_refs", &first.id).await?, 1200);
    assert_eq!(
        count(owner, "external_observations", &first.id).await?,
        1200
    );
    assert_eq!(count(owner, "external_refs", &third.id).await?, 1200);
    let after = [
        count(owner, "sync_work", &fourth.id).await?,
        count(owner, "external_observations", &fourth.id).await?,
        count(owner, "sync_work", &running.id).await?,
        count(owner, "external_observations", &running.id).await?,
    ];
    assert_eq!(after, kept);
    assert_eq!(stable().await?, frozen);
    assert_eq!(refs(directory, "clean").await?, before);
    for run in &summaries {
        let key = format!("c{}", run.seq);
        assert_eq!(&session.start_sync("clean", &key).await?, run);
        assert_eq!(&session.wait_sync("clean", &run.id).await?, run);
    }
    let helper: i64 = value(
        owner,
        "SELECT count(*) FROM pg_indexes WHERE indexname='external_refs_cleanup'",
    )
    .await?;
    assert_eq!(helper, 0);
    directory.check_external().await?;

    // 再执行一次没有可清理的内容。
    let settled = fingerprint(owner).await?;
    let again = cleaned(&fixture.script("external-cleanup")?)?;
    assert!(again.values().all(|rows| *rows == (0, 0)), "{again:?}");
    assert_eq!(fingerprint(owner).await?, settled);

    // 清理后运行中的作业照常完成，实例照常同步。
    gate.release();
    let done = session.wait_sync("busy", &running.id).await?;
    assert_eq!(done.state, "completed");
    completed(&session, "clean", "c5").await?;
    assert_eq!(
        pointers(&refs(directory, "clean").await?),
        pointers(&before)
    );
    Ok(())
}

/// 停用与回退：停用立即阻断并移出登记表；配置去掉同步授权后入口被拒。
async fn rollback(
    fixture: &Fixture,
    directory: &Arc<Directory>,
    config: &Value,
    script: &Arc<Script>,
    upgrade: Upgrade,
) -> TestResult {
    let session = directory.session(TOKEN)?;
    directory.retire_provider("shop", "empty").await?;
    assert_eq!(
        session.start_sync("empty", "e2").await.err(),
        Some(Error::NotFound)
    );
    let gone = directory.external_refs("shop", "empty", 0, 10).await;
    assert_eq!(gone.err(), Some(Error::NotFound));
    // 重新启用要给出当前代次，并在合格全量前保持不可信。
    let parsed = ProviderInstance::parse(&config.to_string())?;
    let stale = directory
        .register_provider("shop", parsed, 0, script.clone())
        .await;
    assert_eq!(stale.err(), Some(Error::Conflict));
    assert_eq!(enroll(directory, config, 1, script).await?, 2);
    let status = session.sync_status("empty").await?;
    assert_eq!(status.state, "untrusted");
    assert_eq!(
        (
            status.blocks.get("retired"),
            status.blocks.get("generation")
        ),
        (Some(&1), Some(&1))
    );
    completed(&session, "empty", "e2").await?;
    assert_eq!(session.sync_status("empty").await?.state, "fresh");

    // 回退：部署配置去掉新授权字段，附加表留在库里不再被使用。
    let mut plain = fixture.config("catalog_test");
    for identity in plain["identities"].as_array_mut().into_iter().flatten() {
        if let Some(fields) = identity.as_object_mut() {
            fields.remove("managed");
        }
    }
    let reverted = Arc::new(Directory::new(&plain.to_string(), "temporary")?);
    let session = reverted.session(TOKEN)?;
    assert_eq!(
        session.start_sync("empty", "e3").await.err(),
        Some(Error::Forbidden)
    );
    assert_eq!(
        session.sync_status("empty").await.err(),
        Some(Error::Forbidden)
    );
    assert_eq!(
        session.sync_events("empty", 0, 10).await.err(),
        Some(Error::Forbidden)
    );
    // 既有的格式检查在安装前后结果相同。
    let owner = Directory::new(&fixture.config("postgres").to_string(), "temporary")?;
    assert_eq!(owner.upgrade_registry(false).await?, upgrade);
    Ok(())
}

pub fn run() -> TestResult {
    let settings = "-c log_min_duration_statement=0 -c log_parameter_max_length=0 \
                    -c log_lock_waits=on";
    let fixture = Fixture::base(settings)?;
    let directory = fixture.directory()?;
    let hook = Hook::new();
    directory.sync_hook(Some(hook.clone()));
    runtime()?.block_on(async {
        let owner = fixture.owner().await?;
        let upgrade = absent(&fixture, &directory).await?;
        fixture.install()?;
        installed(&fixture, &directory, &owner).await?;
        let (config, script) = empty(&directory).await?;
        let first = atomic(&fixture, &directory, &owner, &hook).await?;
        access(&directory, &first.id).await?;
        audit(&directory).await?;
        scale(&fixture, &directory, &owner, &hook).await?;
        // 重复安装不改已有数据。
        let before = fingerprint(&owner).await?;
        fixture.install()?;
        assert_eq!(fingerprint(&owner).await?, before);
        cleanup(&fixture, &directory, &owner, &hook).await?;
        rollback(&fixture, &directory, &config, &script, upgrade).await
    })
}
