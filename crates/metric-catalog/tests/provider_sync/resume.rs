//! H5905：租约、接管、替代、截止、旧持有者迟到、检查点上限与游标回退。

use std::time::Duration;

use metric_catalog::Error;
use metric_catalog::provider::{Capabilities, Page, ProviderError};

use super::script::{Action, Raw, table, target};
use super::*;

const FIELDS: &[(&str, &str)] = &[("k", "STRING")];
const LAKE: &[&str] = &["lake"];

/// 根下 `count` 个对象 o1..oN，稳定 ID 与序号相同。
fn world(count: usize, capabilities: Capabilities) -> Arc<Script> {
    let script = Script::new(capabilities);
    script.namespace(LAKE);
    for index in 1..=count {
        let id = index.to_string();
        script.put(table(LAKE, &format!("o{index}"), Some(&id), FIELDS));
    }
    script
}

fn incremental(mark: &[u8]) -> Capabilities {
    Capabilities {
        incremental: true,
        watermark: Some(mark.to_vec()),
        ..Script::capabilities(true)
    }
}

struct Held {
    epoch: i64,
    scan: i32,
    /// 租约到期与作业截止，纪元秒。
    until: f64,
    deadline: f64,
    bytes: i64,
}

async fn held(owner: &Client, run: &str) -> TestResult<Held> {
    let row = owner
        .query_one(
            "SELECT lease_epoch,scan_id,extract(epoch FROM lease_until)::float8,
                 extract(epoch FROM deadline)::float8,bytes
             FROM metric.sync_runs WHERE run_id=$1::text::uuid",
            &[&run],
        )
        .await?;
    Ok(Held {
        epoch: row.try_get(0)?,
        scan: row.try_get(1)?,
        until: row.try_get(2)?,
        deadline: row.try_get(3)?,
        bytes: row.try_get(4)?,
    })
}

/// 模拟执行者失联足够久：把租约拨到过去。
async fn expire(owner: &Client, run: &str) -> TestResult {
    let changed = owner
        .execute(
            "UPDATE metric.sync_runs SET lease_until = clock_timestamp() - interval '1 second'
             WHERE run_id=$1::text::uuid AND state='running'",
            &[&run],
        )
        .await?;
    assert_eq!(changed, 1);
    Ok(())
}

/// 放行被停住的旧执行者并等它退出，期间附加表不得有任何写入。
async fn silent(owner: &Client, hook: &Hook, gate: &Gate) -> TestResult {
    let before = fingerprint(owner).await?;
    let stopped = hook.count("stopped");
    gate.release();
    hook.wait("stopped", stopped + 1).await;
    assert_eq!(fingerprint(owner).await?, before);
    Ok(())
}

async fn actions(session: &Session, instance: &str, action: &str) -> TestResult<Vec<SyncEvent>> {
    let events = session.sync_events(instance, 0, 100).await?;
    Ok(events
        .into_iter()
        .filter(|event| event.action == action)
        .collect())
}

fn shape(refs: &[ExternalRef]) -> Vec<(String, String, Option<String>, bool)> {
    refs.iter()
        .map(|item| {
            let digest = item.digest.clone();
            (item.name.clone(), item.state.clone(), digest, item.visible)
        })
        .collect()
}

struct Lab<'a> {
    directory: &'a Arc<Directory>,
    /// 另一个进程的目录：没有钩子，用来接管。
    second: &'a Arc<Directory>,
    owner: &'a Client,
    hook: &'a Hook,
}

impl Lab<'_> {
    async fn enroll(&self, config: &Value, script: &Arc<Script>) -> TestResult {
        enroll(self.directory, config, 0, script).await?;
        enroll(self.second, config, 0, script).await?;
        Ok(())
    }
}

