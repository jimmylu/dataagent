use super::*;
use mysql::prelude::Queryable;
use registry::{upgrade, verify};

fn request(version: i64) -> Value {
    json!({"name":["local","default","sales"],"connection":"warehouse",
        "path":["internal","readonly_lab","sale_detail"],"expected_version":version})
}

pub(super) fn registered_request(name: &str, table: &str, version: i64) -> Value {
    json!({"name":["local","default",name],"connection":"warehouse",
        "path":["internal","readonly_lab",table],"expected_version":version})
}

pub(super) fn entry(registration: &Value, version: i64, columns: &[&str]) -> TestResult<Value> {
    let mut declared = serde_json::Map::new();
    for column in columns {
        declared.insert((*column).to_owned(), json!(true));
    }
    Ok(json!({
        "object_id": registration["object_id"],
        "source_version": registration["version"],
        "version": version,
        "contract": registration["contract"],
        "policy": "bigint_v1",
        "evidence": "review-2026-12-17",
        "expires_at": 4102444800i64,
        "grain": true,
        "columns": Value::Object(declared),
        "max_rows": 100,
        "max_bytes": 65536,
        "timeout_secs": 15
    }))
}

pub(super) fn model(name: &str, source: &str, id: &Value, version: i64) -> Value {
    json!({
        "name": name,
        "expected_head": 0,
        "definition": format!(
            "version: 0.1\nsource: {source}\ndimensions: [{{name: bucket, expr: bucket}}]\nmeasures: [{{name: units, expr: SUM(qty)}}, {{name: entries, expr: COUNT(qty)}}]\n"
        ),
        "sources": [{"id": id, "version": version}],
        "queries": [{
            "name": "regional",
            "sql": format!("SELECT bucket, MEASURE(units) AS total, MEASURE(entries) AS n FROM {name} GROUP BY bucket")
        }]
    })
}

pub(super) fn register(address: &str, token: &str, key: &str, body: &Value) -> TestResult<Output> {
    invoke(
        address,
        token,
        "catalog",
        &["register", "--request", "-", "--key", key],
        body,
    )
}

#[test]
fn register_cli() -> TestResult {
    let help = metric().args(["catalog", "register", "--help"]).output()?;
    assert!(help.status.success(), "{help:?}");
    let text = String::from_utf8(help.stdout)?;
    assert!(text.contains("--request") && text.contains("--key"));
    rejected(
        metric()
            .args(["catalog", "register", "--request", "-"])
            .output()?,
        2,
        "INVALID_REQUEST",
    )
}

/// 建立只读实验库和受限读取账号，供需要真实 Doris 的验收复用。
pub(super) fn laboratory(admin: &mut mysql::Conn) -> TestResult {
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    admin.query_drop("CREATE USER 'metric_reader'@'%' IDENTIFIED BY 'temporary'")?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.* TO 'metric_reader'@'%'")?;
    Ok(())
}

