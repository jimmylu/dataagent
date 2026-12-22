//! H6302：独立部署的格式 5 升级与恢复。

use super::*;

const CREATE: &[&str] = &["create", "--request", "-", "--key", "first"];
const PUBLICATIONS: &str = "INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,actor,reviewed,removed_queries,request_key,request_hash,rollback_to,reason)
    VALUES ('shop','inventory_metrics',1,1,'stock',1,7,'owner',false,'{}','one',sha256('one'),NULL,NULL),
           ('shop','inventory_metrics',2,1,'stock',1,7,'owner',false,'{}','two',sha256('two'),1,'incident')";

/// 服务包布局的目录：`bin/catalog_upgrade`、四个 SQL 与 `SHA256SUMS`。
struct Package {
    root: PathBuf,
    assembled: bool,
}

impl Package {
    /// 给出 `METRIC_TEST_SERVICE_PACKAGE` 时用解包目录，否则按同样的布局组装一份。
    fn prepare() -> TestResult<Self> {
        let given = std::env::var_os("METRIC_TEST_SERVICE_PACKAGE").map(PathBuf::from);
        let assembled = given.is_none();
        let root = match given {
            Some(root) => root,
            None => {
                let root =
                    std::env::temp_dir().join(format!("metric-package-{}", uuid::Uuid::new_v4()));
                std::fs::create_dir_all(root.join("bin"))?;
                std::fs::create_dir_all(root.join("sql"))?;
                std::fs::copy(upgrade_tool(), root.join("bin/catalog_upgrade"))?;
                for file in ["schema", "managed", "governance", "upgrade-042"] {
                    std::fs::copy(
                        format!("../metric-catalog/{file}.sql"),
                        root.join(format!("sql/{file}.sql")),
                    )?;
                }
                let files = [
                    "bin/catalog_upgrade",
                    "sql/schema.sql",
                    "sql/managed.sql",
                    "sql/governance.sql",
                    "sql/upgrade-042.sql",
                ];
                let sums = Command::new("shasum")
                    .args(["-a", "256"])
                    .args(files)
                    .current_dir(&root)
                    .output()?;
                assert!(sums.status.success(), "{sums:?}");
                std::fs::write(root.join("SHA256SUMS"), sums.stdout)?;
                root
            }
        };
        let checked = Command::new("shasum")
            .args(["-a", "256", "-c", "SHA256SUMS"])
            .current_dir(&root)
            .output()?;
        assert!(checked.status.success(), "{checked:?}");
        let listed = String::from_utf8(checked.stdout)?;
        // 两种模式都核对升级工具与四个初始化 SQL；真实服务包再核对四个可选 SQL。
        let mut expected = vec![
            "bin/catalog_upgrade",
            "sql/schema.sql",
            "sql/managed.sql",
            "sql/governance.sql",
            "sql/upgrade-042.sql",
        ];
        if !assembled {
            expected.extend([
                "sql/namespaces.sql",
                "sql/discovery.sql",
                "sql/external.sql",
                "sql/external-cleanup.sql",
            ]);
        }
        let ok: Vec<&str> = listed
            .lines()
            .filter(|line| line.ends_with(": OK"))
            .collect();
        for file in expected {
            assert!(
                ok.iter().any(|line| *line == format!("{file}: OK")),
                "{listed}"
            );
        }
        let sums = std::fs::read_to_string(root.join("SHA256SUMS"))?;
        assert_eq!(ok.len(), sums.lines().count(), "{listed}");
        Ok(Self { root, assembled })
    }

    fn tool(&self) -> PathBuf {
        self.root.join("bin/catalog_upgrade")
    }

    fn sql(&self, name: &str) -> TestResult<String> {
        Ok(std::fs::read_to_string(
            self.root.join(format!("sql/{name}.sql")),
        )?)
    }
}