/// 页提交后执行者失联：活租约拒绝一切启动；过期后同键接管沿用作业、纪元加一，
/// 已完成页不重读，结果与不中断的对照一致。
async fn takeover(lab: &Lab<'_>) -> TestResult {
    let (owner, hook) = (lab.owner, lab.hook);
    let session = lab.directory.session(TOKEN)?;
    let other = lab.second.session(TOKEN)?;
    let plain = world(6, Script::capabilities(true));
    lab.enroll(&instance("plain", "stable_id", json!([LAKE])), &plain)
        .await?;
    let control = completed(&session, "plain", "k").await?;

    let script = world(6, Script::capabilities(true));
    lab.enroll(&instance("take", "stable_id", json!([LAKE])), &script)
        .await?;
    // 调用顺序：能力、命名空间、对象页一、二、三。先停在第二页前，再停在第三页前。
    let fourth = hook.stop("precall", 4);
    let fifth = hook.stop("precall", 1);
    let started = session.start_sync("take", "k").await?;
    assert_eq!(started.state, "running");
    fourth.arrived().await;
    let early = held(owner, &started.id).await?;
    tokio::time::sleep(Duration::from_millis(20)).await;
    fourth.release();
    fifth.arrived().await;
    let before = held(owner, &started.id).await?;
    // 每次持久化都续期，但不改纪元与截止，也不超过截止。
    assert!(before.until > early.until);
    assert_eq!(
        (before.epoch, before.deadline),
        (early.epoch, early.deadline)
    );
    assert!(before.until <= before.deadline);

    // 活租约：同键、他人同键、异键、另一进程同键都冲突，且不产生调用。
    let calls = script.calls();
    assert_eq!(calls.len(), 4);
    let peer = lab.directory.session(PEER)?;
    for attempt in [
        session.start_sync("take", "k").await,
        session.start_sync("take", "other").await,
        peer.start_sync("take", "k").await,
        other.start_sync("take", "k").await,
    ] {
        assert_eq!(attempt.err(), Some(Error::Conflict));
    }
    let unchanged = held(owner, &started.id).await?;
    assert_eq!(
        (unchanged.epoch, unchanged.until),
        (before.epoch, before.until)
    );

    expire(owner, &started.id).await?;
    let resumed = other.start_sync("take", "k").await?;
    assert_eq!(
        (resumed.id.as_str(), resumed.seq, resumed.state.as_str()),
        (started.id.as_str(), started.seq, "running")
    );
    let done = other.wait_sync("take", &started.id).await?;
    assert_eq!(
        (done.state.as_str(), done.category.as_deref()),
        ("completed", None)
    );
    let after = held(owner, &started.id).await?;
    assert_eq!(
        (after.epoch, after.scan, after.deadline),
        (before.epoch + 1, 1, before.deadline)
    );
    // 接管者只读第三页。
    let all = script.calls();
    let later: Vec<_> = all
        .iter()
        .skip(calls.len())
        .map(|call| (call.operation, call.cursor.clone()))
        .collect();
    assert_eq!(later, [("objects", Some(b"4".to_vec()))]);
    let counters = |run: &SyncRun| {
        let calls = (run.pages, run.details, run.probes, run.retries);
        (run.mode.clone(), run.objects, run.duplicates, calls)
    };
    assert_eq!(counters(&done), counters(&control));
    assert_eq!(
        shape(&refs(lab.second, "take").await?),
        shape(&refs(lab.directory, "plain").await?)
    );
    let taken = actions(&session, "take", "takeover").await?;
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].amount, after.epoch);
    assert_eq!(other.start_sync("take", "k").await?, done);
    silent(owner, hook, &fifth).await?;
    assert_eq!(script.calls().len(), 5);
    Ok(())
}

