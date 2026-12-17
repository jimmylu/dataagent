//! H5903：有限重试、超时、取消、首次失败，以及失败后旧索引与实例状态。

use std::time::{Duration, Instant};

use metric_catalog::provider::{Capabilities, ChangePage, Page, ProviderError};

use super::script::{Action, Raw, offset, table, target, upsert};
use super::*;

const FIELDS: &[(&str, &str)] = &[("k", "STRING")];

/// 根下三个对象，每页两个：一次全量是一页命名空间加两页对象。
fn world(capabilities: Capabilities) -> Arc<Script> {
    let script = Script::new(capabilities);
    script.namespace(&["lake"]);
    for (name, id) in [("o1", "1"), ("o2", "2"), ("o3", "3")] {
        script.put(table(&["lake"], name, Some(id), FIELDS));
    }
    script
}

/// 实例已无运行作业，且没有任何未到期的租约。
async fn released(owner: &Client, instance: &str) -> TestResult<bool> {
    let row = owner
        .query_one(
            "SELECT i.current_run IS NULL AND NOT EXISTS (SELECT FROM metric.sync_runs r
                 WHERE r.workspace=i.workspace AND r.instance=i.instance
                   AND (r.state='running' OR r.lease_until > clock_timestamp()))
             FROM metric.provider_instances i WHERE i.instance=$1",
            &[&instance],
        )
        .await?;
    Ok(row.try_get(0)?)
}

struct Case {
    name: &'static str,
    tune: fn(&mut Value),
    /// 作用在第一页对象上的规则。
    action: fn() -> Action,
    times: usize,
    /// 终态类别；为空表示完成。
    category: Option<&'static str>,
    retries: i64,
    /// 对象列举的总调用数与各次的重试序号。
    attempts: &'static [u32],
    /// 记入审计的重试类别。
    retried: Option<&'static str>,
    /// 至少经过的秒数：退避与超时都是真实等待。
    seconds: u64,
}

const CASES: &[Case] = &[
    Case {
        name: "retry_ok",
        tune: |config| config["max_retries"] = json!(2),
        action: || Action::Fail(ProviderError::Transient),
        times: 1,
        category: None,
        retries: 1,
        attempts: &[0, 1, 0],
        retried: Some("transient"),
        seconds: 1,
    },
    Case {
        name: "retry_exhausted",
        tune: |config| config["max_retries"] = json!(1),
        action: || Action::Fail(ProviderError::Transient),
        times: 2,
        category: Some("transient"),
        retries: 1,
        attempts: &[0, 1],
        retried: Some("transient"),
        seconds: 1,
    },
    Case {
        name: "rate_limited",
        tune: |config| config["max_retries"] = json!(1),
        action: || Action::Fail(ProviderError::RateLimited(2)),
        times: 1,
        category: None,
        retries: 1,
        attempts: &[0, 1, 0],
        retried: Some("rate_limited"),
        seconds: 2,
    },
    Case {
        name: "call_timeout",
        tune: |config| {
            config["max_retries"] = json!(1);
            config["call_timeout"] = json!(1);
        },
        action: || Action::Hang,
        times: 1,
        category: None,
        retries: 1,
        attempts: &[0, 1, 0],
        retried: Some("timeout"),
        seconds: 2,
    },
    Case {
        name: "job_timeout",
        tune: |config| {
            config["max_retries"] = json!(5);
            config["call_timeout"] = json!(1);
            config["job_deadline"] = json!(2);
        },
        action: || Action::Hang,
        times: 9,
        category: Some("timeout"),
        retries: 1,
        attempts: &[0],
        retried: Some("timeout"),
        seconds: 1,
    },
    Case {
        name: "first_failure",
        tune: |_| {},
        action: || Action::Fail(ProviderError::Transient),
        times: 1,
        category: Some("transient"),
        retries: 0,
        attempts: &[0],
        retried: None,
        seconds: 0,
    },
];

