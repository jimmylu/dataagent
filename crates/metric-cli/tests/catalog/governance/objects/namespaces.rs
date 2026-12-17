use super::*;

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn pinned_registered_table() -> TestResult {
    let (mut fixture, model, _) = setup()?;
    fixture.run(&std::fs::read_to_string(
        "../metric-catalog/namespaces.sql",
    )?)?;
    fixture.run(r#"GRANT SELECT ON metric.named_objects TO catalog_test;
        INSERT INTO metric.source_versions VALUES
        ('shop','doris_fact',1,'{"name":"daily","path":["internal","secret","private_table"],"columns":[{"name":"qty","type":"int64","nullable":false,"native_type":"bigint"}]}'),
        ('shop','doris_fact',2,'{"name":"daily","columns":[{"name":"new_qty","type":"int64","nullable":false}]}'),
        ('shop','doris_fact',3,'{"name":"daily","columns":[{"name":"qty","type":"unsupported","nullable":false}]}');
        INSERT INTO metric.schemas(workspace,catalog_name,schema_name) VALUES('shop','local','east');
        INSERT INTO metric.object_aliases SELECT 'shop','local','east','fact',object_id
        FROM metric.objects WHERE workspace='shop' AND local_name='daily'"#)?;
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
            "SELECT object_id FROM metric.objects WHERE workspace='shop' AND local_name='daily'",
        ])
        .output()?;
    let id = String::from_utf8(output.stdout)?.trim().to_owned();
    fixture.config["identities"][0]["access"]["models"] = json!(["daily_metrics"]);
    let mut input = json!({"name":"daily_metrics","expected_head":0,
        "definition":"version: 0.1\nsource: WITH fact AS (SELECT d.qty FROM local.east.fact AS d) SELECT qty FROM fact\nmeasures: [{name: units, expr: SUM(qty)}]\n",
        "sources":[{"id":id,"version":1,"relation":"local.east.fact"}],
        "queries":[{"name":"total","sql":"SELECT MEASURE(units) AS amount FROM daily_metrics"}]});
    let create = ["create", "--request", "-", "--key", "daily"];
    let server = fixture.start()?;
    rejected(call(&server.1, TOKEN, &create, &input)?, 2, "FORBIDDEN")?;
    drop(server);
    fixture.config["identities"][0]["access"]["objects"] =
        json!([{"id":id,"reference":true},{"id":model,"reference":true}]);
    let server = fixture.start()?;
    for version in [2, 3] {
        input["sources"][0]["version"] = json!(version);
        rejected(call(&server.1, TOKEN, &create, &input)?, 2, "INVALID_MODEL")?;
    }
    input["sources"][0]["version"] = json!(4);
    rejected(call(&server.1, TOKEN, &create, &input)?, 2, "NOT_FOUND")?;
    input["sources"][0]["version"] = json!(1);
    input["sources"][0]["id"] = json!(model);
    rejected(call(&server.1, TOKEN, &create, &input)?, 2, "NOT_FOUND")?;
    input["sources"][0]["id"] = json!(id);
    input["sources"][0]["relation"] = json!("local.east.other");
    rejected(call(&server.1, TOKEN, &create, &input)?, 2, "NOT_FOUND")?;
    input["sources"][0]["relation"] = json!("local.east.fact");
    let mut linked = input.clone();
    linked["sources"][0]["upstream"] =
        json!({"model":"inventory_metrics","revision":1,"query":"regional"});
    rejected(
        call(&server.1, TOKEN, &create, &linked)?,
        2,
        "INVALID_REQUEST",
    )?;
    let saved = success(call(&server.1, TOKEN, &create, &input)?)?;
    let snapshot = &saved["snapshot"];
    assert_eq!(snapshot["sources"], input["sources"]);
    assert_eq!(snapshot["metric_view"]["definition"], input["definition"]);
    assert!(!snapshot.to_string().contains("private_table"));
    assert!(!snapshot.to_string().contains("native_type"));
    registry::verify(
        &fixture,
        &format!(
            "(SELECT count(*)=1 FROM metric.dependencies WHERE upstream_id='{id}' AND upstream_version=1)"
        ),
    )?;
    input["expected_head"] = json!(1);
    let report = success(call(
        &server.1,
        TOKEN,
        &["check", "daily_metrics", "--request", "-"],
        &input,
    )?)?;
    assert_eq!(report["baseline"], 1);
    input["sources"][0] = json!({"id":id,"version":1});
    input["definition"] =
        json!("version: 0.1\nsource: daily\nmeasures: [{name: units, expr: SUM(qty)}]\n");
    let next = success(call(
        &server.1,
        TOKEN,
        &["save", "daily_metrics", "--request", "-", "--key", "next"],
        &input,
    )?)?;
    assert_eq!(next["revision"], 2);
    assert_eq!(next["snapshot"]["catalog"]["tables"][0]["name"], "daily");
    fixture
        .run("DELETE FROM metric.object_aliases WHERE workspace='shop' AND local_name='fact'")?;
    let shown = success(call(
        &server.1,
        TOKEN,
        &["show", "daily_metrics", "1"],
        &Value::Null,
    )?)?;
    assert_eq!(shown["snapshot"], *snapshot);
    drop(server);
    fixture.config["identities"][0]["access"]["objects"] =
        json!([{"id":id,"discover":true,"describe":true}]);
    let server = fixture.start()?;
    rejected(
        call(
            &server.1,
            TOKEN,
            &["show", "daily_metrics", "1"],
            &Value::Null,
        )?,
        2,
        "FORBIDDEN",
    )?;
    drop(server);
    let request: metric_compiler::contract::CompileRequest = serde_json::from_value(json!({
        "input_dialect":snapshot["input_dialect"],"semantic_profile":snapshot["semantic_profile"],
        "metric_view":snapshot["metric_view"],"catalog":snapshot["catalog"],"query":snapshot["queries"][0]["sql"]
    }))?;
    assert_eq!(
        json!(metric_compiler::compile(&request)?.output_schema()),
        snapshot["queries"][0]["schema"]
    );
    Ok(())
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn namespace_admission() -> TestResult {
    let (mut fixture, model, table) = setup()?;
    fixture.config["identities"][0]["access"]["models"] =
        json!(["inventory_metrics", "other_metrics"]);
    fixture.config["identities"][0]["managed"]["sql"] = json!(true);
    fixture.config["identities"][2]["managed"]["sql"] = json!(true);
    let server = fixture.start()?;
    let mut second = fixture.draft.clone();
    second["name"] = json!("other_metrics");
    second["queries"][0]["sql"] = json!("SELECT region FROM other_metrics GROUP BY region");
    let saved = success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "other"],
        &second,
    )?)?;
    drop(server);
    let snapshot = &saved["snapshot"];
    let mut request: metric_compiler::contract::CompileRequest = serde_json::from_value(json!({
        "input_dialect":snapshot["input_dialect"],"semantic_profile":snapshot["semantic_profile"],
        "metric_view":snapshot["metric_view"],"catalog":snapshot["catalog"],"query":snapshot["queries"][0]["sql"]
    }))?;
    let original = metric_compiler::compile(&request)?;
    assert_eq!(
        json!(original.output_schema()),
        snapshot["queries"][0]["schema"]
    );
    let (_, query) =
        metric_compiler::catalog_query("SELECT region FROM prod.west.metrics GROUP BY region")?;
    request.metric_view.name = "metrics".into();
    request.query = query;
    let scoped = metric_compiler::compile(&request)?;
    assert_eq!(original.logical_plan(), scoped.logical_plan());
    assert_eq!(original.output_schema(), scoped.output_schema());
    let install = std::fs::read_to_string("../metric-catalog/namespaces.sql")?;
    fixture.run(&install)?;
    fixture.run(&install)?;
    fixture.run("GRANT SELECT ON metric.named_objects TO catalog_test;
        INSERT INTO metric.catalogs VALUES ('shop','prod');
        INSERT INTO metric.schemas(workspace,catalog_name,schema_name) VALUES ('shop','prod','east'),('shop','prod','west');
        INSERT INTO metric.object_aliases(workspace,catalog_name,schema_name,local_name,object_id)
        SELECT workspace,'prod',CASE WHEN local_name='inventory_metrics' THEN 'east' ELSE 'west' END,'metrics',object_id
        FROM metric.objects WHERE workspace='shop' AND kind='METRIC_VIEW';
        INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,actor,reviewed,removed_queries,request_key,request_hash)
        VALUES('shop','other_metrics',1,1,'stock',1,7,'owner',false,'{}','other',sha256('test'))")?;
    fixture.config["identities"][0]["access"]["objects"] = json!([
        {"id":model,"discover":true,"describe":true},{"id":table,"discover":true}
    ]);
    let server = fixture.start()?;
    assert_eq!(
        success(batch(&server, TOKEN, "SHOW SCHEMAS IN prod")?)?,
        json!({"schemas":["east"]})
    );
    assert_eq!(
        success(batch(&server, TOKEN, "DESCRIBE prod.east.metrics")?)?["object_id"],
        model
    );
    rejected(
        batch(&server, TOKEN, "DESCRIBE prod.west.metrics")?,
        2,
        "NOT_FOUND",
    )?;
    let page = success(batch(&server, TOKEN, "SHOW OBJECTS LIMIT 1")?)?;
    let cursor = page["next_cursor"].as_str().ok_or("cursor")?;
    rejected(
        batch(
            &server,
            TOKEN,
            &format!("SHOW OBJECTS IN prod.east LIMIT 1 AFTER {cursor}"),
        )?,
        2,
        "INVALID_REQUEST",
    )?;
    for path in [
        "prod.east.metrics",
        "prod.west.metrics",
        "default.inventory_metrics",
    ] {
        let output = batch(&server, TOKEN, &format!("SELECT missing FROM {path}"))?;
        let error: Value = serde_json::from_slice(&output.stderr)?;
        assert_eq!(error["error"]["code"], "INVALID_QUERY", "{output:?}");
    }
    for target in [
        "prod.west.metrics",
        "prod.missing.metrics",
        "local.default.inventory_snapshots",
    ] {
        let output = batch(&server, PEER, &format!("SELECT region FROM {target}"))?;
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stderr)?["error"]["code"],
            "NOT_FOUND"
        );
    }
    registry::verify(&fixture,"(SELECT count(*)=3 AND count(*) FILTER (WHERE name='other_metrics' AND publication=1)=1
        AND count(*) FILTER (WHERE name='inventory_metrics' AND publication=2)=2 FROM metric.admissions)")
}
