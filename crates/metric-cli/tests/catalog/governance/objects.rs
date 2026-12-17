use super::*;
#[path = "objects/namespaces.rs"]
mod namespaces;

pub(super) fn read(server: &Server, token: &str, path: &str, status: u16) -> TestResult<Value> {
    let mut stream = TcpStream::connect(&server.1)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    write!(
        stream,
        "GET /v1/{path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
    )?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    assert!(
        response.starts_with(&format!("HTTP/1.1 {status} ")),
        "{path}: {response}"
    );
    Ok(serde_json::from_str(
        response.split_once("\r\n\r\n").ok_or("body")?.1,
    )?)
}

fn batch(server: &Server, token: &str, statement: &str) -> TestResult<Output> {
    Ok(metric()
        .args(["-c", statement, "--format", "json"])
        .env("METRIC_CATALOG_ADDR", &server.1)
        .env("METRIC_CATALOG_TOKEN", token)
        .output()?)
}

fn setup() -> TestResult<(Fixture, String, String)> {
    let fixture = Fixture::new(9030)?;
    fixture.run("ALTER ROLE postgres PASSWORD 'temporary'")?;
    let server = fixture.start()?;
    read(&server, TOKEN, "catalog/objects", 404)?;
    success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "init"],
        &fixture.draft,
    )?)?;
    drop(server);
    fixture.run(&format!("INSERT INTO metric.bindings VALUES ('shop','stock',1,7,sha256(convert_to('metric-doris/040/{}','UTF8')))",fixture.reader))?;
    fixture.run("INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,actor,reviewed,removed_queries,request_key,request_hash)
        SELECT 'shop','inventory_metrics',number,1,'stock',1,7,'owner',false,'{}','release'||number,sha256('test') FROM generate_series(1,2) number")?;
    registry::upgrade(&fixture, "--apply", "upgraded")?;
    fixture.run("GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
    let output = Command::new("psql")
        .args([
            "-X",
            "-At",
            "-h",
            &fixture.cluster.0,
            "-p",
            &fixture.port.to_string(),
            "-U",
            "postgres",
            "-d",
            "postgres",
            "-c",
            "SELECT object_id FROM metric.objects WHERE workspace='shop' ORDER BY local_name",
        ])
        .output()?;
    let ids = String::from_utf8(output.stdout)?;
    let mut rows = ids.lines();
    let model = rows.next().ok_or("model")?.to_owned();
    let table = rows.next().ok_or("table")?.to_owned();
    Ok((fixture, model, table))
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn object_pages() -> TestResult {
    let (mut fixture, model, table) = setup()?;
    let grants = json!([{"id":model,"discover":true},{"id":table,"discover":true,"describe":true}]);
    for index in 0..3 {
        fixture.config["identities"][index]["access"]["objects"] = grants.clone();
    }
    fixture.config["identities"][2]["sources"] = json!([]);
    let server = fixture.start()?;
    assert_eq!(
        success(batch(&server, PEER, "SHOW CATALOGS")?)?,
        json!({"catalogs":["local"]})
    );
    assert_eq!(
        success(batch(&server, TOKEN, "SHOW SCHEMAS IN local")?)?,
        json!({"schemas":["default"]})
    );
    let first = success(batch(&server, TOKEN, "SHOW OBJECTS LIMIT 1")?)?;
    assert_eq!(
        first["objects"],
        json!([{"object_id":model,"kind":"METRIC_VIEW","name":"local.default.inventory_metrics","version":1,"status":"published"}])
    );
    let cursor = first["next_cursor"].as_str().ok_or("cursor")?;
    let next = format!("SHOW OBJECTS LIMIT 1 AFTER {cursor}");
    let page = success(batch(&server, TOKEN, &next)?)?;
    assert_eq!(page["objects"][0]["object_id"], table);
    assert_eq!(page["next_cursor"], Value::Null);
    rejected(batch(&server, PEER, &next)?, 2, "INVALID_REQUEST")?;
    rejected(
        batch(&server, TOKEN, &next.replace("OBJECTS", "TABLES"))?,
        2,
        "INVALID_REQUEST",
    )?;
    rejected(
        batch(&server, TOKEN, "DESCRIBE inventory_metrics")?,
        2,
        "NOT_FOUND",
    )?;
    rejected(batch(&server, OTHER, "SHOW TABLES")?, 2, "NOT_FOUND")?;
    let detail = success(batch(&server, PEER, &format!("DESCRIBE {table}"))?)?;
    assert_eq!(detail["fields"][5]["name"], "amount");
    assert!(!detail.to_string().contains("stock_detail"));
    assert_eq!(
        read(&server, PEER, "assets/session", 200)?["execute"],
        false
    );
    read(&server, PEER, "assets/published", 403)?;
    for query in [
        "limit=101",
        "name=a&name=b",
        "cursor=invalid",
        "extra=1",
        "kind=VIEW",
    ] {
        read(&server, TOKEN, &format!("catalog/objects?{query}"), 400)?;
    }
    read(
        &server,
        TOKEN,
        &format!("catalog/objects?cursor={}", Uuid::new_v4()),
        400,
    )?;
    assert_eq!(
        read(
            &server,
            TOKEN,
            "catalog/objects?name=inventory_metrics&kind=TABLE",
            200
        )?,
        json!({"objects":[],"next_cursor":null})
    );
    drop(server);
    fixture.config["identities"][0]["access"]["objects"] = json!([{"id":model,"discover":true}]);
    let server = fixture.start()?;
    rejected(batch(&server, TOKEN, &next)?, 2, "INVALID_REQUEST")?;
    rejected(
        batch(&server, TOKEN, &format!("DESCRIBE {table}"))?,
        2,
        "NOT_FOUND",
    )?;
    Ok(())
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn object_versions() -> TestResult {
    let (mut fixture, model, _) = setup()?;
    let server = fixture.start()?;
    read(&server, TOKEN, "catalog/objects", 403)?;
    drop(server);
    fixture.config["identities"][0]["access"]["objects"] =
        json!([{"id":model,"describe":true,"history":true}]);
    fixture.config["identities"][2]["access"]["objects"] =
        json!([{"id":model,"describe":true,"discover":true}]);
    fixture.managed["bindings"][0]["reader"]["max_rows"] = json!(19);
    let mismatched = fixture.start()?;
    assert_eq!(
        success(batch(&mismatched, PEER, "SHOW OBJECTS")?)?["objects"],
        json!([])
    );
    drop(mismatched);
    fixture.managed["bindings"][0]["reader"]["max_rows"] = json!(20);
    let server = fixture.start()?;
    fixture.draft["expected_head"] = json!(1);
    success(call(
        &server.1,
        TOKEN,
        &[
            "save",
            "inventory_metrics",
            "--request",
            "-",
            "--key",
            "second",
        ],
        &fixture.draft,
    )?)?;
    let describe = "DESCRIBE local.default.inventory_metrics";
    rejected(batch(&server, TOKEN, "SHOW OBJECTS")?, 2, "FORBIDDEN")?;
    let draft = success(batch(&server, TOKEN, describe)?)?;
    assert_eq!(draft["version"], 2);
    assert_eq!(draft["status"], "draft");
    for secret in [
        "definition",
        "SELECT",
        "queries",
        "stock_detail",
        "dependencies",
    ] {
        assert!(!draft.to_string().contains(secret));
    }
    assert_eq!(success(batch(&server, PEER, describe)?)?["version"], 1);
    rejected(
        batch(&server, PEER, &format!("{describe} VERSION 2"))?,
        2,
        "NOT_FOUND",
    )?;
    success(call(
        &server.1,
        TOKEN,
        &["revoke", "inventory_metrics", "--request", "-"],
        &json!({"publication":2,"reason":"incident"}),
    )?)?;
    rejected(batch(&server, PEER, describe)?, 2, "NOT_FOUND")?;
    assert_eq!(
        success(batch(&server, PEER, "SHOW METRIC VIEWS")?)?["objects"],
        json!([])
    );
    assert_eq!(
        success(batch(&server, PEER, "SHOW CATALOGS")?)?["catalogs"],
        json!([])
    );
    assert_eq!(
        success(batch(&server, TOKEN, &format!("{describe} VERSION 1"))?)?["status"],
        "historical"
    );
    success(lifecycle::ddl(
        &server,
        TOKEN,
        "retired",
        &json!({
            "statement":"DROP VIEW inventory_metrics","expected_head":2
        }),
    )?)?;
    rejected(batch(&server, TOKEN, describe)?, 2, "NOT_FOUND")?;
    Ok(())
}
