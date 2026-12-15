use super::*;
use mysql::prelude::Queryable;
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires local PostgreSQL tools and Docker with Doris 4.1.3"]
async fn managed_inventory() -> TestResult {
    let (cluster, port) = database()?;
    let run = |script: &str| sql(&cluster, &port.to_string(), script);
    run(&std::fs::read_to_string("../metric-catalog/managed.sql")?)?;
    run(&std::fs::read_to_string(
        "../metric-catalog/governance.sql",
    )?)?;
    run(&std::fs::read_to_string(
        "../metric-catalog/upgrade-042.sql",
    )?)?;
    run("GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
    let cases = oracle::closing::cases().await?;
    let fixture: Value = serde_json::from_slice(oracle::closing::REQUEST)?;
    let table = &fixture["catalog"]["tables"][0];
    let config = json!({
        "database":{"port":port,"user":"catalog_test","dbname":"postgres"},
        "sources":[{"workspace":"shop","id":"stock","version":1,"table":table}],
        "identities":[
            {"workspace":"shop","actor":"owner","token":TOKEN,"write":true,"sources":["stock"],
             "access":{"models":["inventory_metrics"],"read":true},
             "managed":{"publish":true,"rollback":true,"execute":true,"historical":true,"audit":true,"revoke":true}},
            {"workspace":"shop","actor":"user","token":OTHER,"write":false,"sources":["stock"],
             "access":{"models":["inventory_metrics"]},"managed":{"execute":true}}
        ]
    });
    let (_container, options, mut admin) = cluster::start(oracle::BUILD)?;
    let password = Uuid::new_v4().to_string();
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    admin.query_drop(format!(
        "CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{password}'"
    ))?;
    cluster::load_table(&mut admin, "stock_detail", oracle::closing::snapshots()?)?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.stock_detail TO 'metric_reader'@'%'")?;
    let mut managed = json!({"workspace":"shop","source":"stock","source_version":1,
        "bindings":[{"version":7,"reader":{"model":"inventory_snapshots","table":"stock_detail",
        "port":mysql::Opts::from(options).get_tcp_port(),"grain":true,"columns":{},
        "max_rows":20,"max_bytes":4096,"timeout_secs":15}}]});
    for column in table["columns"].as_array().ok_or("columns")? {
        managed["bindings"][0]["reader"]["columns"][column["name"].as_str().ok_or("name")?] =
            json!(true);
    }
    let mut initial = config.clone();
    initial["database"]["host"] = json!("localhost");
    let catalog_secret = std::path::Path::new(&cluster.0).join("catalog-key");
    let doris_secret = std::path::Path::new(&cluster.0).join("doris-key");
    std::fs::write(&catalog_secret, "temporary\n")?;
    std::fs::write(&doris_secret, format!("{}\r\n", password))?;
    let server = Server::start(
        server_command()
            .args([
                "--enable-catalog",
                "--enable-managed",
                "--allow-private-databases",
            ])
            .env("METRIC_CATALOG_CONFIG", initial.to_string())
            .env("METRIC_MANAGED_CONFIG", managed.to_string())
            .env_remove("METRIC_CATALOG_PASSWORD")
            .env_remove("METRIC_DORIS_PASSWORD")
            .env("METRIC_CATALOG_PASSWORD_FILE", &catalog_secret)
            .env("METRIC_DORIS_PASSWORD_FILE", &doris_secret),
    )?;
    std::fs::remove_file(catalog_secret)?;
    std::fs::remove_file(doris_secret)?;
    let mut draft = json!({"name":"inventory_metrics","definition":fixture["metric_view"]["definition"],
        "expected_head":0,"sources":[{"id":"stock","version":1}],
        "queries":[{"name":"regional","sql":fixture["query"]}]});
    let statement = format!(
        "CREATE VIEW inventory_metrics WITH METRICS LANGUAGE YAML AS $${}$$",
        draft["definition"].as_str().ok_or("definition")?
    );
    let created = success(invoke(
        &server.1,
        TOKEN,
        "ddl",
        &["--request", "-", "--key", "one"],
        &json!({"statement":statement,"expected_head":0,
            "sources":draft["sources"],"queries":draft["queries"]}),
    )?)?;
    let replayed = success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "one"],
        &draft,
    )?)?;
    assert_eq!(created, replayed);
    let publish = |revision: i64, expected: i64, key: &str, token: &str| {
        call(
            &server.1,
            token,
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
    rejected(publish(1, 0, "first", OTHER)?, 2, "FORBIDDEN")?;
    let first = success(publish(1, 0, "first", TOKEN)?)?;
    assert_eq!(first["publication"], 1);
    let request = json!({"model":"inventory_metrics","query_name":"regional"});
    let id = Uuid::new_v4().to_string();
    let query = ["query", "--id", &id, "--request", "-"];
    let result = success(call(&server.1, OTHER, &query, &request)?)?;
    assert_eq!(result["binding_version"], 7);
    assert_eq!(result["query_id"], id);
    let status = ["status", &id];
    assert_eq!(
        success(call(&server.1, OTHER, &status, &Value::Null)?)?["state"],
        "success"
    );
    rejected(
        call(&server.1, TOKEN, &["cancel", &id], &Value::Null)?,
        2,
        "NOT_FOUND",
    )?;
    rejected(
        call(&server.1, OTHER, &["cancel", &id], &Value::Null)?,
        2,
        "CONFLICT",
    )?;
    let audit = governance::audit(&server, TOKEN)?;
    assert!(
        success(audit)?["events"]
            .as_array()
            .ok_or("events")?
            .iter()
            .any(|event| event["query_id"] == id
                && event["action"] == "complete"
                && event["outcome"] == "success"
                && event["publication"] == 1)
    );
    let compare = |name: &str, result: &Value| -> TestResult {
        let case = cases.iter().find(|case| case.name == name).ok_or("case")?;
        case.compare(
            &serde_json::from_value::<Vec<_>>(result["schema"].clone())?,
            &serde_json::from_value(result["rows"].clone())?,
        )?;
        println!("{name} {result}");
        Ok(())
    };
    compare("closing_regions", &result)?;
    rejected(call(&server.1, TOKEN, &query, &request)?, 2, "CONFLICT")?;
    let query = ["query", "--request", "-"];
    let mut injected = request.clone();
    injected["sql"] = json!("SELECT 1");
    rejected(
        call(&server.1, OTHER, &query, &injected)?,
        2,
        "INVALID_REQUEST",
    )?;
    let leap_sql = fixture["query"]
        .as_str()
        .ok_or("query")?
        .replace("2024-03-03", "2024-03-01");
    draft["expected_head"] = json!(1);
    draft["queries"]
        .as_array_mut()
        .ok_or("queries")?
        .push(json!({"name":"leap","sql":leap_sql}));
    let save = |body: &Value, key: &str| {
        call(
            &server.1,
            TOKEN,
            &["save", "inventory_metrics", "--request", "-", "--key", key],
            body,
        )
    };
    let report = success(call(
        &server.1,
        TOKEN,
        &["check", "inventory_metrics", "--request", "-"],
        &draft,
    )?)?;
    assert_eq!(report["baseline"], 1);
    assert_eq!(report["verdict"], "compatible");
    success(save(&draft, "two")?)?;
    let (one, two) = std::thread::scope(|scope| {
        let thread =
            scope.spawn(|| publish(2, 1, "next", TOKEN).map_err(|error| error.to_string()));
        let second = publish(2, 1, "competing", TOKEN);
        (thread.join(), second)
    });
    let one = one.map_err(|_| "worker")??;
    let two = two?;
    let (winner, loser) = if one.status.success() {
        (one, two)
    } else {
        (two, one)
    };
    assert_eq!(success(winner)?["publication"], 2);
    rejected(loser, 2, "CONFLICT")?;
    assert_eq!(success(publish(1, 0, "first", TOKEN)?)?, first);
    let mut historical = request.clone();
    historical["publication"] = json!(1);
    rejected(call(&server.1, OTHER, &query, &historical)?, 2, "FORBIDDEN")?;
    assert_eq!(
        success(call(&server.1, TOKEN, &query, &historical)?)?["revision"],
        1
    );
    let leap = json!({"model":"inventory_metrics","query_name":"leap"});
    let current = success(call(&server.1, OTHER, &query, &leap)?)?;
    assert_eq!(current["publication"], 2);
    compare("closing_leap", &current)?;
    draft["expected_head"] = json!(2);
    draft["queries"]
        .as_array_mut()
        .ok_or("queries")?
        .push(json!({"name":"invalid","sql":leap_sql.replace("2024-02-28","2024-02-27")}));
    success(save(&draft, "three")?)?;
    rejected(publish(3, 2, "invalid", TOKEN)?, 2, "POLICY_BLOCKED")?;
    draft["expected_head"] = json!(3);
    draft["queries"] = json!([{"name":"regional","sql":fixture["query"]}]);
    success(save(&draft, "four")?)?;
    rejected(publish(4, 2, "breaking", TOKEN)?, 2, "BREAKING_CHANGE")?;
    draft["expected_head"] = json!(4);
    draft["queries"] = json!([{"name":"regional","sql":leap_sql},{"name":"leap","sql":leap_sql}]);
    success(save(&draft, "five")?)?;
    rejected(publish(5, 2, "review", TOKEN)?, 2, "REVIEW_REQUIRED")?;
    let rollback = [
        "rollback",
        "inventory_metrics",
        "--request",
        "-",
        "--key",
        "restore",
    ];
    let intent = json!({"publication":1,"expected_publication":2,"reason":"incident"});
    rejected(call(&server.1, OTHER, &rollback, &intent)?, 2, "FORBIDDEN")?;
    let mut missing = managed.clone();
    missing["bindings"][0]["version"] = json!(8);
    drop(server);
    let missing_server = start(Some(&config), Some((&missing, &password)))?;
    rejected(
        call(&missing_server.1, TOKEN, &rollback, &intent)?,
        2,
        "BINDING_MISMATCH",
    )?;
    drop(missing_server);
    let server = start(Some(&config), Some((&managed, &password)))?;
    let pinned = Uuid::new_v4().to_string();
    run(&format!(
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
          WHEN (NEW.query_id = '{pinned}') EXECUTE FUNCTION metric.pause_query()"
    ))?;
    let restored = std::thread::scope(|scope| -> TestResult<Value> {
        let flight = scope.spawn(|| {
            call(
                &server.1,
                OTHER,
                &["query", "--id", &pinned, "--request", "-"],
                &leap,
            )
            .map_err(|error| error.to_string())
        });
        run(
            "SET statement_timeout=4000; DO $$ BEGIN WHILE NOT (SELECT is_called FROM metric.gate)
            LOOP PERFORM pg_sleep(0.01); END LOOP; END $$",
        )?;
        let restored = success(call(&server.1, TOKEN, &rollback, &intent)?)?;
        run("SELECT nextval('metric.gate')")?;
        let result = success(flight.join().map_err(|_| "worker")??)?;
        assert_eq!(result["publication"], 2);
        compare("closing_leap", &result)?;
        Ok(restored)
    })?;
    assert_eq!(restored["publication"], 3);
    assert_eq!(restored["revision"], 1);
    assert_eq!(restored["removed_queries"], json!(["leap"]));
    historical["publication"] = json!(2);
    rejected(call(&server.1, TOKEN, &query, &historical)?, 2, "FORBIDDEN")?;
    rejected(call(&server.1, TOKEN, &query, &leap)?, 2, "NOT_FOUND")?;
    let history = ["history", "inventory_metrics"];
    assert_eq!(
        success(call(&server.1, TOKEN, &history, &Value::Null)?)?["publications"][0],
        restored
    );
    drop(server);
    let mut drift = managed.clone();
    drift["bindings"][0]["reader"]["table"] = json!("changed");
    let changed = start(Some(&config), Some((&drift, &password)))?;
    rejected(
        call(&changed.1, TOKEN, &query, &request)?,
        2,
        "BINDING_MISMATCH",
    )?;
    drop(changed);
    let mut named = managed.clone();
    named["bindings"][0]["reader"]["host"] = json!("localhost");
    let mut command = server_command();
    command.arg("--allow-private-databases");
    let changed = start_with(command, Some(&config), Some((&named, &password)))?;
    rejected(
        call(&changed.1, TOKEN, &query, &request)?,
        2,
        "BINDING_MISMATCH",
    )?;
    drop(changed);
    managed["bindings"][0]["reader"]["host"] = json!("127.0.0.1");
    let server = start(Some(&config), Some((&managed, &password)))?;
    assert_eq!(
        success(call(&server.1, TOKEN, &query, &request)?)?["publication"],
        3
    );
    let racing = Uuid::new_v4().to_string();
    run(&format!(
        "ALTER SEQUENCE metric.gate RESTART WITH 1;
         CREATE TRIGGER pause_revoke BEFORE INSERT ON metric.admissions FOR EACH ROW
         WHEN (NEW.query_id = '{racing}') EXECUTE FUNCTION metric.pause_query()"
    ))?;
    historical["publication"] = json!(1);
    std::thread::scope(|scope| -> TestResult {
        let flight = scope.spawn(|| {
            call(
                &server.1,
                TOKEN,
                &["query", "--id", &racing, "--request", "-"],
                &historical,
            )
            .map_err(|error| error.to_string())
        });
        run(
            "SET statement_timeout=4000; DO $$ BEGIN WHILE NOT (SELECT is_called FROM metric.gate)
            LOOP PERFORM pg_sleep(0.01); END LOOP; END $$",
        )?;
        success(call(
            &server.1,
            TOKEN,
            &["revoke", "inventory_metrics", "--request", "-"],
            &json!({"publication":1,"reason":"incident"}),
        )?)?;
        run("SELECT nextval('metric.gate')")?;
        rejected(flight.join().map_err(|_| "worker")??, 2, "CANCELLED")
    })?;
    run(&format!("DO $$ BEGIN IF EXISTS (SELECT 1 FROM metric.events WHERE query_id='{racing}' AND action='run')
        THEN RAISE EXCEPTION 'revoked before dispatch'; END IF; END $$"))?;
    rejected(call(&server.1, TOKEN, &query, &historical)?, 2, "FORBIDDEN")?;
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
                "blocked",
            ],
            &json!({"publication":1,"expected_publication":3,"reason":"incident"}),
        )?,
        2,
        "FORBIDDEN",
    )?;
    run("REVOKE INSERT ON metric.admissions FROM catalog_test")?;
    rejected(
        call(&server.1, TOKEN, &query, &request)?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    run("GRANT INSERT ON metric.admissions TO catalog_test")?;
    admin.query_drop("DROP TABLE stock_detail")?;
    let failed = json!({"revision":2,"expected_publication":3,"expected_binding_version":7});
    rejected(
        call(
            &server.1,
            TOKEN,
            &[
                "publish",
                "inventory_metrics",
                "--request",
                "-",
                "--key",
                "drift",
            ],
            &failed,
        )?,
        2,
        "POLICY_BLOCKED",
    )?;
    rejected(
        call(&server.1, TOKEN, &query, &request)?,
        2,
        "POLICY_BLOCKED",
    )?;
    assert_eq!(
        success(call(&server.1, TOKEN, &history, &Value::Null)?)?["publications"][0],
        restored
    );
    run("REVOKE INSERT ON metric.completions FROM catalog_test")?;
    rejected(
        call(&server.1, TOKEN, &query, &request)?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    run("GRANT INSERT ON metric.completions TO catalog_test")?;
    let report = success(governance::audit(&server, TOKEN)?)?;
    assert_eq!(report["runtime"]["blocked"], true);
    assert_eq!(report["runtime"]["audit_failures"], 1);
    rejected(
        call(&server.1, TOKEN, &query, &request)?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    drop(server);
    assert!(start(Some(&config), Some((&managed, &password))).is_err());
    Ok(())
}