/// 执行者停在远端调用上：唤醒即续期；过期接管时在途范围先隔离，整轮重新协商。
async fn inflight(lab: &Lab<'_>) -> TestResult {
    let (owner, hook) = (lab.owner, lab.hook);
    let session = lab.directory.session(TOKEN)?;
    let other = lab.second.session(TOKEN)?;
    let script = Script::new(Script::capabilities(true));
    for (space, first) in [("a", 1), ("b", 3)] {
        script.namespace(&["lake", space]);
        for index in first..first + 2 {
            let id = index.to_string();
            script.put(table(
                &["lake", space],
                &format!("t{index}"),
                Some(&id),
                FIELDS,
            ));
        }
    }
    let config = instance("flight", "stable_id", json!([LAKE]));
    lab.enroll(&config, &script).await?;
    completed(&session, "flight", "base").await?;

    let gate = Gate::new();
    let side = target(&["lake", "b"]);
    script.rule("objects", Some(&side), 1, Action::Pause(Arc::clone(&gate)));
    let started = session.start_sync("flight", "k").await?;
    gate.arrived().await;
    let early = held(owner, &started.id).await?;
    let beats = hook.count("heartbeat");
    enroll(lab.directory, &config, 0, &script).await?;
    hook.wait("heartbeat", beats + 1).await;
    let mut renewed = held(owner, &started.id).await?;
    for _ in 0..200 {
        if renewed.until > early.until {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        renewed = held(owner, &started.id).await?;
    }
    assert!(renewed.until > early.until);
    assert_eq!(renewed.epoch, early.epoch);

    // 接管后的执行在另一子树失败：在途子树保持隔离，其余可见。
    expire(owner, &started.id).await?;
    let broken = Action::Fail(ProviderError::Transient);
    script.rule("objects", Some(&target(&["lake", "a"])), 1, broken);
    script.forget();
    let resumed = other.start_sync("flight", "k").await?;
    assert_eq!(resumed.id, started.id);
    let done = other.wait_sync("flight", &started.id).await?;
    assert_eq!(
        (done.state.as_str(), done.category.as_deref()),
        ("failed", Some("transient"))
    );
    let after = held(owner, &started.id).await?;
    assert_eq!((after.epoch, after.scan), (early.epoch + 1, 2));
    // 无法确认大小的在途响应按最大值计入累计字节。
    assert!(after.bytes - renewed.bytes >= 4 << 20);
    assert_eq!(script.count("capabilities"), 1);
    let origin: String = value(
        owner,
        "SELECT origin FROM metric.sync_blocks WHERE instance='flight' AND reason='inflight'",
    )
    .await?;
    assert_eq!(origin, format!("control/{}/{}", started.id, after.epoch));
    let masked: Vec<(String, bool, bool)> = refs(lab.second, "flight")
        .await?
        .iter()
        .map(|item| (item.name.clone(), item.blocked, item.visible))
        .collect();
    let expected = [("t1", false), ("t2", false), ("t3", true), ("t4", true)]
        .map(|(name, blocked)| (name.to_owned(), blocked, !blocked));
    assert_eq!(masked, expected);
    silent(owner, hook, &gate).await?;

    completed(&other, "flight", "next").await?;
    assert!(
        refs(lab.second, "flight")
            .await?
            .iter()
            .all(|item| item.visible)
    );
    assert!(other.sync_status("flight").await?.blocks.is_empty());
    Ok(())
}

/// 异键替代过期作业；配置变化后旧键哈希不同；升代直接替代活租约；截止后不再接管。
async fn replace(lab: &Lab<'_>) -> TestResult {
    let (owner, hook) = (lab.owner, lab.hook);
    let session = lab.directory.session(TOKEN)?;
    let script = world(2, Script::capabilities(true));
    let config = instance("super", "stable_id", json!([LAKE]));
    lab.enroll(&config, &script).await?;

    let gate = hook.stop("precall", 3);
    let old = session.start_sync("super", "k1").await?;
    gate.arrived().await;
    expire(owner, &old.id).await?;
    let next = completed(&session, "super", "k2").await?;
    assert_eq!((old.seq, next.seq), (1, 2));
    let ended = session.wait_sync("super", &old.id).await?;
    assert_eq!(
        (ended.state.as_str(), ended.category.as_deref()),
        ("superseded", None)
    );
    assert!(ended.finished_at.is_some());
    assert_eq!(session.start_sync("super", "k1").await?, ended);
    assert_eq!(actions(&session, "super", "supersede").await?.len(), 1);
    silent(owner, hook, &gate).await?;

    // 配置变化升代：旧键的请求哈希不同；过期的期望代次被拒。
    let mut changed = config.clone();
    changed["page_size"] = json!(3);
    assert_eq!(enroll(lab.directory, &changed, 1, &script).await?, 2);
    assert_eq!(
        session.start_sync("super", "k2").await.err(),
        Some(Error::Conflict)
    );
    let stale = ProviderInstance::parse(&config.to_string())?;
    let refused = lab
        .directory
        .register_provider("shop", stale, 1, script.clone())
        .await;
    assert_eq!(refused.err(), Some(Error::Conflict));

    // 升代不等租约过期：运行作业立即被替代，旧执行者的后续写入全部失效。
    let gate = hook.stop("precall", 3);
    let live = session.start_sync("super", "k3").await?;
    gate.arrived().await;
    assert_eq!(enroll(lab.directory, &config, 2, &script).await?, 3);
    let ended = session.wait_sync("super", &live.id).await?;
    assert_eq!(ended.state, "superseded");
    silent(owner, hook, &gate).await?;
    let fresh = completed(&session, "super", "k4").await?;
    assert_eq!(fresh.seq, 4);
    assert_eq!(session.sync_status("super").await?.generation, 3);

    // 截止：租约不超过截止；截止一到作业结为超时，同键重放只取回结果。
    let script = world(2, Script::capabilities(true));
    let mut config = instance("due", "stable_id", json!([LAKE]));
    config["call_timeout"] = json!(1);
    config["job_deadline"] = json!(1);
    lab.enroll(&config, &script).await?;
    let gate = hook.stop("precall", 3);
    let started = session.start_sync("due", "k").await?;
    gate.arrived().await;
    let lease = held(owner, &started.id).await?;
    assert!(lease.until <= lease.deadline);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let ended = session.start_sync("due", "k").await?;
    assert_eq!(
        (
            ended.id.as_str(),
            ended.state.as_str(),
            ended.category.as_deref()
        ),
        (started.id.as_str(), "failed", Some("timeout"))
    );
    assert_eq!(held(owner, &started.id).await?.epoch, lease.epoch);
    let failures = actions(&session, "due", "fail").await?;
    assert_eq!(failures.len(), 1);
    assert_eq!(
        (failures[0].actor.as_str(), failures[0].category.as_deref()),
        ("system", Some("timeout"))
    );
    silent(owner, hook, &gate).await?;
    assert_eq!(script.calls().len(), 2);
    Ok(())
}

/// 旧持有者在每一类写入点上迟到：被接管后放行，附加表零写入。
async fn late(lab: &Lab<'_>) -> TestResult {
    let (owner, hook) = (lab.owner, lab.hook);
    let session = lab.directory.session(TOKEN)?;
    let other = lab.second.session(TOKEN)?;
    for (point, nth) in [
        ("stage", 3),
        ("block", 1),
        ("prepare", 1),
        ("seal", 1),
        ("commit", 1),
        ("fail", 1),
    ] {
        let id = format!("late_{point}");
        let script = world(3, Script::capabilities(true));
        lab.enroll(&instance(&id, "stable_id", json!([LAKE])), &script)
            .await?;
        if point == "fail" {
            script.rule("objects", None, 1, Action::Fail(ProviderError::Transient));
        }
        let gate = hook.stop(point, nth);
        let started = session.start_sync(&id, "k").await?;
        gate.arrived().await;
        expire(owner, &started.id).await?;
        let resumed = other.start_sync(&id, "k").await?;
        assert_eq!(resumed.id, started.id, "{point}");
        let done = other.wait_sync(&id, &started.id).await?;
        assert_eq!(done.state, "completed", "{point}: {done:?}");
        silent(owner, hook, &gate).await?;
        let found = refs(lab.second, &id).await?;
        assert_eq!(
            found.iter().filter(|item| item.visible).count(),
            3,
            "{point}"
        );
        assert_eq!(session.wait_sync(&id, &started.id).await?, done, "{point}");
    }

    // 双活：接管者还在运行（停在远端调用上）时旧执行者醒来。两者作业号相同、租约有效，
    // 只有纪元不同（旧执行者留有在途标记，接管者另开扫描）；旧执行者的暂存必须被拒，
    // 接管者随后照常完成。
    let script = world(5, Script::capabilities(true));
    lab.enroll(&instance("late_twin", "stable_id", json!([LAKE])), &script)
        .await?;
    let gate = hook.stop("stage", 2);
    let started = session.start_sync("late_twin", "k").await?;
    gate.arrived().await;
    expire(owner, &started.id).await?;
    let remote = Gate::new();
    script.rule("objects", None, 1, Action::Pause(Arc::clone(&remote)));
    let resumed = other.start_sync("late_twin", "k").await?;
    assert_eq!(resumed.id, started.id);
    remote.arrived().await;
    let twin = held(owner, &started.id).await?;
    assert_eq!((twin.epoch, twin.scan), (2, 2));
    silent(owner, hook, &gate).await?;
    let state: String = owner
        .query_one(
            "SELECT state FROM metric.sync_runs WHERE run_id=$1::text::uuid",
            &[&started.id],
        )
        .await?
        .try_get(0)?;
    assert_eq!(state, "running");
    remote.release();
    let done = other.wait_sync("late_twin", &started.id).await?;
    assert_eq!((done.state.as_str(), done.objects), ("completed", 5));
    let found = refs(lab.second, "late_twin").await?;
    assert_eq!(found.iter().filter(|item| item.visible).count(), 5);

    // 续期：停在远端调用上的旧执行者在被接管后才醒来。
    let script = world(3, Script::capabilities(true));
    let config = instance("late_beat", "stable_id", json!([LAKE]));
    lab.enroll(&config, &script).await?;
    let gate = Gate::new();
    script.rule("objects", None, 1, Action::Pause(Arc::clone(&gate)));
    let started = session.start_sync("late_beat", "k").await?;
    gate.arrived().await;
    expire(owner, &started.id).await?;
    other.start_sync("late_beat", "k").await?;
    let done = other.wait_sync("late_beat", &started.id).await?;
    assert_eq!(done.state, "completed");
    let before = fingerprint(owner).await?;
    let (beats, stopped) = (hook.count("heartbeat"), hook.count("stopped"));
    enroll(lab.directory, &config, 0, &script).await?;
    hook.wait("heartbeat", beats + 1).await;
    hook.wait("stopped", stopped + 1).await;
    assert_eq!(fingerprint(owner).await?, before);
    gate.release();

    // 提交与解除隔离：旧执行者停在切换前，作业被替代，后继作业失败并留下实例级隔离。
    // 放行后既不能切换指针，也不能把隔离标为已覆盖。
    let script = world(3, Script::capabilities(true));
    let config = instance("late_switch", "stable_id", json!([LAKE]));
    lab.enroll(&config, &script).await?;
    completed(&session, "late_switch", "base").await?;
    let mut newer = table(LAKE, "o1", Some("1"), FIELDS);
    newer.version = Some("2".to_owned());
    script.put(newer);
    let gate = hook.stop("commit", 1);
    let started = session.start_sync("late_switch", "k1").await?;
    gate.arrived().await;
    expire(owner, &started.id).await?;
    script.rule("objects", None, 1, Action::Fail(ProviderError::Auth));
    failed(&other, "late_switch", "k2", "auth").await?;
    let pointers = refs(lab.second, "late_switch").await?;
    silent(owner, hook, &gate).await?;
    assert_eq!(refs(lab.second, "late_switch").await?, pointers);
    let status = session.sync_status("late_switch").await?;
    assert_eq!(status.state, "untrusted");
    assert_eq!(status.blocks.get("auth"), Some(&1));
    let ended = session.wait_sync("late_switch", &started.id).await?;
    assert_eq!(ended.state, "superseded");
    Ok(())
}

/// 游标与水位各 4096 字节可用，整个检查点不超过 16 KiB；多一个字节即按畸形处理。
async fn checkpoint(lab: &Lab<'_>) -> TestResult {
    let (owner, hook) = (lab.owner, lab.hook);
    let session = lab.directory.session(TOKEN)?;
    let cursor = vec![b'c'; 4096];
    let mark = vec![b'w'; 4096];
    let pages = |script: &Script, cursor: &[u8]| {
        let first = Page {
            items: vec![
                table(LAKE, "o1", Some("1"), FIELDS),
                table(LAKE, "o2", Some("2"), FIELDS),
            ],
            next: Some(cursor.to_vec()),
        };
        let second = Page {
            items: vec![table(LAKE, "o3", Some("3"), FIELDS)],
            next: None,
        };
        script.rule("objects", None, 1, Action::reply(Raw::Objects(first)));
        script.rule("objects", None, 1, Action::reply(Raw::Objects(second)));
    };

    let script = world(3, incremental(&mark));
    lab.enroll(&instance("cursor", "stable_id", json!([LAKE])), &script)
        .await?;
    pages(&script, &cursor);
    let gate = hook.stop("precall", 4);
    let started = session.start_sync("cursor", "k").await?;
    gate.arrived().await;
    let row = owner
        .query_one(
            "SELECT octet_length(cursor),octet_length(candidate),octet_length(checkpoint)
             FROM metric.sync_runs WHERE run_id=$1::text::uuid",
            &[&started.id],
        )
        .await?;
    let sizes: (i32, i32, i32) = (row.try_get(0)?, row.try_get(1)?, row.try_get(2)?);
    assert_eq!((sizes.0, sizes.1), (4096, 4096));
    assert!(
        sizes.2 <= 8192 && sizes.0 + sizes.1 + sizes.2 <= 16384,
        "{sizes:?}"
    );
    gate.release();
    let done = session.wait_sync("cursor", &started.id).await?;
    assert_eq!(done.state, "completed");
    let sent = script
        .calls()
        .into_iter()
        .filter_map(|call| call.cursor)
        .next_back();
    assert_eq!(sent, Some(cursor.clone()));
    let stored: i32 = value(
        owner,
        "SELECT octet_length(watermark) FROM metric.provider_instances WHERE instance='cursor'",
    )
    .await?;
    assert_eq!(stored, 4096);
    assert_eq!(refs(lab.directory, "cursor").await?.len(), 3);

    // 游标或水位超过上限：畸形，实例不可信，不写检查点。
    let script = world(3, Script::capabilities(true));
    lab.enroll(&instance("cursor_big", "stable_id", json!([LAKE])), &script)
        .await?;
    pages(&script, &[b'c'; 4097]);
    failed(&session, "cursor_big", "k", "malformed").await?;
    assert_eq!(script.count("objects"), 1);
    let script = world(3, incremental(&[b'w'; 4097]));
    lab.enroll(&instance("mark_big", "stable_id", json!([LAKE])), &script)
        .await?;
    failed(&session, "mark_big", "k", "malformed").await?;
    assert_eq!(script.calls().len(), 1);
    let largest: i32 = value(
        owner,
        "SELECT max(octet_length(checkpoint)+COALESCE(octet_length(cursor),0)
             +COALESCE(octet_length(candidate),0)) FROM metric.sync_runs",
    )
    .await?;
    assert!(largest <= 16384, "{largest}");
    Ok(())
}