impl Drop for Package {
    fn drop(&mut self) {
        if self.assembled {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}

/// 升级前后要保持一致的状态：发布历史、审计事件与任务状态。
fn state(server: &Server, id: &str) -> TestResult<Value> {
    let history = success(call(
        &server.1,
        TOKEN,
        &["history", "inventory_metrics"],
        &Value::Null,
    )?)?;
    let report = success(audit(server, TOKEN)?)?;
    // 任务状态只对提交它的身份可见，发布历史与审计用所有者身份读取。
    let status = success(call(&server.1, PEER, &["status", id], &Value::Null)?)?;
    let mut events: Vec<String> = report["events"]
        .as_array()
        .ok_or("events")?
        .iter()
        .map(|event| {
            let mut event = event.clone();
            if let Some(fields) = event.as_object_mut() {
                fields.remove("created_at");
                fields.remove("duration_ms");
            }
            event.to_string()
        })
        .collect();
    events.sort();
    Ok(json!({"publications":history["publications"],"events":events,"status":status["state"]}))
}

/// 把同一份备份恢复到新建的库。
fn restore(fixture: &Fixture, backup: &str, dbname: &str) -> TestResult {
    fixture.run(&format!("CREATE DATABASE {dbname}"))?;
    let port = fixture.port.to_string();
    let output = Command::new("pg_restore")
        .args(["-h", &fixture.cluster.0, "-p", &port, "-U", "postgres"])
        .args(["--exit-on-error", "-d", dbname, backup])
        .output()?;
    assert!(output.status.success(), "{output:?}");
    Ok(())
}

#[test]
#[ignore = "requires temporary PostgreSQL with pg_dump and pg_restore"]
fn packaged_upgrade_and_restore() -> TestResult {
    let package = Package::prepare()?;
    let (cluster, port) = cluster_with("")?;
    let mut fixture = Fixture::with(cluster, port, 9030)?;
    for file in ["schema", "managed", "governance", "upgrade-042"] {
        fixture.run(&package.sql(file)?)?;
    }
    fixture.roles()?;
    assert_eq!(fixture.query("SELECT version FROM metric.format")?, "4");

    // 格式 4 上建模型、插入旧发布与已撤销发布，并留下一条未结任务。
    let server = fixture.start()?;
    let first = success(call(&server.1, TOKEN, CREATE, &fixture.draft)?)?;
    drop(server);
    fixture.run(&format!(
        "INSERT INTO metric.bindings VALUES ('shop','stock',1,7,sha256(convert_to('metric-doris/040/{}','UTF8')));
         {PUBLICATIONS}",
        fixture.reader
    ))?;
    let server = fixture.start()?;
    success(call(
        &server.1,
        TOKEN,
        &["revoke", "inventory_metrics", "--request", "-"],
        &json!({"publication":2,"reason":"incident"}),
    )?)?;
    let crashed = uuid::Uuid::new_v4().to_string();
    fixture.run(&format!(
        "INSERT INTO metric.admissions(workspace,query_id,actor,name,publication,query_name)
         VALUES('shop','{crashed}','peer','inventory_metrics',1,'regional')"
    ))?;
    assert_eq!(state(&server, &crashed)?["status"], "pending_review");
    drop(server);

    // 未结任务阻断升级，库保持格式 4。
    let (ok, said) = fixture.upgrade(&package.tool(), "--check")?;
    assert!(!ok && said.starts_with("rejected"), "{said}");
    assert_eq!(fixture.query("SELECT version FROM metric.format")?, "4");
    assert_eq!(
        fixture.query("SELECT to_regclass('metric.objects') IS NULL")?,
        "t"
    );
    let (ok, said) = fixture.upgrade(&package.tool(), "--apply")?;
    assert!(!ok && said.starts_with("rejected"), "{said}");
    assert_eq!(fixture.query("SELECT version FROM metric.format")?, "4");

    // 核查任务后备份；两份副本都从这份备份恢复。
    let server = fixture.start()?;
    success(call(
        &server.1,
        TOKEN,
        &["recover", &crashed, "--request", "-"],
        &json!({"reason":"verified_stopped"}),
    )?)?;
    let before = state(&server, &crashed)?;
    assert_eq!(before["status"], "reviewed");
    assert_eq!(
        before["publications"]
            .as_array()
            .ok_or("publications")?
            .len(),
        2
    );
    drop(server);
    let backup = format!("{}/format4.dump", fixture.cluster.0);
    let dump = Command::new("pg_dump")
        .args(["-h", &fixture.cluster.0, "-p"])
        .arg(fixture.port.to_string())
        .args([
            "-U", "postgres", "-Fc", "-n", "metric", "-f", &backup, "postgres",
        ])
        .output()?;
    assert!(dump.status.success(), "{dump:?}");
    restore(&fixture, &backup, "copy5")?;
    restore(&fixture, &backup, "copy4")?;

    // 副本升到格式 5：检查、升级、重复升级。
    fixture.config["database"]["dbname"] = json!("copy5");
    for (mode, expected) in [
        ("--check", "checked"),
        ("--apply", "upgraded"),
        ("--apply", "already upgraded"),
    ] {
        let (ok, said) = fixture.upgrade(&package.tool(), mode)?;
        assert!(ok && said == expected, "{mode}: {said}");
    }
    assert_eq!(
        fixture.query("SELECT version FROM metric.format")?,
        "4",
        "升级只作用于副本"
    );
    sql_in(
        &fixture.cluster,
        &port.to_string(),
        "copy5",
        "GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test",
    )?;
    let upgraded = fixture.start()?;
    assert_eq!(state(&upgraded, &crashed)?, before);
    assert_eq!(
        success(call(&upgraded.1, TOKEN, CREATE, &fixture.draft)?)?,
        first
    );
    rejected(
        call(
            &upgraded.1,
            PEER,
            &["query", "--request", "-"],
            &json!({"model":"inventory_metrics","query_name":"regional"}),
        )?,
        2,
        "FORBIDDEN",
    )?;
    drop(upgraded);

    // 同一份备份恢复出的格式 4 库仍是旧状态，并且可以继续写入。
    fixture.config["database"]["dbname"] = json!("copy4");
    let old = fixture.start()?;
    assert_eq!(state(&old, &crashed)?, before);
    assert_eq!(
        success(call(&old.1, TOKEN, CREATE, &fixture.draft)?)?,
        first
    );
    let mut next = fixture.draft.clone();
    next["expected_head"] = json!(1);
    let saved = success(call(
        &old.1,
        TOKEN,
        &[
            "save",
            "inventory_metrics",
            "--request",
            "-",
            "--key",
            "second",
        ],
        &next,
    )?)?;
    assert_eq!(saved["revision"], 2);
    Ok(())
}