pub(super) fn discovery(port: u16) -> TestResult<Fixture> {
    let mut fixture = Fixture::new(port)?;
    fixture.run("ALTER ROLE postgres PASSWORD 'temporary'")?;
    upgrade(&fixture, "--apply", "upgraded")?;
    fixture.run(include_str!("../../../../metric-catalog/discovery.sql"))?;
    fixture.run("GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
    fixture.config["identities"][0]["managed"]["register"] = json!(true);
    fixture.config["identities"][1]["managed"]["register"] = json!(true);
    fixture.managed["discovery"] = json!({"connection":"warehouse","port":port,
        "paths":[["internal","readonly_lab","sale_detail"]]});
    Ok(fixture)
}

#[test]
#[ignore = "requires temporary PostgreSQL and Docker with Doris 4.1.3"]
fn registered_permissions() -> TestResult {
    let (_container, options, mut admin) = cluster::start(oracle::BUILD)?;
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    admin.query_drop("CREATE USER 'metric_reader'@'%' IDENTIFIED BY 'temporary'")?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.* TO 'metric_reader'@'%'")?;
    for table in ["sale_detail", "goods_detail"] {
        admin.query_drop(format!(
            "CREATE TABLE {table} (bucket bigint NULL, qty bigint NULL, buyer bigint NULL)
             DUPLICATE KEY(bucket) DISTRIBUTED BY HASH(bucket) BUCKETS 1 PROPERTIES('replication_num'='1')"
        ))?;
    }
    let mut fixture = discovery(mysql::Opts::from(options).get_tcp_port())?;
    fixture.managed["discovery"]["paths"] = json!([
        ["internal", "readonly_lab", "sale_detail"],
        ["internal", "readonly_lab", "goods_detail"]
    ]);
    let server = fixture.start()?;
    let sales = success(register(
        &server.1,
        TOKEN,
        "sale",
        &registered_request("sales", "sale_detail", 0),
    )?)?;
    let goods = success(register(
        &server.1,
        TOKEN,
        "goods",
        &registered_request("goods", "goods_detail", 0),
    )?)?;
    drop(server);
    admin.query_drop("ALTER TABLE sale_detail ADD COLUMN units bigint NULL")?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while admin.query::<mysql::Row, _>("DESC sale_detail")?.len() != 4 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(250));
    }
    let server = fixture.start()?;
    let next = success(register(
        &server.1,
        TOKEN,
        "sale-next",
        &registered_request("sales", "sale_detail", 1),
    )?)?;
    assert_eq!(next["version"], 2);
    drop(server);

    fixture.config["identities"][0]["managed"]["publish"] = json!(true);
    fixture.config["identities"][0]["access"]["models"] = json!([
        "sales_metrics",
        "goods_metrics",
        "stale_metrics",
        "goods_late"
    ]);
    fixture.config["identities"][0]["access"]["objects"] = json!([
        {"id": sales["object_id"], "reference": true},
        {"id": goods["object_id"], "reference": true}
    ]);
    fixture.config["identities"][0]["sources"] =
        json!(["stock", sales["object_id"], goods["object_id"]]);
    fixture.config["identities"][2]["access"]["models"] = json!(["sales_metrics"]);

    let valid = json!([
        entry(&next, 7, &["bucket", "qty", "buyer", "units"])?,
        entry(&goods, 7, &["bucket", "qty", "buyer"])?
    ]);

    // 配置错误一律拒绝启动：策略、复核记录、有效期、合同漂移、越界路径、重复键与数量上限。
    for mutate in [
        |entries: &mut Value| entries[0]["policy"] = json!("bigint_v2"),
        |entries: &mut Value| entries[0]["evidence"] = json!(""),
        |entries: &mut Value| entries[0]["expires_at"] = json!(0),
        |entries: &mut Value| entries[0]["contract"]["table_id"] = json!(999999),
        |entries: &mut Value| entries[1]["contract"]["path"][1] = json!("private"),
        |entries: &mut Value| {
            let copy = entries[0].clone();
            if let Some(items) = entries.as_array_mut() {
                items.push(copy);
            }
        },
    ] {
        let mut broken = fixture.managed.clone();
        broken["registered"] = valid.clone();
        mutate(&mut broken["registered"]);
        assert!(
            start(Some(&fixture.config), Some((&broken, "temporary"))).is_err(),
            "{broken}"
        );
    }
    let mut many = fixture.managed.clone();
    many["registered"] = valid.clone();
    while many["registered"].as_array().map_or(0, Vec::len) < 33 {
        let copy = many["registered"][0].clone();
        if let Some(items) = many["registered"].as_array_mut() {
            items.push(copy);
        }
    }
    assert!(start(Some(&fixture.config), Some((&many, "temporary"))).is_err());

    fixture.managed["registered"] = valid;
    let server = fixture.start()?;
    for (key, draft) in [
        (
            "sales",
            model("sales_metrics", "sales", &sales["object_id"], 2),
        ),
        (
            "goods",
            model("goods_metrics", "goods", &goods["object_id"], 1),
        ),
        (
            "stale",
            model("stale_metrics", "sales", &sales["object_id"], 1),
        ),
        ("late", model("goods_late", "goods", &goods["object_id"], 1)),
    ] {
        success(call(
            &server.1,
            TOKEN,
            &["create", "--request", "-", "--key", key],
            &draft,
        )?)?;
    }
    let publish = |address: &str, name: &str, key: &str, binding: i64| {
        call(
            address,
            TOKEN,
            &["publish", name, "--request", "-", "--key", key],
            &json!({"revision":1,"expected_publication":0,"expected_binding_version":binding,"reviewed":false}),
        )
    };

    // 来源版本隔离：部署只声明版本 2，版本 1 的模型不能绑定。
    rejected(
        publish(&server.1, "stale_metrics", "stale", 7)?,
        2,
        "BINDING_MISMATCH",
    )?;

    // 两个来源使用同一个绑定号发布。
    let first = success(publish(&server.1, "sales_metrics", "sales", 7)?)?;
    let second = success(publish(&server.1, "goods_metrics", "goods", 7)?)?;
    assert_eq!(first["binding_version"], 7);
    assert_eq!(second["binding_version"], 7);
    verify(
        &fixture,
        "(SELECT count(*)=2 FROM metric.bindings WHERE version=7)
        AND (SELECT count(*)=2 FROM metric.publications WHERE binding_version=7)
        AND (SELECT count(DISTINCT source_object_id)=2 FROM metric.publications)",
    )?;

    // 身份 sources 中没有表 UUID 时，使用该来源的受管权限被拒绝。
    rejected(
        call(
            &server.1,
            PEER,
            &["query", "--request", "-"],
            &json!({"model":"sales_metrics","query_name":"regional"}),
        )?,
        2,
        "FORBIDDEN",
    )?;
    drop(server);

    // 变更追加绑定版本；过期的新绑定阻止发布，既有发布仍按原绑定执行。
    let mut expired = entry(&goods, 8, &["bucket", "qty", "buyer"])?;
    expired["expires_at"] = json!(1);
    if let Some(items) = fixture.managed["registered"].as_array_mut() {
        items.push(expired);
    }
    let expired = fixture.start()?;
    rejected(
        publish(&expired.1, "goods_late", "late", 8)?,
        2,
        "POLICY_BLOCKED",
    )?;
    Ok(())
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn register_permissions() -> TestResult {
    let fixture = discovery(1)?;
    let server = fixture.start()?;
    rejected(
        register(&server.1, PEER, "one", &request(0))?,
        2,
        "FORBIDDEN",
    )?;
    rejected(
        register(&server.1, OTHER, "one", &request(0))?,
        2,
        "NOT_FOUND",
    )?;
    let mut body = request(0);
    body["path"][2] = json!("private");
    rejected(register(&server.1, TOKEN, "one", &body)?, 2, "FORBIDDEN")?;
    body["sql"] = json!("select 1");
    rejected(
        register(&server.1, TOKEN, "one", &body)?,
        2,
        "INVALID_REQUEST",
    )?;
    verify(
        &fixture,
        "(SELECT count(*)=0 FROM metric.table_observations)",
    )
}

