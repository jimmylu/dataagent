use super::*;

const CREATE: &[&str] = &["create", "--request", "-", "--key", "first"];

pub(super) fn upgrade(fixture: &Fixture, mode: &str, expected: &str) -> TestResult {
    let mut config = fixture.config.clone();
    config["database"]["user"] = json!("postgres");
    let result = Command::new(env!("CARGO"))
        .args([
            "run",
            "--locked",
            "--quiet",
            "-p",
            "metric-catalog",
            "--example",
            "catalog_upgrade",
            "--",
            mode,
        ])
        .env("METRIC_CATALOG_CONFIG", config.to_string())
        .env("METRIC_CATALOG_PASSWORD", "temporary")
        .output()?;
    assert_eq!(
        result.status.success(),
        expected != "rejected",
        "{result:?} {}",
        std::fs::read_to_string(format!("{}/log", fixture.cluster.0))?
            .lines()
            .filter(|line| line.contains("ERROR:"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(
        String::from_utf8_lossy(&result.stdout).contains(expected),
        "{result:?}"
    );
    Ok(())
}

pub(super) fn setup() -> TestResult<Fixture> {
    let fixture = Fixture::new(9030)?;
    fixture.run("ALTER ROLE postgres PASSWORD 'temporary'")?;
    Ok(fixture)
}

pub(super) fn verify(fixture: &Fixture, predicate: &str) -> TestResult {
    fixture.run(&format!(
        "DO $$ BEGIN IF ({predicate}) IS NOT TRUE THEN RAISE EXCEPTION 'registry mismatch'; END IF; END $$"
    ))
}

#[test]
#[ignore = "requires temporary PostgreSQL with pg_dump and pg_restore"]
fn registry_upgrade() -> TestResult {
    let mut fixture = setup()?;
    let server = fixture.start()?;
    let first = success(call(&server.1, TOKEN, CREATE, &fixture.draft)?)?;
    drop(server);
    fixture.run("CREATE TABLE saved AS SELECT snapshot,checksum FROM metric.revisions")?;
    upgrade(&fixture, "--apply", "upgraded")?;
    fixture.run("CREATE TABLE ids AS SELECT workspace,object_id FROM metric.objects")?;
    upgrade(&fixture, "--apply", "already")?;
    verify(&fixture, "(SELECT version=5 FROM metric.format)
        AND (SELECT count(*)=3 FROM metric.objects JOIN ids USING(workspace,object_id))
        AND (SELECT count(*)=2 FROM metric.objects WHERE local_name='inventory_snapshots' AND legacy_key='stock')
        AND (SELECT count(*)=1 FROM metric.dependencies WHERE edge='source')
        AND (SELECT count(*)=1 FROM metric.revisions JOIN saved USING(snapshot,checksum))
        AND (SELECT count(*)=1 FROM metric.events)
        AND (SELECT count(*)=2 FROM metric.object_fields WHERE role='COLUMN' AND ordinal=5 AND field_name='amount')
        AND (SELECT count(*)=1 FROM metric.object_fields WHERE role='MEASURE' AND ordinal=2 AND field_name='mean_balance')")?;
    fixture.run("GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
    let server = fixture.start()?;
    assert_eq!(
        success(call(&server.1, TOKEN, CREATE, &fixture.draft)?)?,
        first
    );
    drop(server);
    fixture.restore_backup()?;
    let restored = fixture.start()?;
    assert_eq!(
        success(call(&restored.1, TOKEN, CREATE, &fixture.draft)?)?,
        first
    );
    fixture.draft["expected_head"] = json!(1);
    let saved = success(call(
        &restored.1,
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
    assert_eq!(saved["revision"], 2);
    Ok(())
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn registry_rollback() -> TestResult {
    let mut fixture = setup()?;
    let server = fixture.start()?;
    success(call(&server.1, TOKEN, CREATE, &fixture.draft)?)?;
    upgrade(&fixture, "--apply", "rejected")?;
    drop(server);
    let unchanged =
        "(SELECT version=4 FROM metric.format) AND to_regclass('metric.objects') IS NULL";
    upgrade(&fixture, "--check", "checked")?;
    verify(&fixture, unchanged)?;
    let original = fixture.config.clone();
    fixture.config["sources"][0]["table"]["columns"][0]["nullable"] = json!(false);
    upgrade(&fixture, "--apply", "rejected")?;
    fixture.config = original.clone();
    fixture.config["sources"][1]["workspace"] = json!("shop");
    fixture.config["sources"][1]["id"] = json!("extra");
    fixture.config["sources"][1]["table"]["name"] = json!("inventory_metrics");
    upgrade(&fixture, "--apply", "rejected")?;
    verify(&fixture, unchanged)?;
    fixture.config = original;
    fixture.run("UPDATE metric.revisions SET checksum=sha256('bad')")?;
    upgrade(&fixture, "--apply", "rejected")?;
    verify(&fixture, unchanged)?;
    fixture.run("UPDATE metric.revisions SET checksum=sha256(int8send(revision)||convert_to(snapshot,'UTF8'));
        CREATE FUNCTION stop_switch() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN RAISE EXCEPTION 'interrupted'; END $$;
        CREATE TRIGGER stop_switch BEFORE UPDATE ON metric.format FOR EACH ROW EXECUTE FUNCTION stop_switch()")?;
    upgrade(&fixture, "--apply", "rejected")?;
    verify(&fixture, unchanged)?;
    fixture.run("DROP TRIGGER stop_switch ON metric.format")?;
    upgrade(&fixture, "--apply", "upgraded")
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn registry_write() -> TestResult {
    let mut fixture = setup()?;
    fixture.config["identities"][0]["access"]["models"] =
        json!(["inventory_metrics", "reserved_asset"]);
    let mut reserved = fixture.config["sources"][0].clone();
    reserved["id"] = json!("reserved");
    reserved["table"]["name"] = json!("reserved_asset");
    fixture.config["sources"]
        .as_array_mut()
        .ok_or("sources")?
        .push(reserved);
    upgrade(&fixture, "--apply", "upgraded")?;
    fixture.run(
        "GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test;
        REVOKE INSERT ON metric.dependencies FROM catalog_test",
    )?;
    let server = fixture.start()?;
    rejected(
        call(&server.1, TOKEN, CREATE, &fixture.draft)?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    verify(
        &fixture,
        "NOT EXISTS(SELECT FROM metric.revisions)
        AND NOT EXISTS(SELECT FROM metric.objects WHERE kind='METRIC_VIEW')
        AND NOT EXISTS(SELECT FROM metric.events WHERE outcome='success')",
    )?;
    fixture.run("GRANT INSERT ON metric.dependencies TO catalog_test")?;
    let mut collision = fixture.draft.clone();
    collision["name"] = json!("reserved_asset");
    collision["queries"] = json!([]);
    rejected(call(&server.1, TOKEN, CREATE, &collision)?, 2, "CONFLICT")?;
    for token in [TOKEN, OTHER] {
        success(call(&server.1, token, CREATE, &fixture.draft)?)?;
    }
    let mut next = fixture.draft.clone();
    next["expected_head"] = json!(1);
    let save = |key: &str| {
        call(
            &server.1,
            TOKEN,
            &["save", "inventory_metrics", "--request", "-", "--key", key],
            &next,
        )
        .map_err(|error| error.to_string())
    };
    let (left, right) = std::thread::scope(|scope| {
        let left = scope.spawn(|| save("left"));
        let right = save("right");
        (left.join(), right)
    });
    let left = left.map_err(|_| "thread failed")??;
    let right = right?;
    let (winner, loser, key) = if left.status.success() {
        (left, right, "left")
    } else {
        (right, left, "right")
    };
    assert_eq!(success(winner)?, success(save(key)?)?);
    rejected(loser, 2, "CONFLICT")?;
    verify(&fixture, "(SELECT count(*)=3 AND count(DISTINCT object_id)=2 FROM metric.object_versions WHERE kind='METRIC_VIEW')
        AND (SELECT count(*)=3 FROM metric.dependencies)
        AND (SELECT count(*)=3 FROM metric.events WHERE outcome='success' AND action IN ('create','save'))")?;
    drop(server);
    let mut updated = fixture.config["sources"][0].clone();
    updated["version"] = json!(2);
    fixture.config["sources"]
        .as_array_mut()
        .ok_or("sources")?
        .push(updated);
    let server = fixture.start()?;
    next["expected_head"] = json!(2);
    next["sources"][0]["version"] = json!(2);
    success(call(
        &server.1,
        TOKEN,
        &[
            "save",
            "inventory_metrics",
            "--request",
            "-",
            "--key",
            "third",
        ],
        &next,
    )?)?;
    verify(
        &fixture,
        "(SELECT count(*)=2 AND count(DISTINCT object_id)=1 FROM metric.object_versions
        WHERE workspace='shop' AND source_id='stock')
        AND (SELECT count(*)=1 FROM metric.dependencies WHERE version=3 AND upstream_version=2)",
    )
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn registry_declared_dependency() -> TestResult {
    let mut fixture = setup()?;
    fixture.config["identities"][0]["access"]["models"] = json!(["orders", "totals"]);
    fixture.config["identities"][0]["sources"] = json!(["stock", "raw"]);
    fixture.config["sources"]
        .as_array_mut()
        .ok_or("sources")?
        .push(json!({
            "workspace":"shop","id":"raw","version":1,
            "table":{"name":"sales","columns":[{"name":"amount","type":"int64","nullable":true}]}
        }));
    let server = fixture.start()?;
    let mut draft = json!({"name":"orders","expected_head":0,
        "definition":"version: 0.1\nsource: sales\nmeasures: [{name: revenue, expr: SUM(amount)}]\n",
        "sources":[{"id":"raw","version":1}],
        "queries":[{"name":"report","sql":"SELECT MEASURE(revenue) AS amount FROM orders"}]});
    success(call(&server.1, TOKEN, CREATE, &draft)?)?;
    draft["name"] = json!("totals");
    draft["queries"] = json!([]);
    draft["sources"][0]["upstream"] = json!({"model":"orders","revision":1,"query":"report"});
    success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "child"],
        &draft,
    )?)?;
    drop(server);
    upgrade(&fixture, "--apply", "upgraded")?;
    verify(&fixture, "(SELECT count(*)=1 FROM metric.dependencies dep
        JOIN metric.objects child USING(workspace,object_id)
        JOIN metric.objects parent ON parent.workspace=dep.workspace AND parent.object_id=dep.upstream_id
        WHERE dep.edge='declared' AND child.local_name='totals' AND parent.local_name='orders'
        AND dep.upstream_version=1)")?;
    fixture.run("INSERT INTO metric.bindings VALUES ('shop','stock',1,7,sha256('binding'));
        DO $$ BEGIN
            INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,actor,reviewed,removed_queries,request_key,request_hash)
            VALUES ('shop','orders',1,1,'stock',1,7,'owner',false,'{}','wrong',sha256('wrong'));
            RAISE EXCEPTION 'wrong binding accepted';
        EXCEPTION WHEN foreign_key_violation THEN NULL;
        END $$")
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn registry_history() -> TestResult {
    let fixture = setup()?;
    let server = fixture.start()?;
    success(call(&server.1, TOKEN, CREATE, &fixture.draft)?)?;
    let id = Uuid::new_v4().to_string();
    fixture.run(&format!("INSERT INTO metric.bindings VALUES ('shop','stock',1,7,sha256(convert_to('metric-doris/040/{}','UTF8')));
        INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,actor,reviewed,removed_queries,request_key,request_hash,rollback_to,reason)
        VALUES ('shop','inventory_metrics',1,1,'stock',1,7,'owner',false,'{{}}','one',sha256('one'),NULL,NULL),
               ('shop','inventory_metrics',2,1,'stock',1,7,'owner',false,'{{}}','two',sha256('two'),1,'incident');
        INSERT INTO metric.admissions(workspace,query_id,actor,name,publication,query_name)
        VALUES('shop','{id}','owner','inventory_metrics',1,'regional')",fixture.reader))?;
    drop(server);
    upgrade(&fixture, "--apply", "rejected")?;
    fixture.run(&format!(
        "INSERT INTO metric.completions(workspace,query_id,outcome) VALUES('shop','{id}','failed')"
    ))?;
    let server = fixture.start()?;
    success(call(
        &server.1,
        TOKEN,
        &["revoke", "inventory_metrics", "--request", "-"],
        &json!({"publication":2,"reason":"incident"}),
    )?)?;
    let check = |server: &Server| -> TestResult {
        rejected(
            call(
                &server.1,
                PEER,
                &["show", "inventory_metrics", "1"],
                &Value::Null,
            )?,
            2,
            "FORBIDDEN",
        )?;
        rejected(
            call(
                &server.1,
                PEER,
                &["query", "--request", "-"],
                &json!({"model":"inventory_metrics","query_name":"regional"}),
            )?,
            2,
            "FORBIDDEN",
        )?;
        assert_eq!(
            success(call(&server.1, TOKEN, &["status", &id], &Value::Null)?)?["state"],
            "failed"
        );
        Ok(())
    };
    check(&server)?;
    drop(server);
    upgrade(&fixture, "--apply", "upgraded")?;
    fixture.run("GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
    let server = fixture.start()?;
    check(&server)?;
    success(lifecycle::ddl(
        &server,
        TOKEN,
        "retire",
        &json!({"statement":"DROP VIEW inventory_metrics","expected_head":1}),
    )?)?;
    verify(&fixture, "(SELECT count(*)=1 FROM metric.publications JOIN metric.retirements USING(workspace,object_id)
        JOIN metric.events USING(workspace,object_id,publication) WHERE rollback_to=1 AND action='revoke')")
}
