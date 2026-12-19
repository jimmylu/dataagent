//! H6301：端到端正确性。普通来源用运维手册的三行样例加一行未批准明细，第二张表用登记来源。

use super::*;
use metric_compiler::backend::{BackendTarget, Engine, Policy};
use metric_compiler::contract::{CompileRequest, SEMANTIC_PROFILE};
use mysql::prelude::Queryable;

const JSON: &str = "Content-Type: application/json\r\n";
const EAST_DEFINITION: &str = "version: 0.1\nsource: stock_detail_east\ndimensions:\n  - name: warehouse\n    expr: warehouse\nmeasures:\n  - name: units\n    expr: SUM(quantity)\n  - name: entries\n    expr: COUNT(*)\n";
const EAST_QUERY: &str = "SELECT warehouse, MEASURE(units) AS units, MEASURE(entries) AS entries FROM stock_detail_east_metrics GROUP BY warehouse";

/// 编译器为已发布模型给出的 Doris SQL，表名换成后端物理表。
fn compiled(snapshot: &Value, query: &str, physical: &str) -> TestResult<String> {
    let request = CompileRequest::from_json(&serde_json::to_vec(&json!({
        "input_dialect": "postgresql",
        "semantic_profile": SEMANTIC_PROFILE,
        "metric_view": {"name": snapshot["metric_view"]["name"], "definition": snapshot["metric_view"]["definition"]},
        "catalog": snapshot["catalog"],
        "query": query
    }))?)?;
    let plan = metric_compiler::compile(&request)?;
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some(oracle::BUILD.into());
    target.time_zone = Some("+00:00".into());
    let logical = snapshot["catalog"]["tables"][0]["name"]
        .as_str()
        .ok_or("table name")?;
    Ok(plan
        .emit_doris_for_table(
            &target,
            logical,
            &format!("internal.readonly_lab.{physical}"),
        )?
        .sql)
}

/// 后端审计日志里的语句：先读 FE 日志文件，没有再查审计表。
fn doris_statements(port: u16, admin: &mut mysql::Conn) -> TestResult<Vec<String>> {
    // 容器把 9030 发布到随机宿主端口，按镜像列出后用发布端口认出本次的容器。
    let listed = Command::new("docker")
        .args([
            "ps",
            "--filter",
            "ancestor=apache/doris:all-in-one-4.1.3",
            "--format",
            "{{.Names}} {{.Ports}}",
        ])
        .output()?;
    assert!(listed.status.success(), "{listed:?}");
    let published = format!("127.0.0.1:{port}->");
    let name = String::from_utf8(listed.stdout)?
        .lines()
        .find(|line| line.contains(&published))
        .and_then(|line| line.split_whitespace().next())
        .ok_or("找不到后端容器")?
        .to_owned();
    let mut statements = Vec::new();
    let log = Command::new("docker")
        .args([
            "exec",
            &name,
            "cat",
            "/opt/apache-doris/fe/log/fe.audit.log",
        ])
        .output()?;
    if log.status.success() {
        for line in String::from_utf8_lossy(&log.stdout).lines() {
            if let Some((_, sql)) = line
                .split_once("|Stmt=")
                .or_else(|| line.split_once("|stmt="))
            {
                statements.push(sql.to_owned());
            }
        }
    }
    if statements.is_empty() {
        for row in admin.query::<mysql::Row, _>("SELECT stmt FROM __internal_schema.audit_log")? {
            statements.push(cluster::text(&row, "stmt")?);
        }
    }
    Ok(statements)
}

/// 按行排序后的结果。登记来源的 `bigint_v1` 许可不允许 ORDER BY 与行过滤
/// （模型定义的 `filter` 与查询的 `WHERE` 都被拒绝），结果顺序由后端决定。
fn ordered(rows: &Value) -> TestResult<Value> {
    let mut rows = rows.as_array().ok_or("rows")?.clone();
    rows.sort_by_key(|row| row.to_string());
    Ok(Value::Array(rows))
}

/// 把查询结果读成文本行。
fn cells(rows: Vec<mysql::Row>, columns: &[&str]) -> TestResult<Vec<Vec<String>>> {
    rows.iter()
        .map(|row| {
            columns
                .iter()
                .map(|column| cluster::text(row, column))
                .collect()
        })
        .collect()
}