/// 暂时错误重试成功与耗尽、限流、单次与总超时、首次失败：次数、终态、租约释放与重放。
async fn retries(directory: &Arc<Directory>, owner: &Client) -> TestResult {
    let session = directory.session(TOKEN)?;
    for case in CASES {
        let id = format!("try_{}", case.name);
        let script = world(Script::capabilities(true));
        let mut config = instance(&id, "stable_id", json!([["lake"]]));
        (case.tune)(&mut config);
        enroll(directory, &config, 0, &script).await?;
        script.rule("objects", None, case.times, (case.action)());
        let clock = Instant::now();
        let run = sync(&session, &id, "only").await?;
        let name = case.name;
        assert!(
            clock.elapsed() >= Duration::from_secs(case.seconds),
            "{name}"
        );
        let state = if case.category.is_some() {
            "failed"
        } else {
            "completed"
        };
        assert_eq!(
            (run.state.as_str(), run.category.as_deref(), run.retries),
            (state, case.category, case.retries),
            "{name}: {run:?}"
        );
        assert!(run.finished_at.is_some(), "{name}");
        let attempts: Vec<u32> = script
            .calls()
            .iter()
            .filter(|call| call.operation == "objects")
            .map(|call| call.attempt)
            .collect();
        assert_eq!(attempts, case.attempts, "{name}");
        let events = session.sync_events(&id, 0, 100).await?;
        let retried: Vec<Option<&str>> = events
            .iter()
            .filter(|event| event.action == "retry")
            .map(|event| event.category.as_deref())
            .collect();
        let expected = vec![case.retried; usize::try_from(case.retries)?];
        assert_eq!(retried, expected, "{name}");
        assert!(released(owner, &id).await?, "{name}");

        // 重放同键返回原结果，不再调用远端。
        let calls = script.calls().len();
        assert_eq!(session.start_sync(&id, "only").await?, run, "{name}");
        assert_eq!(session.wait_sync(&id, &run.id).await?, run, "{name}");
        assert_eq!(script.calls().len(), calls, "{name}");
        let status = session.sync_status(&id).await?;
        let expected = if case.category.is_some() {
            "never_synced"
        } else {
            "fresh"
        };
        assert_eq!(status.state, expected, "{name}: {status:?}");
        assert_eq!(status.last.as_ref(), Some(&run), "{name}");
        assert_eq!(status.running, None, "{name}");
        let found = refs(directory, &id).await?;
        let visible = found.iter().filter(|item| item.visible).count();
        assert_eq!(
            visible,
            if case.category.is_some() { 0 } else { 3 },
            "{name}"
        );
        assert_eq!(found.len(), visible, "{name}");
    }
    Ok(())
}