#[test]
#[ignore = "requires temporary PostgreSQL and Docker with Doris 4.1.3"]
fn register_table() -> TestResult {
    let (_container, options, mut admin) = cluster::start(oracle::BUILD)?;
    let fixture = discovery(mysql::Opts::from(options).get_tcp_port())?;
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    admin.query_drop("CREATE USER 'metric_reader'@'%' IDENTIFIED BY 'temporary'")?;
    let create = "CREATE TABLE sale_detail (id bigint NOT NULL, Cost decimal(10,2), score float)
        DUPLICATE KEY(id) DISTRIBUTED BY HASH(id) BUCKETS 1 PROPERTIES('replication_num'='1')";
    admin.query_drop(create)?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.sale_detail TO 'metric_reader'@'%'")?;
    let server = fixture.start()?;
    let send = |key: &str, version| register(&server.1, TOKEN, key, &request(version));
    fixture.run("REVOKE INSERT ON metric.events FROM catalog_test")?;
    rejected(send("one", 0)?, 1, "CATALOG_UNAVAILABLE")?;
    verify(
        &fixture,
        "NOT EXISTS(SELECT FROM metric.objects WHERE local_name='sales')",
    )?;
    fixture.run("GRANT INSERT ON metric.events TO catalog_test")?;
    let first = success(send("one", 0)?)?;
    assert_eq!(first["version"], 1);
    assert_eq!(first["status"], "unbound");
    assert!(Uuid::parse_str(first["object_id"].as_str().ok_or("id")?).is_ok());
    let columns = &first["contract"]["columns"];
    assert_eq!(columns[0]["key"], true);
    assert_eq!(columns[0]["nullable"], false);
    assert_eq!(columns[1]["name"], "Cost");
    assert_eq!(columns[1]["precision"], 10);
    assert_eq!(columns[1]["scale"], 2);
    assert_eq!(columns[2]["native_type"], "float");
    assert_eq!(columns[2]["type"], "unsupported");
    rejected(send("one", 1)?, 2, "CONFLICT")?;
    assert_eq!(success(send("refresh", 1)?)?["version"], 1);
    admin.query_drop("ALTER TABLE sale_detail ADD COLUMN units bigint NULL")?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while admin.query::<mysql::Row, _>("DESC sale_detail")?.len() != 4 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(250));
    }
    let results = std::thread::scope(|scope| {
        ["two", "three"]
            .map(|key| scope.spawn(move || send(key, 1).map_err(|err| err.to_string())))
            .map(|job| job.join().map_err(|_| "thread")?)
    });
    let [left, right] = results;
    let (left, right) = (left?, right?);
    let (winner, loser) = if left.status.success() {
        (left, right)
    } else {
        (right, left)
    };
    let next = success(winner)?;
    assert_eq!(next["version"], 2);
    assert_eq!(next["object_id"], first["object_id"]);
    rejected(loser, 2, "CONFLICT")?;
    admin.query_drop("DROP TABLE sale_detail FORCE")?;
    assert_eq!(first, success(send("one", 0)?)?);
    admin.query_drop(create)?;
    rejected(send("rebuild", 2)?, 2, "CONFLICT")?;
    verify(&fixture, "(SELECT count(*)=3 FROM metric.table_observations)
        AND (SELECT count(*)=3 FROM metric.events WHERE action='register' AND outcome='accepted')
        AND (SELECT count(*)=7 FROM metric.object_fields JOIN metric.objects USING(workspace,object_id) WHERE local_name='sales')
        AND NOT EXISTS(SELECT FROM metric.bindings)")
}

