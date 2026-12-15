use super::*;

pub(super) fn ddl(server: &Server, token: &str, key: &str, body: &Value) -> TestResult<Output> {
    let mut args = vec!["--request", "-"];
    if !key.is_empty() {
        args.extend(["--key", key]);
    }
    invoke(&server.1, token, "ddl", &args, body)
}

pub(super) fn blocked(server: &Server, body: &Value, expected: &[&str]) -> TestResult {
    let output = ddl(server, TOKEN, "retire", body)?;
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stderr)?,
        json!({"error":{"code":"RETIREMENT_BLOCKED","blockers":expected}})
    );
    Ok(())
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn ddl_lifecycle() -> TestResult {
    let mut fixture = Fixture::new(9030)?;
    fixture.config["sources"]
        .as_array_mut()
        .ok_or("sources")?
        .push(json!({
            "workspace":"shop","id":"raw","version":1,
            "table":{"name":"sales","columns":[{"name":"amount","type":"int64","nullable":true}]}
        }));
    fixture.config["identities"][0]["sources"] = json!(["stock", "raw"]);
    fixture.config["identities"][0]["access"]["models"] = json!(["orders", "totals", "fresh"]);
    fixture.config["identities"][0]["managed"]["publish"] = json!(true);
    fixture.config["identities"][1]["access"]["models"] = json!(["orders"]);
    fixture.config["identities"][1]["sources"] = json!(["raw"]);
    let mut other_source = fixture.config["sources"][2].clone();
    other_source["workspace"] = json!("other");
    fixture.config["sources"]
        .as_array_mut()
        .ok_or("sources")?
        .push(other_source);
    let server = fixture.start()?;
    let definition =
        "version: 0.1\nsource: sales\n# 金额; $$\nmeasures: [{name: revenue, expr: SUM(amount)}]\n";
    let create = json!({"statement":format!("CREATE VIEW orders WITH METRICS LANGUAGE YAML AS $body${definition}$body$;"),
        "expected_head":0,"sources":[{"id":"raw","version":1}],
        "queries":[{"name":"report","sql":"SELECT MEASURE(revenue) AS amount FROM orders"}]});
    let first = success(ddl(&server, TOKEN, "first", &create)?)?;
    assert_eq!(first["snapshot"]["metric_view"]["definition"], definition);
    rejected(ddl(&server, TOKEN, "", &create)?, 2, "INVALID_REQUEST")?;
    let mut injected = create.clone();
    injected["workspace"] = json!("other");
    rejected(
        ddl(&server, TOKEN, "spoof", &injected)?,
        2,
        "INVALID_REQUEST",
    )?;
    let draft = json!({"name":"orders","definition":definition,"expected_head":0,
        "sources":create["sources"],"queries":create["queries"]});
    assert_eq!(
        success(call(
            &server.1,
            TOKEN,
            &["create", "--request", "-", "--key", "first"],
            &draft
        )?)?,
        first
    );
    rejected(ddl(&server, TOKEN, "duplicate", &create)?, 2, "CONFLICT")?;
    let show = json!({"statement":"show create view orders","revision":1});
    let shown = success(ddl(&server, TOKEN, "", &show)?)?;
    assert_eq!(shown["retired"], false);
    let replay = json!({"statement":shown["statement"],"expected_head":0,
        "sources":shown["sources"],"queries":shown["queries"]});
    assert_eq!(success(ddl(&server, TOKEN, "first", &replay)?)?, first);
    let recreated = success(ddl(&server, OTHER, "first", &replay)?)?;
    for field in ["queries", "metric_view", "catalog", "sources"] {
        assert_eq!(first["snapshot"][field], recreated["snapshot"][field]);
    }
    let drop_other = json!({"statement":"DROP VIEW orders","expected_head":1});
    rejected(
        ddl(&server, OTHER, "forbidden", &drop_other)?,
        2,
        "FORBIDDEN",
    )?;
    let mut replace = create.clone();
    replace["expected_head"] = json!(1);
    replace["statement"] = json!(format!(
        "CREATE OR REPLACE VIEW orders WITH METRICS LANGUAGE YAML AS $y${definition}# v2\n$y$"
    ));
    rejected(ddl(&server, PEER, "denied", &replace)?, 2, "FORBIDDEN")?;
    let second = success(ddl(&server, TOKEN, "second", &replace)?)?;
    assert_eq!(second["revision"], 2);
    assert_eq!(
        second,
        success(call(
            &server.1,
            TOKEN,
            &["show", "orders", "2"],
            &Value::Null
        )?)?
    );
    rejected(ddl(&server, TOKEN, "stale", &replace)?, 2, "CONFLICT")?;
    let mut child = draft.clone();
    child["name"] = json!("totals");
    child["queries"] = json!([]);
    child["sources"][0]["upstream"] = json!({"model":"orders","revision":1,"query":"report"});
    success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "child"],
        &child,
    )?)?;
    let retire = json!({"statement":"DROP VIEW orders","expected_head":2});
    blocked(&server, &retire, &["dependency"])?;
    let drop_child = json!({"statement":"DROP VIEW totals","expected_head":1});
    success(ddl(&server, TOKEN, "drop_child", &drop_child)?)?;
    let mut next = draft;
    next["expected_head"] = json!(2);
    let report = success(call(
        &server.1,
        TOKEN,
        &["check", "orders", "--request", "-"],
        &next,
    )?)?;
    assert_eq!(report["downstream"], json!([]));
    fixture.run("REVOKE INSERT ON metric.events FROM catalog_test")?;
    rejected(
        ddl(&server, TOKEN, "retire", &retire)?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    fixture.run("GRANT INSERT ON metric.events TO catalog_test")?;
    assert_eq!(success(ddl(&server, TOKEN, "", &show)?)?["retired"], false);
    let (one, two) = std::thread::scope(|scope| {
        let flight =
            scope.spawn(|| ddl(&server, TOKEN, "one", &retire).map_err(|error| error.to_string()));
        let two = ddl(&server, TOKEN, "two", &retire);
        (flight.join(), two)
    });
    let one = one.map_err(|_| "thread")??;
    let two = two?;
    let (key, winner, loser) = if one.status.success() {
        ("one", one, two)
    } else {
        ("two", two, one)
    };
    assert_eq!(
        success(winner)?,
        success(ddl(&server, TOKEN, key, &retire)?)?
    );
    rejected(loser, 2, "CONFLICT")?;
    drop(server);
    let server = fixture.start()?;
    assert_eq!(success(ddl(&server, TOKEN, "", &show)?)?["retired"], true);
    assert_eq!(success(ddl(&server, OTHER, "", &show)?)?["retired"], false);
    assert_eq!(
        success(call(
            &server.1,
            TOKEN,
            &["lineage", "totals", "1"],
            &Value::Null
        )?)?["upstream"][0]["upstream"]["model"],
        "orders"
    );
    assert_eq!(
        success(call(&server.1, TOKEN, &["list"], &Value::Null)?)?["models"],
        json!([])
    );
    rejected(ddl(&server, TOKEN, "again", &create)?, 2, "CONFLICT")?;
    child["name"] = json!("fresh");
    rejected(
        call(
            &server.1,
            TOKEN,
            &["create", "--request", "-", "--key", "fresh"],
            &child,
        )?,
        2,
        "CONFLICT",
    )?;
    rejected(
        call(
            &server.1,
            TOKEN,
            &["check", "orders", "--request", "-"],
            &next,
        )?,
        2,
        "CONFLICT",
    )?;
    rejected(
        call(
            &server.1,
            TOKEN,
            &["publish", "orders", "--request", "-", "--key", "retired"],
            &json!({"revision":2,"expected_publication":0,"expected_binding_version":7}),
        )?,
        2,
        "CONFLICT",
    )?;
    rejected(
        call(
            &server.1,
            TOKEN,
            &["save", "orders", "--request", "-", "--key", "after"],
            &next,
        )?,
        2,
        "CONFLICT",
    )?;
    let events = success(audit(&server, TOKEN)?)?;
    assert_eq!(
        events["events"]
            .as_array()
            .ok_or("events")?
            .iter()
            .filter(|event| event["action"] == "retire")
            .count(),
        2
    );
    assert!(!events.to_string().contains("金额"));
    let bad = ddl(
        &server,
        TOKEN,
        "bad",
        &json!({"statement":"DROP TABLE secret"}),
    )?;
    assert_eq!(bad.status.code(), Some(2));
    assert_eq!(
        serde_json::from_slice::<Value>(&bad.stderr)?,
        json!({"error":{"code":"INVALID_DDL","offset":5}})
    );
    Ok(())
}