/// 故障前已暂存新增与冲突：失败后指针、状态与完成时间都不变，没有半批。
/// 随后在运行中查看状态，再取消，核对隔离保留与恢复。
async fn half(directory: &Arc<Directory>, owner: &Client, hook: &Hook) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = world(Script::capabilities(true));
    let mut config = instance("half", "stable_id", json!([["lake"]]));
    config["page_size"] = json!(3);
    enroll(directory, &config, 0, &script).await?;
    let never = session.sync_status("half").await?;
    assert_eq!(
        (
            never.state.as_str(),
            &never.last,
            &never.running,
            never.queue
        ),
        ("never_synced", &None, &None, None)
    );
    assert_eq!(
        (&never.committed_at, &never.full_at, never.drift),
        (&None, &None, None)
    );
    assert!(refs(directory, "half").await?.is_empty());

    let first = completed(&session, "half", "first").await?;
    let before = refs(directory, "half").await?;
    let fresh = session.sync_status("half").await?;
    assert_eq!(fresh.state, "fresh");
    assert_eq!(fresh.drift, Some(0));

    let mut changed = table(&["lake"], "o1", Some("1"), FIELDS);
    changed.version = Some("2".to_owned());
    let mut other = changed.clone();
    other.version = Some("3".to_owned());
    let added = table(&["lake"], "n4", Some("4"), FIELDS);
    let page = Raw::Objects(Page {
        items: vec![changed, other, added],
        next: Some(offset(3)),
    });
    script.rule("objects", None, 1, Action::reply(page));
    script.rule("objects", None, 1, Action::Fail(ProviderError::Transient));
    let broken = failed(&session, "half", "second", "transient").await?;
    let staged = owner
        .query_one(
            "SELECT count(*),count(*) FILTER (WHERE conflict),
                 (SELECT count(*) FROM metric.external_refs r
                  WHERE r.instance='half' AND r.run_id=$1::text::uuid)
             FROM metric.external_observations o
             WHERE o.instance='half' AND o.run_id=$1::text::uuid",
            &[&broken.id],
        )
        .await?;
    assert_eq!(
        (
            staged.try_get::<_, i64>(0)?,
            staged.try_get::<_, i64>(1)?,
            staged.try_get::<_, i64>(2)?
        ),
        (2, 1, 0)
    );
    assert_eq!(refs(directory, "half").await?, before);
    let stale = session.sync_status("half").await?;
    assert_eq!(stale.state, "stale");
    assert_eq!(stale.last.as_ref(), Some(&broken));
    assert_eq!(
        (&stale.committed_at, &stale.full_at),
        (&fresh.committed_at, &fresh.full_at)
    );
    assert_eq!(stale.failures.get("transient"), Some(&1));
    let pointer: (String, i64) = {
        let row = owner
            .query_one(
                "SELECT committed_run::text,committed_seq FROM metric.provider_instances
                 WHERE instance='half'",
                &[],
            )
            .await?;
        (row.try_get(0)?, row.try_get(1)?)
    };
    assert_eq!(pointer, (first.id.clone(), 1));

    // 运行中仍取序号最大的已结束作业的状态，另列运行进度。
    let gate = Gate::new();
    let pause = Action::Pause(Arc::clone(&gate));
    script.rule("objects", Some(&target(&["lake"])), 1, pause);
    let started = session.start_sync("half", "third").await?;
    assert_eq!(started.state, "running");
    gate.arrived().await;
    let during = session.sync_status("half").await?;
    assert_eq!(during.state, "stale");
    assert_eq!(during.last.as_ref(), Some(&broken));
    let running = during
        .running
        .as_ref()
        .map(|run| (run.seq, run.phase.as_str()));
    assert_eq!(running, Some((3, "objects")));

    // 取消：终态、类别、租约释放；在途范围保守隔离，旧指针不动。
    let stopped = hook.count("stopped");
    let cancelled = session.cancel_sync("half", &started.id).await?;
    assert_eq!(
        (cancelled.state.as_str(), cancelled.category.as_deref()),
        ("cancelled", Some("cancelled"))
    );
    assert!(released(owner, "half").await?);
    let settled = fingerprint(owner).await?;
    gate.release();
    hook.wait("stopped", stopped + 1).await;
    assert_eq!(fingerprint(owner).await?, settled);
    assert_eq!(session.cancel_sync("half", &started.id).await?, cancelled);
    assert_eq!(session.wait_sync("half", &started.id).await?, cancelled);
    let calls = script.calls().len();
    assert_eq!(session.start_sync("half", "third").await?, cancelled);
    assert_eq!(script.calls().len(), calls);
    let after = session.sync_status("half").await?;
    assert_eq!(after.state, "stale");
    assert_eq!(after.blocks.get("inflight"), Some(&1));
    assert_eq!(after.committed_at, fresh.committed_at);
    let hidden = refs(directory, "half").await?;
    assert_eq!(hidden.len(), 3);
    for (old, new) in before.iter().zip(&hidden) {
        assert_eq!(
            (new.ref_no, new.observation, new.blocked, new.visible),
            (old.ref_no, old.observation, true, false)
        );
    }
    // 取消后的失败也不能解除隔离；只有成功全量可以。
    script.rule("objects", None, 1, Action::Fail(ProviderError::Transient));
    failed(&session, "half", "fourth", "transient").await?;
    assert!(
        refs(directory, "half")
            .await?
            .iter()
            .all(|item| item.blocked)
    );
    completed(&session, "half", "fifth").await?;
    let restored = refs(directory, "half").await?;
    assert_eq!(
        summary(&restored),
        [
            row("o1", "active", true),
            row("o2", "active", true),
            row("o3", "active", true)
        ]
    );
    assert!(session.sync_status("half").await?.blocks.is_empty());
    Ok(())
}