fn execution_model(name: &str, source: &str, id: &Value, version: i64) -> Value {
    json!({
        "name": name,
        "expected_head": 0,
        "definition": format!(
            "version: 0.1\nsource: {source}\ndimensions: [{{name: bucket, expr: bucket}}]\nmeasures: [{{name: units, expr: SUM(qty)}}, {{name: entries, expr: COUNT(qty)}}, {{name: rows, expr: COUNT(*)}}, {{name: buyers, expr: COUNT(DISTINCT buyer)}}]\n"
        ),
        "sources": [{"id": id, "version": version}],
        "queries": [
            {"name": "regional", "sql": format!("SELECT bucket, MEASURE(units) AS total, MEASURE(entries) AS n, MEASURE(rows) AS r, MEASURE(buyers) AS b FROM {name} GROUP BY bucket")},
            {"name": "overall", "sql": format!("SELECT MEASURE(units) AS total, MEASURE(entries) AS n, MEASURE(rows) AS r, MEASURE(buyers) AS b FROM {name}")},
            {"name": "buckets", "sql": format!("SELECT bucket FROM {name} GROUP BY bucket")},
            {"name": "sample", "sql": format!("SELECT bucket, MEASURE(units) AS total FROM {name} GROUP BY bucket LIMIT 5")}
        ]
    })
}

pub(super) fn result_rows(result: &Value) -> TestResult<Vec<Value>> {
    let mut rows = result["rows"].as_array().cloned().ok_or("rows")?;
    rows.sort_by_key(|row| row.to_string());
    Ok(rows)
}

