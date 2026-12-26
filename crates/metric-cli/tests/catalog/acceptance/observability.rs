//! H6305：审计与运行观测。受管查询用真实 Doris，外部目录用脚本化服务。

use super::*;
use mysql::prelude::Queryable;

#[test]
#[ignore = "requires temporary PostgreSQL and Docker with Doris 4.1.3"]
fn audit_and_status() -> TestResult {
    let (_container, options, mut admin) = cluster::start(oracle::BUILD)?;
    let secret = uuid::Uuid::new_v4().to_string();
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    admin.query_drop(format!(
        "CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{secret}'"
    ))?;
    cluster::load_table(&mut admin, "stock_detail", oracle::closing::snapshots()?)?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.stock_detail TO 'metric_reader'@'%'")?;

    let mut fixture = Fixture::new(mysql::Opts::from(options).get_tcp_port())?;
    fixture.format5()?;
    fixture.external()?;
    // 行数上限为 1：单行查询成功，多行查询在执行阶段失败。
    // 登记的查询必须是读取器已批准清单里的计划，否则发布预检会拒绝。
    fixture.reader = fixture.reader.replace("\"max_rows\":20", "\"max_rows\":1");
    fixture.managed["bindings"][0]["reader"]["max_rows"] = json!(1);
    let mut draft = fixture.draft.clone();
    draft["queries"].as_array_mut().ok_or("queries")?.push(json!({
        "name":"global",
        "sql":"SELECT CLOSING_SUM(stock, warehouse, snapshot_day) AS units, CLOSING_SUM(balance, warehouse, snapshot_day) AS amount FROM inventory_metrics WHERE snapshot_day >= DATE '2024-02-28' AND snapshot_day < DATE '2024-03-03'"
    }));
    let server = fixture.start_as(&secret)?;
    success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "init"],
        &draft,
    )?)?;
    success(call(
        &server.1,
        TOKEN,
        &[
            "publish",
            "inventory_metrics",
            "--request",
            "-",
            "--key",
            "release",
        ],
        &json!({"revision":1,"expected_publication":0,"expected_binding_version":7}),
    )?)?;

    // 成功与失败的查询都先准入，再有完成事件。
    let total = uuid::Uuid::new_v4().to_string();
    let ok = success(call(
        &server.1,
        TOKEN,
        &["query", "--id", &total, "--request", "-"],
        &json!({"model":"inventory_metrics","query_name":"global"}),
    )?)?;
    assert_eq!(ok["rows"].as_array().map(Vec::len), Some(1), "{ok}");
    // 行数超限在受管路径返回 413 `RESOURCE_LIMIT`（H4004），CLI 按 4xx 退出 2；修复前是 502
    // `BACKEND_FAILED`、退出 1。
    let crowded = uuid::Uuid::new_v4().to_string();
    rejected(
        call(
            &server.1,
            TOKEN,
            &["query", "--id", &crowded, "--request", "-"],
            &json!({"model":"inventory_metrics","query_name":"regional"}),
        )?,
        2,
        "RESOURCE_LIMIT",
    )?;
    assert_eq!(
        success(call(&server.1, TOKEN, &["status", &crowded], &Value::Null)?)?["state"],
        "failed"
    );

    // 撤销与恢复。
    success(call(
        &server.1,
        TOKEN,
        &["revoke", "inventory_metrics", "--request", "-"],
        &json!({"publication":1,"reason":"incident"}),
    )?)?;
    drop(server);
    // 未结任务由服务启动时的租约登记，插入后要重启才能被 recover 看到。
    let crashed = uuid::Uuid::new_v4().to_string();
    fixture.run(&format!(
        "INSERT INTO metric.admissions(workspace,query_id,actor,name,publication,query_name)
         VALUES('shop','{crashed}','peer','inventory_metrics',1,'regional')"
    ))?;
    let server = fixture.start_as(&secret)?;
    assert_eq!(
        success(call(&server.1, PEER, &["status", &crashed], &Value::Null)?)?["state"],
        "pending_review"
    );
    success(call(
        &server.1,
        TOKEN,
        &["recover", &crashed, "--request", "-"],
        &json!({"reason":"verified_stopped"}),
    )?)?;

    let report = success(audit(&server, TOKEN)?)?;
    let events = report["events"].as_array().ok_or("events")?;
    let has = |query: &str, action: &str, outcome: &str| {
        events.iter().any(|event| {
            event["query_id"] == query && event["action"] == action && event["outcome"] == outcome
        })
    };
    assert!(has(&total, "admit", "success"), "{report}");
    assert!(has(&total, "complete", "success"), "{report}");
    assert!(has(&crowded, "admit", "success"), "{report}");
    assert!(has(&crowded, "complete", "failed"), "{report}");
    assert!(has(&crashed, "recover", "accepted"), "{report}");
    assert!(
        events
            .iter()
            .any(|event| event["action"] == "publish" && event["outcome"] == "success"),
        "{report}"
    );
    assert!(
        events
            .iter()
            .any(|event| event["action"] == "revoke" && event["outcome"] == "accepted"),
        "{report}"
    );
    assert!(events.iter().all(|event| event["workspace"] == "shop"));
    assert_eq!(report["runtime"]["blocked"], false);
    let text = report.to_string();
    for hidden in [
        TOKEN,
        PEER,
        OTHER,
        "SELECT",
        "stock_detail",
        "definition",
        "temporary",
        secret.as_str(),
    ] {
        assert!(!text.contains(hidden), "审计输出泄露了 {hidden}：{text}");
    }

    // 另一个工作区只看得到自己的事件，也没有运行状态。
    let other = success(audit(&server, OTHER)?)?;
    let foreign = other["events"].as_array().ok_or("events")?;
    assert!(foreign.iter().all(|event| event["workspace"] == "other"));
    assert!(!foreign.iter().any(|event| event["query_id"] == total));
    assert!(other.get("runtime").is_none(), "{other}");
    drop(server);

    // 同步状态：最近完整同步时间、积压、结构漂移与错误类别。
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
    assert_eq!(synced(&server, "full")?["state"], "completed");
    let status = success(catalog(&server, TOKEN, &["sync", "status", "uc"])?)?;
    assert_eq!(status["state"], "fresh");
    let mut full_at = status["full_at"].as_str().ok_or("full_at")?.to_owned();
    assert!(!full_at.is_empty());
    assert!(
        status["queue"].is_null() && status["running"].is_null(),
        "{status}"
    );
    assert_eq!(status["drift"].as_i64(), Some(0), "{status}");
    assert_eq!(status["failures"], json!({}));

    // 积压只在作业运行期间给出：让同步停在对象列表阶段，读取运行中的作业与待处理单元数。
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
    let status = success(catalog(&server, TOKEN, &["sync", "status", "uc"])?)?;
    eprintln!("sync backlog while running: {status}");
    assert_eq!(status["running"]["id"], held, "{status}");
    assert!(status["queue"].is_i64(), "{status}");
    proxy.hold(false);
    assert_eq!(settled(&server, &held)?["state"], "completed");
    let status = success(catalog(&server, TOKEN, &["sync", "status", "uc"])?)?;
    assert!(
        status["queue"].is_null() && status["running"].is_null(),
        "{status}"
    );

    remote.edit(|store| {
        store.put(table(
            ["lab", "sales", "orders"],
            "EXTERNAL",
            "id-orders",
            200,
            &[
                ("id", "bigint", false),
                ("region", "string", true),
                ("amount", "decimal(12,3)", true),
                ("note", "string", true),
            ],
        ));
    });
    assert_eq!(synced(&server, "drift")?["state"], "completed");
    let status = success(catalog(&server, TOKEN, &["sync", "status", "uc"])?)?;
    assert_eq!(status["drift"].as_i64(), Some(1), "{status}");
    // 之后只比较"失败的同步不改写最近完整同步时间"，以这次成功同步后的时间为基准。
    full_at = status["full_at"].as_str().ok_or("full_at")?.to_owned();

    proxy.refuse(true);
    let down = synced(&server, "down")?;
    proxy.refuse(false);
    assert_eq!(down["category"], "transient", "{down}");
    let status = success(catalog(&server, TOKEN, &["sync", "status", "uc"])?)?;
    assert_eq!(status["state"], "stale");
    assert_eq!(status["failures"]["transient"], 1);
    assert_eq!(
        status["full_at"], full_at,
        "失败的同步不应改写最近完整同步时间"
    );
    let events = success(catalog(&server, TOKEN, &["sync", "events", "uc"])?)?;
    let text = format!("{status}{events}");
    for hidden in [
        store::MARKER,
        BEARER,
        "lab.sales",
        "orders",
        "uc-reader-token",
    ] {
        assert!(!text.contains(hidden), "同步输出泄露了 {hidden}：{text}");
    }
    Ok(())
}