/// 成功后自然到期；增量成功不能延长全量有效期。
async fn expiry(directory: &Arc<Directory>, owner: &Client) -> TestResult {
    let session = directory.session(TOKEN)?;
    let capabilities = Capabilities {
        incremental: true,
        watermark: Some(b"w1".to_vec()),
        ..Script::capabilities(true)
    };
    let script = world(capabilities);
    let mut config = instance("expiry", "stable_id", json!([["lake"]]));
    config["stale_after"] = json!(3600);
    enroll(directory, &config, 0, &script).await?;
    completed(&session, "expiry", "full").await?;
    let age = |seconds: i64| {
        format!(
            "UPDATE metric.provider_instances
             SET last_full_at = last_full_at - interval '{seconds} seconds'
             WHERE instance='expiry'"
        )
    };

    // 距上次全量不足 min(12h, stale_after / 2) 时走增量；它推进水位，不刷新全量时间。
    owner.batch_execute(&age(1000)).await?;
    let before = session.sync_status("expiry").await?;
    let mut changed = table(&["lake"], "o2", Some("2"), FIELDS);
    changed.version = Some("2".to_owned());
    script.set_changes(vec![ChangePage {
        items: vec![upsert(changed)],
        next: None,
        watermark: Some(b"w2".to_vec()),
    }]);
    script.forget();
    let delta = completed(&session, "expiry", "delta").await?;
    assert_eq!(delta.mode, "incremental");
    assert_eq!(
        (
            script.count("changes"),
            script.count("objects"),
            delta.probes
        ),
        (1, 0, 0)
    );
    let after = session.sync_status("expiry").await?;
    assert_eq!(after.state, "fresh");
    assert_eq!(after.full_at, before.full_at);
    assert_ne!(after.committed_at, before.committed_at);
    let mark: String = value(
        owner,
        "SELECT convert_from(watermark,'UTF8') FROM metric.provider_instances
         WHERE instance='expiry'",
    )
    .await?;
    assert_eq!(mark, "w2");
    let found = refs(directory, "expiry").await?;
    let payload: Value =
        serde_json::from_str(named(&found, "o2")?.payload.as_deref().unwrap_or_default())?;
    assert_eq!(payload["version"], "2");

    // 全量到期：即使最近一次作业成功也是 expired，旧描述不再展示。
    owner.batch_execute(&age(2600)).await?;
    let expired = session.sync_status("expiry").await?;
    assert_eq!(expired.state, "expired");
    assert_eq!(
        expired.last.as_ref().map(|last| last.state.as_str()),
        Some("completed")
    );
    let hidden = refs(directory, "expiry").await?;
    assert_eq!(hidden.len(), 3);
    assert!(hidden.iter().all(|item| !item.visible && !item.blocked));
    assert!(
        hidden
            .iter()
            .all(|item| item.payload.is_none() && item.state == "active")
    );

    // 到期后的下一次启动强制全量，成功后恢复。
    script.forget();
    let full = completed(&session, "expiry", "again").await?;
    assert_eq!(full.mode, "full");
    assert_eq!(script.count("changes"), 0);
    let fresh = session.sync_status("expiry").await?;
    assert_eq!(fresh.state, "fresh");
    assert_ne!(fresh.full_at, expired.full_at);
    assert!(
        refs(directory, "expiry")
            .await?
            .iter()
            .all(|item| item.visible)
    );
    Ok(())
}

pub fn run() -> TestResult {
    let fixture = Fixture::new()?;
    let directory = fixture.directory()?;
    let hook = Hook::new();
    directory.sync_hook(Some(hook.clone()));
    runtime()?.block_on(async {
        let owner = fixture.owner().await?;
        retries(&directory, &owner).await?;
        half(&directory, &owner, &hook).await?;
        expiry(&directory, &owner).await
    })
}