fn expected_sale_groups() -> Vec<Value> {
    vec![
        json!(["1", "30", "2", "2", "2"]),
        json!(["2", "105", "2", "3", "2"]),
        json!([null, "-5", "1", "1", "1"]),
        json!(["3", "7", "1", "1", "1"]),
        json!(["4", "8", "1", "1", "1"]),
        json!(["5", "9", "1", "1", "1"]),
        json!(["6", "11", "1", "1", "1"]),
        json!(["7", "13", "1", "1", "1"]),
        json!(["8", "17", "1", "1", "1"]),
        json!(["9", "19", "1", "1", "1"]),
        json!(["10", "23", "1", "1", "1"]),
        json!(["11", "29", "1", "1", "1"]),
        json!(["12", "31", "1", "1", "1"]),
    ]
}

pub(super) fn run_query(address: &str, model: &str, name: &str, id: &str) -> TestResult<Output> {
    call(
        address,
        TOKEN,
        &["query", "--id", id, "--request", "-"],
        &json!({"model": model, "query_name": name}),
    )
}

#[test]
#[ignore = "requires temporary PostgreSQL and Docker with Doris 4.1.3"]
fn registered_execution() -> TestResult {
    // 手算样例：16 行明细，含 NULL 分组键、NULL 度量输入和重复买家。
    const SALE_ROWS: &str = "(1,10,100),(1,20,200),(2,5,100),(NULL,-5,300),(2,100,400),(2,NULL,400),\
        (3,7,500),(4,8,600),(5,9,700),(6,11,800),(7,13,900),(8,17,1000),(9,19,1100),\
        (10,23,1200),(11,29,1300),(12,31,1400)";
    const COLUMNS: &str = "bucket bigint NULL, qty bigint NULL, buyer bigint NULL";
    let (_container, options, mut admin) = cluster::start(oracle::BUILD)?;
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    admin.query_drop("CREATE USER 'metric_reader'@'%' IDENTIFIED BY 'temporary'")?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.* TO 'metric_reader'@'%'")?;
    for table in ["sale_detail", "goods_detail"] {
        admin.query_drop(format!(
            "CREATE TABLE {table} ({COLUMNS})
             DUPLICATE KEY(bucket) DISTRIBUTED BY HASH(bucket) BUCKETS 1 PROPERTIES('replication_num'='1')"
        ))?;
    }
    admin.query_drop(format!("INSERT INTO sale_detail VALUES {SALE_ROWS}"))?;
    let mut fixture = discovery(mysql::Opts::from(options).get_tcp_port())?;
    fixture.managed["discovery"]["paths"] = json!([
        ["internal", "readonly_lab", "sale_detail"],
        ["internal", "readonly_lab", "goods_detail"]
    ]);
    let server = fixture.start()?;
    let sales = success(register(
        &server.1,
        TOKEN,
        "sale",
        &registered_request("sales", "sale_detail", 0),
    )?)?;
    let goods = success(register(
        &server.1,
        TOKEN,
        "goods",
        &registered_request("goods", "goods_detail", 0),
    )?)?;
    assert_eq!(sales["version"], 1);
    assert_eq!(goods["version"], 1);
    drop(server);

    fixture.managed["quota"] = json!(2);
    fixture.config["identities"][0]["managed"]["publish"] = json!(true);
    fixture.config["identities"][0]["access"]["models"] = json!(["sales_metrics", "goods_metrics"]);
    fixture.config["identities"][0]["access"]["objects"] = json!([
        {"id": sales["object_id"], "reference": true},
        {"id": goods["object_id"], "reference": true}
    ]);
    fixture.config["identities"][0]["sources"] =
        json!(["stock", sales["object_id"], goods["object_id"]]);
    fixture.managed["registered"] = json!([
        entry(&sales, 7, &["bucket", "qty", "buyer"])?,
        entry(&goods, 7, &["bucket", "qty", "buyer"])?
    ]);
    let server = fixture.start()?;
    for (key, draft) in [
        (
            "sales",
            execution_model("sales_metrics", "sales", &sales["object_id"], 1),
        ),
        (
            "goods",
            execution_model("goods_metrics", "goods", &goods["object_id"], 1),
        ),
    ] {
        success(call(
            &server.1,
            TOKEN,
            &["create", "--request", "-", "--key", key],
            &draft,
        )?)?;
    }
    let publish = |name: &str, key: &str| {
        call(
            &server.1,
            TOKEN,
            &["publish", name, "--request", "-", "--key", key],
            &json!({"revision":1,"expected_publication":0,"expected_binding_version":7,"reviewed":false}),
        )
    };
    assert_eq!(
        success(publish("sales_metrics", "sales")?)?["binding_version"],
        7
    );
    assert_eq!(
        success(publish("goods_metrics", "goods")?)?["binding_version"],
        7
    );

    let check = |model: &str, name: &str, result: &Value| -> TestResult {
        match (model, name) {
            ("sales_metrics", "regional") => {
                assert_eq!(
                    result["schema"],
                    json!([
                        {"name":"bucket","type":"int64","nullable":true},
                        {"name":"total","type":"int64","nullable":true},
                        {"name":"n","type":"int64","nullable":false},
                        {"name":"r","type":"int64","nullable":false},
                        {"name":"b","type":"int64","nullable":false}
                    ])
                );
                assert_eq!(
                    result_rows(result)?,
                    result_rows(&json!({"rows": expected_sale_groups()}))?
                );
            }
            ("sales_metrics", "overall") => assert_eq!(
                result_rows(result)?,
                result_rows(&json!({"rows": [["297", "15", "16", "14"]]}))?
            ),
            ("sales_metrics", "buckets") => assert_eq!(
                result_rows(result)?,
                result_rows(&json!({"rows": [
                    ["1"],["2"],["3"],["4"],["5"],["6"],["7"],["8"],["9"],["10"],["11"],["12"],[null]
                ]}))?
            ),
            // LIMIT 无序：只要求返回 5 个属于完整分组结果的行，不假定固定子集。
            ("sales_metrics", "sample") => {
                let rows = result["rows"].as_array().ok_or("rows")?;
                assert_eq!(rows.len(), 5, "{result}");
                let pairs = expected_sale_groups()
                    .into_iter()
                    .map(|row| json!([row[0].clone(), row[1].clone()]))
                    .collect::<Vec<_>>();
                for row in rows {
                    assert!(pairs.contains(row), "{row} 不属于完整分组结果");
                }
                let mut buckets = rows.iter().map(|row| row[0].clone()).collect::<Vec<_>>();
                buckets.sort_by_key(|bucket| bucket.to_string());
                buckets.dedup();
                assert_eq!(buckets.len(), 5, "{result}");
            }
            // 空集：SUM 为 NULL，COUNT 与精确去重为 0；分组查询没有行。
            ("goods_metrics", "overall") => {
                assert_eq!(result["rows"], json!([[null, "0", "0", "0"]]));
            }
            ("goods_metrics", "regional" | "buckets" | "sample") => {
                assert_eq!(result["rows"], json!([]));
            }
            other => return Err(format!("未覆盖的查询 {other:?}").into()),
        }
        Ok(())
    };

    // 两个来源使用同一绑定号并发执行。
    let ids: Vec<String> = (0..4).map(|_| Uuid::new_v4().to_string()).collect();
    let jobs = [("sales_metrics", "regional"), ("goods_metrics", "overall")];
    let outputs = std::thread::scope(|scope| {
        jobs.iter()
            .enumerate()
            .map(|(index, (model, name))| {
                let address = &server.1;
                let mine = &ids[index * 2..index * 2 + 2];
                scope.spawn(move || {
                    mine.iter()
                        .map(|id| {
                            run_query(address, model, name, id).map_err(|error| error.to_string())
                        })
                        .collect::<Vec<_>>()
                })
            })
            .map(|job| job.join().map_err(|_| "thread"))
            .collect::<Result<Vec<_>, _>>()
    })?;
    for (index, group) in outputs.into_iter().enumerate() {
        for (offset, result) in group.into_iter().enumerate() {
            let output = result.map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
            let value = success(output)?;
            assert_eq!(value["query_id"], ids[index * 2 + offset]);
            assert_eq!(value["model"], jobs[index].0);
            assert_eq!(value["query_name"], jobs[index].1);
            assert_eq!(value["binding_version"], 7);
            check(jobs[index].0, jobs[index].1, &value)?;
        }
    }

    // 其余登记查询与重启后的重复执行。
    let mut all = Vec::new();
    for (model, name) in [
        ("sales_metrics", "overall"),
        ("sales_metrics", "buckets"),
        ("sales_metrics", "sample"),
        ("goods_metrics", "regional"),
        ("goods_metrics", "buckets"),
        ("goods_metrics", "sample"),
    ] {
        all.push((model, name, Uuid::new_v4().to_string()));
    }
    for (model, name, id) in &all {
        let value = success(run_query(&server.1, model, name, id)?)?;
        check(model, name, &value)?;
    }
    drop(server);
    let server = fixture.start()?;
    for (model, name, _) in &all {
        let id = Uuid::new_v4().to_string();
        let value = success(run_query(&server.1, model, name, &id)?)?;
        assert_eq!(value["query_id"], id);
        check(model, name, &value)?;
    }

    // 同名重建后旧发布不可执行：物理表身份漂移在读取业务数据之前被拒绝。
    let stale = goods["contract"]["table_id"].as_i64().ok_or("table_id")?;
    admin.query_drop("DROP TABLE goods_detail FORCE")?;
    admin.query_drop(format!(
        "CREATE TABLE goods_detail ({COLUMNS})
         DUPLICATE KEY(bucket) DISTRIBUTED BY HASH(bucket) BUCKETS 1 PROPERTIES('replication_num'='1')"
    ))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let current = admin.query_first::<i64, _>(
            "SELECT TABLE_ID FROM information_schema.metadata_name_ids
             WHERE CATALOG_NAME='internal' AND DATABASE_NAME='readonly_lab' AND TABLE_NAME='goods_detail'",
        )?;
        if current.is_some_and(|id| id != stale) {
            break;
        }
        assert!(Instant::now() < deadline, "重建后的表身份尚未生效");
        std::thread::sleep(Duration::from_millis(250));
    }
    let drifted = Uuid::new_v4().to_string();
    rejected(
        run_query(&server.1, "goods_metrics", "overall", &drifted)?,
        2,
        "POLICY_BLOCKED",
    )?;
    assert_eq!(
        success(call(&server.1, TOKEN, &["status", &drifted], &Value::Null)?)?["state"],
        "failed"
    );
    let survivor = Uuid::new_v4().to_string();
    let value = success(run_query(
        &server.1,
        "sales_metrics",
        "regional",
        &survivor,
    )?)?;
    check("sales_metrics", "regional", &value)?;

    // 撤销后该发布不再可执行，另一来源不受影响。
    let revoked = call(
        &server.1,
        TOKEN,
        &["revoke", "sales_metrics", "--request", "-"],
        &json!({"publication": 1, "reason": "incident"}),
    )?;
    assert!(revoked.status.success(), "{revoked:?}");
    let after = Uuid::new_v4().to_string();
    rejected(
        run_query(&server.1, "sales_metrics", "regional", &after)?,
        2,
        "FORBIDDEN",
    )?;

    // 审计：并发查询成功、身份漂移失败与撤销事件都在册。
    let audit = success(governance::audit(&server, TOKEN)?)?;
    let events = audit["events"].as_array().ok_or("events")?;
    for id in &ids {
        assert!(
            events.iter().any(|event| event["query_id"] == *id
                && event["action"] == "complete"
                && event["outcome"] == "success"
                && event["publication"] == 1),
            "缺少成功完成事件 {id}"
        );
    }
    assert!(
        events.iter().any(|event| event["query_id"] == drifted
            && event["action"] == "complete"
            && event["outcome"] == "failed"),
        "缺少身份漂移失败事件"
    );
    assert!(
        events.iter().any(|event| event["action"] == "revoke"
            && event["outcome"] == "accepted"
            && event["name"] == "sales_metrics"
            && event["publication"] == 1),
        "缺少撤销事件"
    );
    Ok(())
}
