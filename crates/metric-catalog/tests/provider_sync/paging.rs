//! H5902：分页、去重、冲突暂存与各项上限。

use metric_catalog::provider::{Capabilities, Page};

use super::script::{Action, Raw, offset, summary as listed, table, target};
use super::*;

const SALES: &[&str] = &["lake", "sales"];
const OPS: &[&str] = &["lake", "ops"];

fn text(value: &[u8]) -> String {
    String::from_utf8_lossy(value).into_owned()
}

/// 空页、重叠根、跨页与页内重复、同轮异摘要，以及下一次一致全量的恢复。
async fn pages(directory: &Arc<Directory>, owner: &Client) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = Script::new(Script::capabilities(true));
    script.namespace(SALES);
    script.namespace(&["lake", "empty"]);
    script.namespace(OPS);
    let fields = [("id", "BIGINT"), ("amount", "DECIMAL(18,2)")];
    let first = table(SALES, "t1", Some("1"), &fields);
    script.push(first.clone());
    script.push(table(SALES, "t2", Some("2"), &fields));
    script.push(first);
    for (name, id) in [("t3", "3"), ("t4", "4"), ("t5", "5")] {
        script.push(table(SALES, name, Some(id), &fields));
    }
    let same = table(OPS, "x", Some("20"), &fields);
    script.push(same.clone());
    script.push(same);
    script.push(table(OPS, "c1", Some("21"), &fields));
    script.push(table(OPS, "c1", Some("21"), &[("id", "INT")]));
    // 第一页为空但带游标：必须继续读。
    let empty = Raw::Objects(Page {
        items: Vec::new(),
        next: Some(offset(0)),
    });
    script.rule("objects", Some(&target(SALES)), 1, Action::reply(empty));
    let config = instance("paging", "stable_id", json!([["lake", "sales"], ["lake"]]));
    assert_eq!(enroll(directory, &config, 0, &script).await?, 1);
    assert_eq!(enroll(directory, &config, 0, &script).await?, 1);

    let run = completed(&session, "paging", "first").await?;
    assert_eq!(script.count("capabilities"), 1);
    assert_eq!(script.count("namespaces"), 5, "{:?}", script.calls());
    assert_eq!(script.count("objects"), 8, "{:?}", script.calls());
    assert_eq!(script.count("object"), 0);
    let cursors: Vec<Option<String>> = script
        .calls()
        .iter()
        .filter(|call| call.operation == "objects" && call.target == target(SALES))
        .map(|call| call.cursor.as_deref().map(text))
        .collect();
    let expected = [None, Some("0"), Some("2"), Some("4")].map(|cursor| cursor.map(str::to_owned));
    assert_eq!(cursors, expected);
    assert_eq!(
        (run.mode.as_str(), run.pages, run.objects, run.duplicates),
        ("full", 13, 7, 3),
        "{run:?}"
    );
    assert_eq!((run.details, run.probes, run.retries), (0, 0, 0));

    // 每个身份一条候选，每个可见引用恰有一个指针；冲突只留证据，不形成指针。
    let staged: i64 = value(
        owner,
        "SELECT count(*) FROM metric.external_observations WHERE instance='paging'",
    )
    .await?;
    assert_eq!(staged, 7);
    let conflicts: (i64, i64) = {
        let row = owner
            .query_one(
                "SELECT count(*) FILTER (WHERE conflict), sum(duplicates)::bigint
                 FROM metric.external_observations WHERE instance='paging'",
                &[],
            )
            .await?;
        (row.try_get(0)?, row.try_get(1)?)
    };
    assert_eq!(conflicts, (1, 3));
    let found = refs(directory, "paging").await?;
    assert_eq!(
        summary(&found),
        [
            row("c1", "review", false),
            row("t1", "active", true),
            row("t2", "active", true),
            row("t3", "active", true),
            row("t4", "active", true),
            row("t5", "active", true),
            row("x", "active", true),
        ]
    );
    let mut identities: Vec<&str> = found.iter().map(|item| item.identity.as_str()).collect();
    identities.dedup();
    assert_eq!(identities.len(), 7);
    for item in &found {
        assert_eq!(
            item.visible,
            item.observation.is_some() && item.payload.is_some()
        );
    }
    let review = named(&found, "c1")?;
    assert_eq!(
        (review.reason.as_deref(), review.observation, &review.digest),
        (Some("conflict"), None, &None)
    );
    let pointers: i64 = value(
        owner,
        "SELECT count(DISTINCT r.observation_id) FROM metric.external_refs r
         JOIN metric.provider_instances i ON i.workspace=r.workspace AND i.instance=r.instance
            AND i.committed_run=r.run_id AND i.committed_scan=r.scan_id
         WHERE r.instance='paging'",
    )
    .await?;
    assert_eq!(pointers, 6);

    // 远端暂停期间：另一连接能锁同一实例行，控制入口与其他目录写入照常。
    script.remove(&[OPS[0].to_owned(), OPS[1].to_owned()], "c1");
    script.push(table(OPS, "c1", Some("21"), &fields));
    script.forget();
    let gate = Gate::new();
    let pause = Action::Pause(Arc::clone(&gate));
    script.rule("objects", Some(&target(OPS)), 1, pause);
    let started = session.start_sync("paging", "second").await?;
    gate.arrived().await;
    owner
        .batch_execute(
            "BEGIN;
             SELECT 1 FROM metric.provider_instances WHERE instance='paging' FOR UPDATE NOWAIT;
             COMMIT",
        )
        .await?;
    let status = session.sync_status("paging").await?;
    assert_eq!(status.state, "fresh");
    assert_eq!(
        status.running.as_ref().map(|run| run.id.as_str()),
        Some(started.id.as_str())
    );
    assert_eq!(status.last.as_ref().map(|last| last.seq), Some(1));
    assert!(status.queue.is_some_and(|queue| queue >= 1), "{status:?}");
    let other = Script::new(Script::capabilities(true));
    other.namespace(&["side"]);
    let side = instance("side", "stable_id", json!([["side"]]));
    assert_eq!(enroll(directory, &side, 0, &other).await?, 1);
    // 在途调用覆盖的范围暂不展示，其余旧描述照常。
    let during = refs(directory, "paging").await?;
    assert_eq!(
        (
            named(&during, "x")?.visible,
            named(&during, "x")?.blocked,
            named(&during, "t1")?.visible
        ),
        (false, true, true)
    );
    gate.release();
    let second = session.wait_sync("paging", &started.id).await?;
    assert_eq!(second.state, "completed", "{second:?}");
    let found = refs(directory, "paging").await?;
    let restored = named(&found, "c1")?;
    assert_eq!(
        (restored.state.as_str(), restored.visible, restored.ref_no),
        ("active", true, review.ref_no)
    );
    assert!(restored.observation.is_some());
    assert!(named(&found, "x")?.visible);
    Ok(())
}