async fn mark(owner: &Client, instance: &str) -> TestResult<Option<String>> {
    let row = owner
        .query_one(
            "SELECT convert_from(watermark,'UTF8') FROM metric.provider_instances
             WHERE instance=$1",
            &[&instance],
        )
        .await?;
    Ok(row.try_get(0)?)
}

/// 增量未声明、不支持或过期时回退全量一次；全量游标过期重列一次，再次过期即失败。
async fn fallbacks(lab: &Lab<'_>) -> TestResult {
    let owner = lab.owner;
    let session = lab.directory.session(TOKEN)?;
    let expired = || Action::Fail(ProviderError::CursorExpired);

    // 未声明增量：水位不保存，永远全量。全量游标过期在同一作业内重列一次。
    let capabilities = Capabilities {
        watermark: Some(b"wm-secret-0".to_vec()),
        ..Script::capabilities(true)
    };
    let script = world(3, capabilities);
    lab.enroll(&instance("fullonly", "stable_id", json!([LAKE])), &script)
        .await?;
    completed(&session, "fullonly", "f1").await?;
    let second = completed(&session, "fullonly", "f2").await?;
    assert_eq!(second.mode, "full");
    assert_eq!(script.count("changes"), 0);
    assert_eq!(mark(owner, "fullonly").await?, None);
    script.rule("objects", None, 1, expired());
    script.forget();
    let third = completed(&session, "fullonly", "f3").await?;
    assert_eq!(held(owner, &third.id).await?.scan, 2);
    assert_eq!(
        (script.count("capabilities"), script.count("objects")),
        (2, 3)
    );
    let before = refs(lab.directory, "fullonly").await?;
    script.rule("objects", None, 2, expired());
    let fourth = failed(&session, "fullonly", "f4", "cursor_expired").await?;
    assert_eq!(held(owner, &fourth.id).await?.scan, 2);
    assert_eq!(refs(lab.directory, "fullonly").await?, before);
    let restarts: Vec<i64> = actions(&session, "fullonly", "fallback")
        .await?
        .iter()
        .map(|event| event.seq)
        .collect();
    assert_eq!(restarts.len(), 2);

    for (id, error, category) in [
        ("unsupported", ProviderError::Unsupported, "unsupported"),
        ("outdated", ProviderError::CursorExpired, "cursor_expired"),
    ] {
        let script = world(3, incremental(b"wm-secret-1"));
        lab.enroll(&instance(id, "stable_id", json!([LAKE])), &script)
            .await?;
        completed(&session, id, "f1").await?;
        assert_eq!(mark(owner, id).await?.as_deref(), Some("wm-secret-1"));

        // 增量读取被拒：同一作业转全量一次，水位取新一轮协商的值。
        script.set_capabilities(incremental(b"wm-secret-2"));
        script.rule("changes", None, 1, Action::Fail(error));
        script.forget();
        let second = completed(&session, id, "f2").await?;
        assert_eq!(
            (second.mode.as_str(), held(owner, &second.id).await?.scan),
            ("full", 2)
        );
        let counts = ["capabilities", "changes", "objects"].map(|name| script.count(name));
        assert_eq!(counts, [2, 1, 2], "{id}");
        assert_eq!(mark(owner, id).await?.as_deref(), Some("wm-secret-2"));
        let fallback = actions(&session, id, "fallback").await?;
        assert_eq!(fallback.len(), 1, "{id}");
        assert_eq!(fallback[0].category.as_deref(), Some(category), "{id}");

        // 回退后的全量里游标过期：还能重列一次。
        script.rule("changes", None, 1, Action::Fail(error));
        script.rule("objects", None, 1, expired());
        let third = completed(&session, id, "f3").await?;
        assert_eq!(held(owner, &third.id).await?.scan, 3, "{id}");
        assert_eq!(actions(&session, id, "fallback").await?.len(), 3, "{id}");

        // 再过期即失败：增量水位已作废，旧索引原样，下一次只能全量。
        let before = refs(lab.directory, id).await?;
        script.rule("changes", None, 1, Action::Fail(error));
        script.rule("objects", None, 2, expired());
        failed(&session, id, "f4", "cursor_expired").await?;
        assert_eq!(mark(owner, id).await?, None, "{id}");
        assert_eq!(refs(lab.directory, id).await?, before, "{id}");
        script.forget();
        let fifth = completed(&session, id, "f5").await?;
        assert_eq!((fifth.mode.as_str(), script.count("changes")), ("full", 0));

        // 状态与审计不含水位或游标。
        let status = session.sync_status(id).await?;
        let events = session.sync_events(id, 0, 100).await?;
        let text = format!("{status:?}{events:?}");
        assert!(
            !text.contains("wm-secret") && !text.contains("secret"),
            "{text}"
        );
    }
    Ok(())
}

pub fn run() -> TestResult {
    let fixture = Fixture::new()?;
    let directory = fixture.directory()?;
    let second = fixture.directory()?;
    let hook = Hook::new();
    directory.sync_hook(Some(hook.clone()));
    runtime()?.block_on(async {
        let owner = fixture.owner().await?;
        let lab = Lab {
            directory: &directory,
            second: &second,
            owner: &owner,
            hook: &hook,
        };
        takeover(&lab).await?;
        inflight(&lab).await?;
        replace(&lab).await?;
        late(&lab).await?;
        checkpoint(&lab).await?;
        fallbacks(&lab).await
    })
}