#[test]
#[ignore = "requires temporary PostgreSQL and Docker with Doris 4.1.3"]
fn stock_detail_end_to_end() -> TestResult {
    let (_container, options, mut admin) = cluster::start(oracle::BUILD)?;
    let secret = uuid::Uuid::new_v4().to_string();
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    admin.query_drop(format!(
        "CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{secret}'"
    ))?;
    for statement in [
        "CREATE TABLE stock_detail (region BIGINT NULL, warehouse BIGINT NOT NULL, snapshot_day DATE NULL,
           approved BIGINT NOT NULL, quantity BIGINT NULL, amount DECIMAL(12,2) NULL)
         DUPLICATE KEY(region) DISTRIBUTED BY HASH(region) BUCKETS 1 PROPERTIES (\"replication_num\"=\"1\")",
        "CREATE TABLE stock_detail_east (region BIGINT NULL, warehouse BIGINT NOT NULL,
           approved BIGINT NOT NULL, quantity BIGINT NULL)
         DUPLICATE KEY(region) DISTRIBUTED BY HASH(region) BUCKETS 1 PROPERTIES (\"replication_num\"=\"1\")",
        "INSERT INTO stock_detail VALUES
           (1,10,'2024-02-28',1,3,3.20),(1,10,'2024-03-01',1,7,7.10),(1,20,'2024-02-29',1,5,5.50),
           (1,10,'2024-03-01',0,100,100.00)",
        "INSERT INTO stock_detail_east VALUES (2,30,1,4),(2,40,1,6),(2,30,1,1)",
        "GRANT SELECT_PRIV ON readonly_lab.* TO 'metric_reader'@'%'",
    ] {
        admin.query_drop(statement)?;
    }

    let port = mysql::Opts::from(options).get_tcp_port();
    let mut fixture = Fixture::new(port)?;
    fixture.format5()?;
    fixture.run(&std::fs::read_to_string("../metric-catalog/discovery.sql")?)?;
    fixture.run("GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
    fixture.config["identities"][0]["managed"]["register"] = json!(true);
    fixture.managed["discovery"] = json!({"connection":"warehouse","port":port,
        "paths":[["internal","readonly_lab","stock_detail_east"]]});
    let server = fixture.start_as(&secret)?;
    let registration = success(invoke(
        &server.1,
        TOKEN,
        "catalog",
        &["register", "--request", "-", "--key", "east"],
        &json!({"name":["local","default","stock_detail_east"],"connection":"warehouse",
            "path":["internal","readonly_lab","stock_detail_east"],"expected_version":0}),
    )?)?;
    assert_eq!(registration["version"], 1, "{registration}");
    drop(server);

    fixture.config["identities"][0]["access"]["models"] =
        json!(["inventory_metrics", "stock_detail_east_metrics"]);
    fixture.config["identities"][0]["access"]["objects"] =
        json!([{"id": registration["object_id"], "reference": true}]);
    fixture.config["identities"][0]["sources"] = json!(["stock", registration["object_id"]]);
    fixture.managed["registered"] = json!([{
        "object_id": registration["object_id"],
        "source_version": registration["version"],
        "version": 7,
        "contract": registration["contract"],
        "policy": "bigint_v1",
        "evidence": "acceptance-063",
        "expires_at": 4102444800i64,
        "grain": true,
        "columns": {"region": true, "warehouse": true, "approved": true, "quantity": true},
        "max_rows": 100,
        "max_bytes": 65536,
        "timeout_secs": 15
    }]);
    let server = fixture.start_as(&secret)?;
    let west_sql = fixture.draft["queries"][0]["sql"]
        .as_str()
        .ok_or("query")?
        .to_owned();
    let west = success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "west"],
        &fixture.draft,
    )?)?;
    let east = success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "east-model"],
        &json!({"name":"stock_detail_east_metrics","expected_head":0,"definition":EAST_DEFINITION,
            "sources":[{"id":registration["object_id"],"version":1}],
            "queries":[{"name":"by_warehouse","sql":EAST_QUERY}]}),
    )?)?;
    for (name, key) in [
        ("inventory_metrics", "release-west"),
        ("stock_detail_east_metrics", "release-east"),
    ] {
        let published = success(call(
            &server.1,
            TOKEN,
            &["publish", name, "--request", "-", "--key", key],
            &json!({"revision":1,"expected_publication":0,"expected_binding_version":7}),
        )?)?;
        assert_eq!(published["publication"], 1, "{name}: {published}");
    }

    // 手算：按仓库求和、每个仓库最后快照日的明细、第二张表的基础聚合。
    let sums = cells(
        admin.query(
            "SELECT warehouse, SUM(quantity) AS units FROM stock_detail
             WHERE approved = 1 GROUP BY warehouse ORDER BY warehouse",
        )?,
        &["warehouse", "units"],
    )?;
    assert_eq!(sums, [["10", "10"], ["20", "5"]], "未批准行不应计入");
    let closing = cells(
        admin.query(
            "SELECT d.warehouse, SUM(d.quantity) AS units, SUM(d.amount) AS amount
             FROM stock_detail d
             JOIN (SELECT warehouse, MAX(snapshot_day) AS last FROM stock_detail
                   WHERE approved = 1 GROUP BY warehouse) m
               ON d.warehouse = m.warehouse AND d.snapshot_day = m.last
             WHERE d.approved = 1 GROUP BY d.warehouse ORDER BY d.warehouse",
        )?,
        &["warehouse", "units", "amount"],
    )?;
    assert_eq!(closing.len(), 2);
    let units: i64 = closing
        .iter()
        .map(|row| row[1].parse::<i64>())
        .collect::<Result<Vec<_>, _>>()?
        .iter()
        .sum();
    let cents: i64 = closing
        .iter()
        .map(|row| row[2].replace('.', "").parse::<i64>())
        .collect::<Result<Vec<_>, _>>()?
        .iter()
        .sum();
    let west_expected = json!([[
        "1",
        units.to_string(),
        format!("{}.{:02}", cents / 100, cents % 100)
    ]]);
    assert_eq!(west_expected, json!([["1", "12", "12.60"]]));
    let east_expected = json!(cells(
        admin.query(
            "SELECT warehouse, SUM(quantity) AS units, COUNT(*) AS entries FROM stock_detail_east
             GROUP BY warehouse ORDER BY warehouse",
        )?,
        &["warehouse", "units", "entries"],
    )?);
    assert_eq!(east_expected, json!([["30", "5", "2"], ["40", "6", "1"]]));

    // 同一进程交替查询两张表上的不同模型；CLI 与原始 HTTP 的结果一致。
    let requests = [
        (
            json!({"model":"inventory_metrics","query_name":"regional"}),
            &west_expected,
        ),
        (
            json!({"model":"stock_detail_east_metrics","query_name":"by_warehouse"}),
            &east_expected,
        ),
    ];
    let mut ids = Vec::new();
    for _ in 0..3 {
        for (request, expected) in &requests {
            let id = uuid::Uuid::new_v4().to_string();
            let cli = success(call(
                &server.1,
                TOKEN,
                &["query", "--id", &id, "--request", "-"],
                request,
            )?)?;
            assert_eq!(
                ordered(&cli["rows"])?,
                ordered(expected)?,
                "{request}: {cli}"
            );
            assert_eq!(cli["binding_version"], 7);
            assert_eq!(cli["query_id"], id);
            let raw = uuid::Uuid::new_v4().to_string();
            let (status, body, _) = http(
                &server,
                TOKEN,
                "POST",
                &format!("/v1/assets/queries/{raw}"),
                JSON,
                Some(&request.to_string()),
            )?;
            assert_eq!(status, 200, "{body}");
            assert_eq!(
                ordered(&body["rows"])?,
                ordered(expected)?,
                "{request}: {body}"
            );
            assert_eq!(body["query_id"], raw);
            ids.extend([id, raw]);
        }
    }

    // 无权限的身份被拒。
    rejected(
        call(
            &server.1,
            PEER,
            &["query", "--request", "-"],
            &requests[1].0,
        )?,
        2,
        "NOT_FOUND",
    )?;
    rejected(
        call(
            &server.1,
            OTHER,
            &["query", "--request", "-"],
            &requests[0].0,
        )?,
        2,
        "NOT_FOUND",
    )?;

    // 每个查询编号都能在审计里找到完成事件。
    let report = success(audit(&server, TOKEN)?)?;
    let events = report["events"].as_array().ok_or("events")?;
    for id in &ids {
        assert!(
            events.iter().any(|event| event["query_id"] == *id
                && event["action"] == "complete"
                && event["outcome"] == "success"
                && event["publication"] == 1),
            "查询 {id} 没有完成事件：{report}"
        );
    }

    // 后端审计日志里的 SQL 与编译器给出的 SQL 一致。FE 的审计日志异步落盘，等两条语句都出现。
    let normalize = |sql: &str| sql.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut wanted = Vec::new();
    for (snapshot, query, physical) in [
        (&west["snapshot"], west_sql.as_str(), "stock_detail"),
        (&east["snapshot"], EAST_QUERY, "stock_detail_east"),
    ] {
        wanted.push((physical, normalize(&compiled(snapshot, query, physical)?)));
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let statements = doris_statements(port, &mut admin)?;
        let found = |physical: &str, wanted: &str| {
            statements
                .iter()
                .filter(|sql| sql.contains(physical))
                .any(|sql| normalize(sql).contains(wanted))
        };
        if wanted
            .iter()
            .all(|(physical, wanted)| found(physical, wanted))
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "后端审计日志里没有编译器给出的 SQL：{wanted:#?}\n后端实际执行：{:#?}",
            statements
                .iter()
                .filter(|sql| sql.contains("stock_detail"))
                .collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}