/// 无稳定 ID：名称只用于定位，摘要缺详情时逐个按名称补全。
async fn names(directory: &Arc<Directory>) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = Script::new(Script::capabilities(false));
    script.namespace(&["lake", "raw"]);
    for name in ["n1", "n2", "n3"] {
        let full = table(&["lake", "raw"], name, None, &[("k", "STRING")]);
        script.push(listed(&full));
        script.detail(&["lake", "raw"], name, Ok(full));
    }
    let config = instance("names", "name", json!([["lake"]]));
    enroll(directory, &config, 0, &script).await?;
    let run = completed(&session, "names", "first").await?;
    let lookups: Vec<String> = script
        .calls()
        .into_iter()
        .filter(|call| call.operation == "object")
        .map(|call| call.target)
        .collect();
    assert_eq!(lookups, ["n1", "n2", "n3"]);
    assert_eq!((run.details, run.objects, run.probes), (3, 3, 0), "{run:?}");
    let found = refs(directory, "names").await?;
    assert_eq!(
        summary(&found),
        [
            row("n1", "active", true),
            row("n2", "active", true),
            row("n3", "active", true)
        ]
    );
    for item in &found {
        assert!(item.identity.contains(r#""name""#), "{}", item.identity);
        let payload: Value = serde_json::from_str(item.payload.as_deref().unwrap_or_default())?;
        assert_eq!(payload["fields"][0]["name"], "k");
        assert_eq!(payload["id"], Value::Null);
        assert_eq!(payload["unknown"], json!([]));
    }
    Ok(())
}

struct Limit {
    name: &'static str,
    /// 登记时的配置调整。
    tune: fn(&mut Value),
    /// 基线全量成功后的改动。
    arrange: fn(&Script),
    category: &'static str,
    state: &'static str,
}

fn base() -> Vec<(&'static str, &'static str)> {
    vec![("o1", "1"), ("o2", "2"), ("o3", "3")]
}

fn wide(name: &str, id: &str, bytes: usize) -> metric_catalog::provider::ObjectRecord {
    let mut record = table(&["lake"], name, Some(id), &[("k", "STRING")]);
    record.definition = Some("d".repeat(bytes));
    record
}

const LIMITS: &[Limit] = &[
    Limit {
        name: "cursor_loop",
        tune: |_| {},
        arrange: |script| {
            let again = Raw::Objects(Page {
                items: Vec::new(),
                next: Some(b"again".to_vec()),
            });
            script.rule("objects", None, 3, Action::reply(again));
        },
        category: "cursor_loop",
        state: "untrusted",
    },
    Limit {
        name: "page_items",
        tune: |_| {},
        arrange: |script| {
            let items = ["7", "8", "9"]
                .map(|id| table(&["lake"], &format!("p{id}"), Some(id), &[("k", "STRING")]));
            let page = Raw::Objects(Page {
                items: items.to_vec(),
                next: None,
            });
            script.rule("objects", None, 1, Action::reply(page));
        },
        category: "malformed",
        state: "untrusted",
    },
    Limit {
        name: "page_bytes",
        tune: |config| config["page_size"] = json!(20),
        arrange: |script| {
            for id in 10..27 {
                script.put(wide(&format!("w{id}"), &id.to_string(), 250_000));
            }
        },
        category: "malformed",
        state: "untrusted",
    },
    Limit {
        name: "object_bytes",
        tune: |_| {},
        arrange: |script| script.put(wide("o1", "1", 300_000)),
        category: "malformed",
        state: "untrusted",
    },
    Limit {
        name: "max_pages",
        tune: |config| config["max_pages"] = json!(3),
        arrange: |script| {
            script.put(table(&["lake"], "o4", Some("4"), &[("k", "STRING")]));
            script.put(table(&["lake"], "o5", Some("5"), &[("k", "STRING")]));
        },
        category: "resource_limit",
        state: "stale",
    },
    Limit {
        name: "max_bytes",
        tune: |config| config["max_bytes"] = json!(4096),
        arrange: |script| script.put(wide("o1", "1", 8192)),
        category: "resource_limit",
        state: "stale",
    },
    Limit {
        name: "max_objects",
        tune: |config| config["max_objects"] = json!(3),
        arrange: |script| script.put(table(&["lake"], "o4", Some("4"), &[("k", "STRING")])),
        category: "resource_limit",
        state: "stale",
    },
    Limit {
        name: "max_probes",
        tune: |config| config["max_probes"] = json!(1),
        arrange: |script| {
            script.remove(&["lake".to_owned()], "o1");
            script.remove(&["lake".to_owned()], "o2");
        },
        category: "resource_limit",
        state: "stale",
    },
];

/// 循环、过大页与对象、累计页/字节/对象/探测超限：错误码、实例状态与旧水位。
async fn limits(directory: &Arc<Directory>, owner: &Client) -> TestResult {
    let session = directory.session(TOKEN)?;
    for case in LIMITS {
        let id = format!("lim_{}", case.name);
        let capabilities = Capabilities {
            incremental: true,
            watermark: Some(b"w1".to_vec()),
            ..Script::capabilities(true)
        };
        let script = Script::new(capabilities.clone());
        script.namespace(&["lake"]);
        for (name, object) in base() {
            script.put(table(&["lake"], name, Some(object), &[("k", "STRING")]));
        }
        let mut config = instance(&id, "stable_id", json!([["lake"]]));
        (case.tune)(&mut config);
        enroll(directory, &config, 0, &script).await?;
        let baseline = completed(&session, &id, "base").await?;
        assert_eq!(baseline.objects, 3, "{}", case.name);
        let before = refs(directory, &id).await?;
        assert_eq!(before.iter().filter(|item| item.visible).count(), 3);

        // 第二次不再声明增量，必须全量；失败后旧水位与旧索引都不动。
        script.set_capabilities(Capabilities {
            incremental: false,
            watermark: Some(b"w2".to_vec()),
            ..capabilities
        });
        (case.arrange)(&script);
        let run = failed(&session, &id, "second", case.category).await?;
        assert_eq!(run.mode, "full", "{}", case.name);
        let status = session.sync_status(&id).await?;
        assert_eq!(status.state, case.state, "{}: {status:?}", case.name);
        assert_eq!(
            status.failures.get(case.category),
            Some(&1),
            "{}",
            case.name
        );
        let kept = owner
            .query_one(
                "SELECT convert_from(watermark,'UTF8'),committed_seq,last_full_seq
                 FROM metric.provider_instances WHERE instance=$1",
                &[&id],
            )
            .await?;
        assert_eq!(
            (
                kept.try_get::<_, &str>(0)?,
                kept.try_get::<_, i64>(1)?,
                kept.try_get::<_, Option<i64>>(2)?
            ),
            ("w1", 1, Some(1)),
            "{}",
            case.name
        );
        let after = refs(directory, &id).await?;
        let trusted = case.state == "stale";
        assert_eq!(after.len(), 3, "{}", case.name);
        for (old, new) in before.iter().zip(&after) {
            assert_eq!(
                (new.ref_no, new.observation, &new.digest),
                (old.ref_no, old.observation, &old.digest)
            );
            if trusted && case.name != "max_probes" {
                assert_eq!(new, old, "{}", case.name);
            }
            if !trusted {
                assert_eq!(
                    (new.state.as_str(), new.visible, new.blocked, &new.payload),
                    ("unverified", false, true, &None),
                    "{}",
                    case.name
                );
            }
        }
        let blocked = status.blocks.get(case.category).copied();
        assert_eq!(blocked, (!trusted).then_some(1), "{}", case.name);
    }
    Ok(())
}

pub fn run() -> TestResult {
    let fixture = Fixture::new()?;
    let directory = fixture.directory()?;
    runtime()?.block_on(async {
        let owner = fixture.owner().await?;
        pages(&directory, &owner).await?;
        names(&directory).await?;
        limits(&directory, &owner).await
    })
}
