use super::*;
use mysql::prelude::Queryable;
use registry::{upgrade, verify};

fn request(version: i64) -> Value {
    json!({"name":["local","default","sales"],"connection":"warehouse",
        "path":["internal","readonly_lab","sale_detail"],"expected_version":version})
}

fn register(address: &str, token: &str, key: &str, body: &Value) -> TestResult<Output> {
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

fn discovery(port: u16) -> TestResult<Fixture> {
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