#[test]
#[ignore = "requires temporary PostgreSQL with pg_dump and pg_restore"]
fn upgrade_backup() -> TestResult {
    let mut fixture = Fixture::base(9030)?;
    let server = serve(Some(&fixture.config))?;
    let original = success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "before"],
        &fixture.draft,
    )?)?;
    drop(server);
    for file in ["managed", "governance"] {
        fixture.run(&std::fs::read_to_string(format!(
            "../metric-catalog/{file}.sql"
        ))?)?;
    }
    fixture.run("INSERT INTO metric.events(workspace,actor,action,outcome) VALUES('shop','owner','prior','success');
        GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
    fixture.run("CREATE DATABASE restored")?;
    let port = fixture.port.to_string();
    let connection = ["-h", &fixture.cluster.0, "-p", &port, "-U", "postgres"];
    let backup = format!("{}/before.dump", fixture.cluster.0);
    for (program, args) in [
        (
            "pg_dump",
            vec!["-Fc", "-n", "metric", "-f", &backup, "postgres"],
        ),
        (
            "pg_restore",
            vec!["--exit-on-error", "-d", "restored", &backup],
        ),
    ] {
        let output = Command::new(program).args(connection).args(args).output()?;
        assert!(output.status.success(), "{output:?}");
    }
    fixture.config["database"]["dbname"] = json!("restored");
    fixture.config["identities"][0]["managed"]
        .as_object_mut()
        .ok_or("grants")?
        .remove("retire");
    let legacy = std::env::var_os("METRIC_TEST_041_BIN");
    let start_legacy = |binary: &std::ffi::OsStr| {
        let mut command = Command::new(binary);
        command.arg("serve");
        start_with(
            command,
            Some(&fixture.config),
            Some((&fixture.managed, "temporary")),
        )
    };
    if let Some(binary) = legacy.as_deref() {
        let server = start_legacy(binary)?;
        assert_eq!(
            success(audit(&server, TOKEN)?)?["events"][0]["action"],
            "prior"
        );
    }
    assert!(fixture.start().is_err());
    let upgrade = std::fs::read_to_string("../metric-catalog/upgrade-042.sql")?;
    let run = |script: &str| sql_in(&fixture.cluster, &port, "restored", script);
    run(upgrade
        .trim_end()
        .strip_suffix("COMMIT;")
        .ok_or("transaction")?)?;
    run("DO $$ BEGIN IF (SELECT version FROM metric.format) <> 3 OR to_regclass('metric.retirements') IS NOT NULL
        THEN RAISE EXCEPTION 'partial migration'; END IF; END $$")?;
    run(&upgrade)?;
    run("GRANT SELECT, INSERT ON metric.retirements TO catalog_test;
        DO $$ BEGIN IF EXISTS(SELECT 1 FROM metric.format WHERE version=3)
        THEN RAISE EXCEPTION 'legacy check accepted'; END IF; END $$")?;
    if let Some(binary) = legacy.as_deref() {
        assert!(start_legacy(binary).is_err());
    }
    let server = fixture.start()?;
    assert_eq!(
        success(call(
            &server.1,
            TOKEN,
            &["show", "inventory_metrics", "1"],
            &Value::Null
        )?)?,
        original
    );
    assert_eq!(
        success(audit(&server, TOKEN)?)?["events"][0]["action"],
        "prior"
    );
    Ok(())
}
