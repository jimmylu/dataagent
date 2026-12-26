//! H6304：故障隔离与恢复。外部目录用脚本化服务加回环代理，受管发布与查询用真实 Doris。

use super::*;
use mysql::prelude::Queryable;

/// 后端实验库：只读账号、一张明细表。
fn laboratory(admin: &mut mysql::Conn, secret: &str) -> TestResult {
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    admin.query_drop(format!(
        "CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{secret}'"
    ))?;
    cluster::load_table(admin, "stock_detail", oracle::closing::snapshots()?)?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.stock_detail TO 'metric_reader'@'%'")?;
    Ok(())
}

#[test]
#[ignore = "requires temporary PostgreSQL and Docker with Doris 4.1.3"]
fn fault_isolation() -> TestResult {
    // 外部目录：首次同步成功后，让同步停在对象列表阶段再杀掉服务进程。
    let mut fixture = Fixture::new(9030)?;
    fixture.format5()?;
    fixture.external()?;
    let remote = Unity::start(world())?;
    let target: u16 = remote
        .endpoint()
        .rsplit(':')
        .next()
        .ok_or("endpoint")?
        .parse()?;
    let proxy = Proxy::start(target)?;
    let config = providers(&proxy.endpoint());
    let server = launch(&fixture, Some(&config))?;
    let first = synced(&server, "first")?;
    assert_eq!(
        (&first["state"], &first["category"]),
        (&json!("completed"), &Value::Null),
        "{first}"
    );
    let (state, snapshot, objects) = described(&server)?;
    assert_eq!(state, "fresh");
    assert_eq!(names(&objects), ["orders", "stock", "v_orders"]);

    remote.clear();
    proxy.hold(true);
    let started = success(catalog(
        &server,
        TOKEN,
        &["sync", "start", "uc", "--key", "held"],
    )?)?;
    let held = started["run"]["id"].as_str().ok_or("run id")?.to_owned();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !remote
        .calls()
        .iter()
        .any(|(_, target)| target.contains("/tables?"))
    {
        assert!(
            Instant::now() < deadline,
            "同步没有进入对象列表阶段：{:?}",
            remote.calls()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(server);
    assert_eq!(
        fixture.query(&format!(
            "SELECT state FROM metric.sync_runs WHERE run_id = '{held}'"
        ))?,
        "running"
    );

    // 重启后已提交快照与引用行不变；在途标记解除前，受影响范围的旧描述不展示。
    let server = launch(&fixture, Some(&config))?;
    let (state, after, objects) = described(&server)?;
    assert_eq!(
        (state.as_str(), after),
        ("fresh", snapshot),
        "中止的同步不应改变已提交快照"
    );
    assert!(
        objects.is_empty(),
        "在途标记未解除前不应展示旧描述：{objects:?}"
    );
    assert_eq!(
        fixture.query(
            "SELECT count(*) FROM metric.external_refs r
             JOIN metric.provider_instances i USING(workspace,instance)
             WHERE r.run_id=i.committed_run AND r.scan_id=i.committed_scan"
        )?,
        "3",
        "已提交的引用行不应改变"
    );
    // 租约到期后同一作业被接管并完成，对象重新展示。
    proxy.hold(false);
    fixture.run(&format!(
        "UPDATE metric.sync_runs SET lease_until = clock_timestamp() - interval '1 second'
         WHERE run_id = '{held}'"
    ))?;
    let taken = synced(&server, "held")?;
    assert_eq!(taken["id"], held, "租约到期后应由同一作业接管：{taken}");
    assert_eq!(taken["state"], "completed", "{taken}");
    let (state, _, objects) = described(&server)?;
    assert_eq!(
        (state.as_str(), names(&objects)),
        ("fresh", vec!["orders", "stock", "v_orders"])
    );

    // 外部目录不可用：同步失败，索引保留旧对象，错误类别记为 transient。
    proxy.refuse(true);
    let down = synced(&server, "down")?;
    proxy.refuse(false);
    assert_eq!(
        (&down["state"], &down["category"]),
        (&json!("failed"), &json!("transient")),
        "{down}"
    );
    let (state, _, objects) = described(&server)?;
    assert_eq!(state, "stale");
    assert_eq!(names(&objects), ["orders", "stock", "v_orders"]);
    let status = success(catalog(&server, TOKEN, &["sync", "status", "uc"])?)?;
    assert_eq!(status["state"], "stale");
    assert_eq!(status["failures"]["transient"], 1);

    // 撤权：不再可见的对象从索引里移除，其余保留。
    remote.edit(|store| store.denied.insert("lab.sales.v_orders".to_owned()));
    let revoked = synced(&server, "revoked")?;
    assert_eq!(revoked["state"], "completed", "{revoked}");
    let (state, _, objects) = described(&server)?;
    assert_eq!(state, "fresh");
    assert_eq!(names(&objects), ["orders", "stock"]);

    // 同步事件：每次作业都有记录，输出不带远端正文、对象名与凭据。
    let events = success(catalog(&server, TOKEN, &["sync", "events", "uc"])?)?;
    let listed = events["events"].as_array().ok_or("events")?;
    for run in [&first["id"], &json!(held), &down["id"], &revoked["id"]] {
        assert!(
            listed.iter().any(|event| event["run"] == *run),
            "作业 {run} 没有事件：{events}"
        );
    }
    assert!(listed.iter().any(|event| event["run"] == down["id"]
        && event["outcome"] == "failed"
        && event["category"] == "transient"));
    assert!(
        listed
            .iter()
            .any(|event| event["run"] == held && event["action"] == "takeover")
    );
    let text = events.to_string();
    for secret in [store::MARKER, BEARER, "orders", "v_orders"] {
        assert!(!text.contains(secret), "同步事件泄露了 {secret}：{text}");
    }
    drop(server);

    // 受管发布与查询：真实 Doris。
    let (_container, options, mut admin) = cluster::start(oracle::BUILD)?;
    let secret = uuid::Uuid::new_v4().to_string();
    laboratory(&mut admin, &secret)?;
    fixture.managed["bindings"][0]["reader"]["port"] =
        json!(mysql::Opts::from(options).get_tcp_port());
    let server = fixture.start_as(&secret)?;
    success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "init"],
        &fixture.draft,
    )?)?;

    // 并发发布：恰有一个成功，另一个得到 CONFLICT。
    let publish = |revision: i64, expected: i64, key: &str| {
        call(
            &server.1,
            TOKEN,
            &[
                "publish",
                "inventory_metrics",
                "--request",
                "-",
                "--key",
                key,
            ],
            &json!({"revision":revision,"expected_publication":expected,"expected_binding_version":7}),
        )
    };
    let (left, right) = std::thread::scope(|scope| {
        let thread = scope.spawn(|| publish(1, 0, "left").map_err(|error| error.to_string()));
        let second = publish(1, 0, "right");
        (thread.join(), second)
    });
    let left = left.map_err(|_| "worker")??;
    let right = right?;
    let (winner, loser) = if left.status.success() {
        (left, right)
    } else {
        (right, left)
    };
    assert_eq!(success(winner)?["publication"], 1);
    rejected(loser, 2, "CONFLICT")?;

    // 第二个发布之后，在途查询引用旧发布时被撤销。
    let mut next = fixture.draft.clone();
    next["expected_head"] = json!(1);
    // 新增的查询必须是读取器已批准清单里的计划，否则发布预检会拒绝。
    next["queries"].as_array_mut().ok_or("queries")?.push(json!({
        "name":"global",
        "sql":"SELECT CLOSING_SUM(stock, warehouse, snapshot_day) AS units, CLOSING_SUM(balance, warehouse, snapshot_day) AS amount FROM inventory_metrics WHERE snapshot_day >= DATE '2024-02-28' AND snapshot_day < DATE '2024-03-03'"
    }));
    success(call(
        &server.1,
        TOKEN,
        &[
            "save",
            "inventory_metrics",
            "--request",
            "-",
            "--key",
            "two",
        ],
        &next,
    )?)?;
    assert_eq!(success(publish(2, 1, "second")?)?["publication"], 2);
    let racing = uuid::Uuid::new_v4().to_string();
    fixture.run(&format!(
        "CREATE SEQUENCE metric.gate;
         GRANT USAGE,SELECT ON metric.gate TO catalog_test;
         CREATE FUNCTION metric.pause_query() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             PERFORM nextval('metric.gate');
             WHILE (SELECT last_value FROM metric.gate) < 2 LOOP
                 PERFORM pg_sleep(0.01);
             END LOOP;
             RETURN NEW;
         END $$;
         CREATE TRIGGER pause_query BEFORE INSERT ON metric.admissions FOR EACH ROW
           WHEN (NEW.query_id = '{racing}') EXECUTE FUNCTION metric.pause_query()"
    ))?;
    let flight = std::thread::scope(|scope| -> TestResult<Output> {
        let flight = scope.spawn(|| {
            call(
                &server.1,
                TOKEN,
                &["query", "--id", &racing, "--request", "-"],
                &json!({"model":"inventory_metrics","query_name":"regional","publication":1}),
            )
            .map_err(|error| error.to_string())
        });
        fixture.run(
            "SET statement_timeout=4000; DO $$ BEGIN WHILE NOT (SELECT is_called FROM metric.gate)
             LOOP PERFORM pg_sleep(0.01); END LOOP; END $$",
        )?;
        success(call(
            &server.1,
            TOKEN,
            &["revoke", "inventory_metrics", "--request", "-"],
            &json!({"publication":1,"reason":"incident"}),
        )?)?;
        fixture.run("SELECT nextval('metric.gate')")?;
        Ok(flight.join().map_err(|_| "worker")??)
    })?;
    rejected(flight, 2, "CANCELLED")?;
    fixture.run(&format!(
        "DO $$ BEGIN IF EXISTS (SELECT 1 FROM metric.events WHERE query_id='{racing}' AND action='run')
         THEN RAISE EXCEPTION 'revoked before dispatch'; END IF; END $$"
    ))?;

    // 每种情况都有审计事件。
    let report = success(audit(&server, TOKEN)?)?;
    let events = report["events"].as_array().ok_or("events")?;
    let has = |action: &str, outcome: &str| {
        events
            .iter()
            .any(|event| event["action"] == action && event["outcome"] == outcome)
    };
    assert!(has("publish", "success"), "{report}");
    assert!(has("publish", "CONFLICT"), "{report}");
    assert!(has("revoke", "accepted"), "{report}");
    assert!(
        events.iter().any(|event| event["query_id"] == racing),
        "被取消的查询没有事件：{report}"
    );

    // 回滚目标必须是没有被撤销的发布：被撤销的发布在绑定核对之前就被拒绝。
    for (head, key, number) in [(2, "three", 3), (3, "four", 4)] {
        next["expected_head"] = json!(head);
        success(call(
            &server.1,
            TOKEN,
            &["save", "inventory_metrics", "--request", "-", "--key", key],
            &next,
        )?)?;
        assert_eq!(
            success(publish(head + 1, number - 1, key)?)?["publication"],
            number
        );
    }
    drop(server);

    // 旧绑定缺失：回滚得到 BINDING_MISMATCH，并留下事件。
    fixture.managed["bindings"][0]["version"] = json!(8);
    let server = fixture.start_as(&secret)?;
    rejected(
        call(
            &server.1,
            TOKEN,
            &[
                "rollback",
                "inventory_metrics",
                "--request",
                "-",
                "--key",
                "restore",
            ],
            &json!({"publication":3,"expected_publication":4,"reason":"incident"}),
        )?,
        2,
        "BINDING_MISMATCH",
    )?;
    let report = success(audit(&server, TOKEN)?)?;
    assert!(
        report["events"]
            .as_array()
            .ok_or("events")?
            .iter()
            .any(|event| event["action"] == "rollback" && event["outcome"] == "BINDING_MISMATCH"),
        "{report}"
    );
    Ok(())
}
