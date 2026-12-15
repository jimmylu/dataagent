use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Output, Stdio};

use serde_json::{Value, json};

#[path = "../../test-support/doris.rs"]
pub mod cluster;
#[path = "catalog/governance.rs"]
mod governance;
#[path = "catalog/managed.rs"]
mod managed;
#[path = "../../test-support/oracle.rs"]
pub mod oracle;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const OTHER: &str = "1123456789abcdef0123456789abcdef";

fn metric() -> Command {
    Command::new(
        std::env::var_os("METRIC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_metric").into()),
    )
}

struct Server(Child, String);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(config: Option<&Value>) -> TestResult<Server> {
    start(config, None)
}

fn start(config: Option<&Value>, managed: Option<(&Value, &str)>) -> TestResult<Server> {
    start_with(metric(), config, managed)
}

fn start_with(
    mut command: Command,
    config: Option<&Value>,
    managed: Option<(&Value, &str)>,
) -> TestResult<Server> {
    command.args(["serve", "--bind", "127.0.0.1:0"]);
    if let Some((config, password)) = managed {
        command
            .arg("--enable-managed")
            .env("METRIC_MANAGED_CONFIG", config.to_string())
            .env("METRIC_DORIS_PASSWORD", password);
    }
    if let Some(config) = config {
        command
            .arg("--enable-catalog")
            .env("METRIC_CATALOG_CONFIG", config.to_string())
            .env("METRIC_CATALOG_PASSWORD", "temporary");
    }
    let mut server = Server(command.stderr(Stdio::piped()).spawn()?, String::new());
    let mut line = String::new();
    BufReader::new(server.0.stderr.take().ok_or("stderr")?).read_line(&mut line)?;
    server.1 = line
        .trim()
        .strip_prefix("metric listening on ")
        .ok_or_else(|| format!("server failed: {line}"))?
        .to_owned();
    Ok(server)
}

fn get(server: &Server, token: &str) -> TestResult<String> {
    let mut stream = TcpStream::connect(&server.1)?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    write!(
        stream,
        "GET /v1/assets/models HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
    )?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    Ok(response)
}

fn lose_create_response(server: &Server, body: &Value) -> TestResult {
    let mut stream = TcpStream::connect(&server.1)?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    let bytes = serde_json::to_vec(body)?;
    write!(
        stream,
        "POST /v1/assets/models HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {TOKEN}\r\nIdempotency-Key: first\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        bytes.len()
    )?;
    stream.write_all(&bytes)?;
    let mut status = [0; 12];
    stream.read_exact(&mut status)?;
    assert_eq!(&status, b"HTTP/1.1 201");
    Ok(())
}

#[cfg(unix)]
#[test]
fn sigterm_drains_request() -> TestResult {
    use std::time::{Duration, Instant};

    let mut server = serve(None)?;
    let body = include_bytes!("fixtures/request.json");
    let mut client = TcpStream::connect(&server.1)?;
    client.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(
        client,
        "POST /v1/compile HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nExpect: 100-continue\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    let mut response = BufReader::new(client);
    let mut header = String::new();
    response.read_line(&mut header)?;
    assert!(header.starts_with("HTTP/1.1 100 "), "{header}");
    assert!(
        Command::new("kill")
            .args(["-TERM", &server.0.id().to_string()])
            .status()?
            .success()
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while TcpStream::connect(&server.1).is_ok() {
        assert!(Instant::now() < deadline, "listener still open");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(server.0.try_wait()?.is_none(), "request was interrupted");
    response.get_mut().write_all(body)?;
    let mut result = String::new();
    response.read_to_string(&mut result)?;
    let (headers, json_body) = result.split_once("\r\n\r\n").ok_or("response")?;
    assert!(headers.trim_start().starts_with("HTTP/1.1 200 "));
    assert_eq!(
        serde_json::from_str::<Value>(json_body)?["output_schema"][0]["name"],
        "total"
    );
    loop {
        if let Some(status) = server.0.try_wait()? {
            assert!(status.success(), "{status}");
            return Ok(());
        }
        assert!(Instant::now() < deadline, "shutdown did not finish");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn catalog_mode() -> TestResult {
    let help = metric().args(["serve", "--help"]).output()?;
    assert!(String::from_utf8(help.stdout)?.contains("--enable-catalog"));
    assert!(get(&serve(None)?, TOKEN)?.starts_with("HTTP/1.1 404"));
    for args in [&["--enable-query"][..], &["--bind", "0.0.0.0:0"]] {
        let output = metric()
            .args(["serve", "--enable-catalog"])
            .args(args)
            .env_remove("METRIC_CATALOG_CONFIG")
            .output()?;
        assert!(!output.status.success());
        assert!(!String::from_utf8(output.stderr)?.contains("METRIC_CATALOG_CONFIG"));
    }
    Ok(())
}

#[test]
fn ddl_command() -> TestResult {
    let help = metric().args(["ddl", "--help"]).output()?;
    assert!(help.status.success());
    assert!(String::from_utf8(help.stdout)?.contains("--request"));
    rejected(
        metric().args(["ddl", "--raw", "secret"]).output()?,
        2,
        "INVALID_REQUEST",
    )
}

#[test]
fn governance_commands() -> TestResult {
    for action in ["status", "cancel", "recover", "revoke"] {
        assert!(
            metric()
                .args(["model", action, "--help"])
                .output()?
                .status
                .success()
        );
    }
    assert!(
        metric()
            .args(["audit", "list", "--help"])
            .output()?
            .status
            .success()
    );
    rejected(
        call("127.0.0.1:1", TOKEN, &["cancel", "../bad"], &Value::Null)?,
        2,
        "INVALID_REQUEST",
    )
}

#[test]
fn managed_mode() -> TestResult {
    for command in ["publish", "history", "rollback", "query"] {
        assert!(
            metric()
                .args(["model", command, "--help"])
                .output()?
                .status
                .success()
        );
    }
    assert!(
        !metric()
            .args(["serve", "--enable-managed"])
            .output()?
            .status
            .success()
    );
    assert!(
        !metric()
            .args(["serve", "--enable-catalog", "--enable-managed"])
            .env_remove("METRIC_MANAGED_CONFIG")
            .env_remove("METRIC_CATALOG_CONFIG")
            .output()?
            .status
            .success()
    );
    Ok(())
}

#[test]
fn lineage_commands() -> TestResult {
    for command in ["lineage", "check"] {
        let output = metric().args(["model", command, "--help"]).output()?;
        assert!(output.status.success(), "{output:?}");
    }
    Ok(())
}

fn call(address: &str, token: &str, args: &[&str], body: &Value) -> TestResult<Output> {
    invoke(address, token, "model", args, body)
}

fn invoke(
    address: &str,
    token: &str,
    command: &str,
    args: &[&str],
    body: &Value,
) -> TestResult<Output> {
    let mut child = metric()
        .arg(command)
        .args(args)
        .env("METRIC_CATALOG_ADDR", address)
        .env("METRIC_CATALOG_TOKEN", token)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if !body.is_null() {
        child
            .stdin
            .take()
            .ok_or("stdin")?
            .write_all(body.to_string().as_bytes())?;
    }
    Ok(child.wait_with_output()?)
}

fn success(output: Output) -> TestResult<Value> {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn rejected(output: Output, exit: i32, code: &str) -> TestResult {
    assert_eq!(output.status.code(), Some(exit));
    assert!(output.stdout.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stderr)?,
        json!({"error":{"code":code}})
    );
    Ok(())
}

struct Cluster(String);

impl Drop for Cluster {
    fn drop(&mut self) {
        let _ = Command::new("pg_ctl")
            .args(["-D", &self.0, "-m", "immediate", "stop"])
            .output();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sql(root: &Cluster, port: &str, script: &str) -> TestResult {
    sql_in(root, port, "postgres", script)
}

fn sql_in(root: &Cluster, port: &str, dbname: &str, script: &str) -> TestResult {
    let result = Command::new("psql")
        .args([
            "-X",
            "-h",
            &root.0,
            "-p",
            port,
            "-U",
            "postgres",
            "-d",
            dbname,
            "-v",
            "ON_ERROR_STOP=1",
            "-c",
            script,
        ])
        .output()?;
    assert!(result.status.success(), "{result:?}");
    Ok(())
}

fn database() -> TestResult<(Cluster, u16)> {
    let directory = format!("/tmp/metric-{}", uuid::Uuid::new_v4());
    std::fs::create_dir(&directory)?;
    let cluster = Cluster(directory);
    let init = Command::new("initdb")
        .args([
            "-D",
            &cluster.0,
            "-U",
            "postgres",
            "--auth-local=trust",
            "--auth-host=scram-sha-256",
            "--no-locale",
            "-E",
            "UTF8",
        ])
        .output()?;
    assert!(init.status.success(), "{init:?}");
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let port_text = port.to_string();
    let start = Command::new("pg_ctl")
        .args([
            "-D",
            &cluster.0,
            "-l",
            &format!("{}/log", cluster.0),
            "-o",
            &format!("-h 127.0.0.1 -p {port} -k {}", cluster.0),
            "-w",
            "start",
        ])
        .output()?;
    assert!(
        start.status.success(),
        "{start:?}\n{}",
        std::fs::read_to_string(format!("{}/log", cluster.0))?
    );
    let run = |script: &str| sql(&cluster, &port_text, script);
    run(&std::fs::read_to_string("../metric-catalog/schema.sql")?)?;
    run(
        "CREATE ROLE catalog_test LOGIN PASSWORD 'temporary'; GRANT USAGE ON SCHEMA metric TO catalog_test; GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test",
    )?;
    Ok((cluster, port))
}

#[test]
#[ignore = "requires local initdb, pg_ctl, psql and a non-root account"]
fn postgres_revisions() -> TestResult {
    let (cluster, port) = database()?;
    let run = |script: &str| sql(&cluster, &port.to_string(), script);
    let fixture: Value = serde_json::from_str(include_str!(
        "../../metric-doris/src/models/inventory_snapshots.json"
    ))?;
    let config = json!({
        "database":{"port":port,"user":"catalog_test","dbname":"postgres"},
        "sources":[{"workspace":"shop","id":"inventory","version":1,"table":fixture["catalog"]["tables"][0]}],
        "identities":[
            {"workspace":"shop","actor":"author","token":TOKEN,"write":true,"sources":["inventory"]},
            {"workspace":"other","actor":"author","token":OTHER,"write":false,"sources":[]}
        ]
    });
    let server = serve(Some(&config))?;
    assert!(get(&server, "invalid")?.starts_with("HTTP/1.1 401"));
    let mut body = json!({
        "name":"inventory_metrics","expected_head":0,"definition":fixture["metric_view"]["definition"],
        "sources":[{"id":"inventory","version":1}],"queries":[]
    });
    let create = ["create", "--request", "-", "--key", "first"];
    let show = ["show", "inventory_metrics", "1"];
    lose_create_response(&server, &body)?;
    let first = success(call(&server.1, TOKEN, &create, &body)?)?;
    assert_eq!(first["revision"], 1);
    assert_eq!(first["snapshot"]["catalog"], fixture["catalog"]);
    assert_eq!(first["snapshot"]["metric_view"], fixture["metric_view"]);
    assert_eq!(first["snapshot"]["actor"], "author");
    rejected(call(&server.1, OTHER, &create, &body)?, 2, "FORBIDDEN")?;
    rejected(call(&server.1, OTHER, &show, &Value::Null)?, 2, "NOT_FOUND")?;
    rejected(
        call(
            &server.1,
            TOKEN,
            &["create", "--request", "-", "--key", "duplicate"],
            &body,
        )?,
        2,
        "CONFLICT",
    )?;
    assert_eq!(
        success(call(&server.1, OTHER, &["list"], &Value::Null)?)?,
        json!({"models":[]})
    );
    let mut retry = body.clone();
    retry["queries"] = json!([{"name":"regions","sql":fixture["query"]}]);
    rejected(call(&server.1, TOKEN, &create, &retry)?, 2, "CONFLICT")?;
    retry["expected_head"] = json!(1);
    let save = |key: &str| {
        call(
            &server.1,
            TOKEN,
            &["save", "inventory_metrics", "--request", "-", "--key", key],
            &retry,
        )
    };
    let (one, two) = std::thread::scope(|scope| {
        let first = scope.spawn(|| save("one").map_err(|error| error.to_string()));
        let second = save("two");
        (first.join(), second)
    });
    let one = one.map_err(|_| "thread failed")??;
    let two = two?;
    let (winner, loser) = if one.status.success() {
        (one, two)
    } else {
        (two, one)
    };
    let second = success(winner)?;
    assert_eq!(second["revision"], 2);
    assert_eq!(
        second["snapshot"]["queries"][0]["schema"][2]["type"],
        "decimal(22,2)"
    );
    rejected(loser, 2, "CONFLICT")?;
    assert_eq!(success(call(&server.1, TOKEN, &create, &body)?)?, first);
    drop(server);
    let mut changed = config.clone();
    changed["sources"][0]["table"]["columns"][0]["nullable"] = json!(false);
    let drift = serve(Some(&changed))?;
    assert_eq!(success(call(&drift.1, TOKEN, &show, &Value::Null)?)?, first);
    let mut another = body.clone();
    another["name"] = json!("other_metrics");
    rejected(
        call(
            &drift.1,
            TOKEN,
            &["create", "--request", "-", "--key", "different"],
            &another,
        )?,
        2,
        "CONFLICT",
    )?;
    drop(drift);
    changed["identities"][0]["sources"] = json!(["new_source"]);
    changed["sources"][0]["id"] = json!("new_source");
    let limited = serve(Some(&changed))?;
    rejected(
        call(&limited.1, TOKEN, &show, &Value::Null)?,
        2,
        "FORBIDDEN",
    )?;
    rejected(call(&limited.1, TOKEN, &create, &body)?, 2, "FORBIDDEN")?;
    let mut replace = body.clone();
    replace["expected_head"] = json!(2);
    replace["sources"][0]["id"] = json!("new_source");
    rejected(
        call(
            &limited.1,
            TOKEN,
            &[
                "save",
                "inventory_metrics",
                "--request",
                "-",
                "--key",
                "replace",
            ],
            &replace,
        )?,
        2,
        "FORBIDDEN",
    )?;
    drop(limited);
    let server = serve(Some(&config))?;
    assert_eq!(
        success(call(&server.1, TOKEN, &["list"], &Value::Null)?)?,
        json!({"models":[{"name":"inventory_metrics","head_revision":2}]})
    );
    assert_eq!(
        success(call(
            &server.1,
            TOKEN,
            &["list", "--after", "inventory_metrics"],
            &Value::Null
        )?)?,
        json!({"models":[]})
    );
    assert_eq!(
        success(call(&server.1, TOKEN, &show, &Value::Null)?)?,
        first
    );
    assert_eq!(
        success(call(
            &server.1,
            TOKEN,
            &["show", "inventory_metrics", "2"],
            &Value::Null
        )?)?,
        second
    );
    let mut candidate = retry.clone();
    candidate["expected_head"] = json!(2);
    candidate["definition"] = json!(
        fixture["metric_view"]["definition"]
            .as_str()
            .ok_or("definition")?
            .replace("  - name: warehouse\n    expr: warehouse\n", "")
    );
    let check = success(call(
        &server.1,
        TOKEN,
        &["check", "inventory_metrics", "--request", "-"],
        &candidate,
    )?)?;
    assert_eq!(check["verdict"], "breaking");
    assert_eq!(check["affected_queries"][0]["name"], "regions");
    assert_eq!(check["affected_queries"][0]["old_sql_valid"], false);
    assert!(
        check["affected_queries"][0]["path"]
            .as_array()
            .ok_or("missing path")?
            .contains(&json!("dimension/warehouse"))
    );
    rejected(
        call(
            &server.1,
            TOKEN,
            &[
                "save",
                "inventory_metrics",
                "--request",
                "-",
                "--key",
                "invalid",
            ],
            &candidate,
        )?,
        2,
        "INVALID_MODEL",
    )?;
    body["expected_head"] = json!(2);
    run("REVOKE INSERT ON metric.revisions FROM catalog_test")?;
    rejected(
        call(
            &server.1,
            TOKEN,
            &[
                "save",
                "inventory_metrics",
                "--request",
                "-",
                "--key",
                "fail",
            ],
            &body,
        )?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    assert!(get(&server, TOKEN)?.contains("\"head_revision\":2"));
    run("UPDATE metric.revisions SET snapshot = '{}' WHERE revision=1")?;
    rejected(
        call(&server.1, TOKEN, &show, &Value::Null)?,
        1,
        "CATALOG_UNAVAILABLE",
    )?;
    drop(server);
    run("DELETE FROM metric.format")?;
    assert!(serve(Some(&config)).is_err());
    Ok(())
}

#[test]
#[ignore = "requires local initdb, pg_ctl, psql and a non-root account"]
fn postgres_lineage() -> TestResult {
    let (cluster, port) = database()?;
    let run = |script: &str| sql(&cluster, &port.to_string(), script);
    const RAW_ONLY: &str = "2123456789abcdef0123456789abcdef";
    let source = |id: &str| {
        json!({"workspace":"shop","id":id,"version":1,
        "table":{"name":"sales","columns":[{"name":"amount","type":"int64","nullable":true}]}})
    };
    let config = json!({
        "database":{"port":port,"user":"catalog_test","dbname":"postgres"},
        "sources":[source("raw"),source("derived")],
        "identities":[
            {"workspace":"shop","actor":"author","token":TOKEN,"write":true,"sources":["raw","derived"]},
            {"workspace":"shop","actor":"limited","token":OTHER,"write":true,"sources":["derived"]},
            {"workspace":"shop","actor":"raw_only","token":RAW_ONLY,"write":true,"sources":["raw"]}
        ]
    });
    let server = serve(Some(&config))?;
    let model = |name: &str, id: &str| {
        json!({"name":name,"expected_head":0,
        "definition":"version: 0.1\nsource: sales\nmeasures: [{name: revenue, expr: SUM(amount)}]\n",
        "sources":[{"id":id,"version":1}],
        "queries":[{"name":"report","sql":format!("SELECT MEASURE(revenue) AS amount FROM {name}")}]})
    };
    let parent = |name: &str| json!({"model":name,"revision":1,"query":"report"});
    let mut sales = model("orders", "raw");
    let create_orders = ["create", "--request", "-", "--key", "orders"];
    let first = success(call(&server.1, TOKEN, &create_orders, &sales)?)?;
    assert!(first["snapshot"]["sources"][0].get("upstream").is_none());
    drop(server);
    run("DROP INDEX metric.revisions_sources;
         ALTER TABLE metric.format DROP CONSTRAINT format_version_check;
         UPDATE metric.format SET version=1;
         ALTER TABLE metric.format ADD CHECK (version=1)")?;
    assert!(serve(Some(&config)).is_err());
    run(&std::fs::read_to_string(
        "../metric-catalog/upgrade-039.sql",
    )?)?;
    let server = serve(Some(&config))?;
    assert_eq!(
        success(call(&server.1, TOKEN, &create_orders, &sales)?)?,
        first
    );
    let create = |body: &Value, key: &str| {
        call(
            &server.1,
            TOKEN,
            &["create", "--request", "-", "--key", key],
            body,
        )
    };
    let mut totals = model("totals", "derived");
    totals["sources"][0]["upstream"] = parent("missing");
    rejected(create(&totals, "missing")?, 2, "INVALID_MODEL")?;
    totals["sources"][0]["upstream"] = parent("totals");
    rejected(create(&totals, "self")?, 2, "INVALID_MODEL")?;
    totals["sources"][0]["upstream"] = parent("orders");
    rejected(
        call(
            &server.1,
            OTHER,
            &["create", "--request", "-", "--key", "denied"],
            &totals,
        )?,
        2,
        "FORBIDDEN",
    )?;
    let original = success(create(&totals, "totals")?)?;
    let mut next = model("summary", "derived");
    next["sources"][0]["upstream"] = parent("totals");
    success(create(&next, "summary")?)?;
    let lineage = ["lineage", "totals", "1"];
    let graph = success(call(&server.1, TOKEN, &lineage, &Value::Null)?)?;
    assert_eq!(graph["upstream"][0]["upstream"], parent("orders"));
    assert_eq!(graph["upstream"][0]["table"]["name"], "sales");
    assert_eq!(
        graph["upstream"][0]["table"]["columns"],
        first["snapshot"]["queries"][0]["schema"]
    );
    rejected(
        call(&server.1, OTHER, &lineage, &Value::Null)?,
        2,
        "FORBIDDEN",
    )?;
    rejected(
        call(&server.1, OTHER, &["show", "summary", "1"], &Value::Null)?,
        2,
        "FORBIDDEN",
    )?;
    sales["expected_head"] = json!(1);
    rejected(
        call(
            &server.1,
            RAW_ONLY,
            &["check", "orders", "--request", "-"],
            &sales,
        )?,
        2,
        "FORBIDDEN",
    )?;
    let check = |body: &Value| {
        call(
            &server.1,
            TOKEN,
            &["check", "orders", "--request", "-"],
            body,
        )
    };
    sales["queries"][0]["sql"] = json!("SELECT MEASURE(revenue) AS cost FROM orders");
    let report = success(check(&sales)?)?;
    assert_eq!(report["baseline"], 1);
    assert_eq!(report["external_sql"], "unknown");
    assert_eq!(report["verdict"], "breaking");
    assert_eq!(
        report["downstream"].as_array().ok_or("downstream")?.len(),
        2
    );
    assert_eq!(report["downstream"][0]["contract_matches"], false);
    success(call(
        &server.1,
        TOKEN,
        &["save", "orders", "--request", "-", "--key", "save"],
        &sales,
    )?)?;
    rejected(check(&sales)?, 2, "CONFLICT")?;
    next["name"] = json!("other");
    next["queries"] = json!([]);
    next["sources"][0]["upstream"] = json!({"model":"orders","revision":2,"query":"report"});
    rejected(create(&next, "wrong")?, 2, "INVALID_MODEL")?;
    sales["expected_head"] = json!(2);
    sales["sources"][0]["upstream"] = parent("summary");
    rejected(check(&sales)?, 2, "INVALID_MODEL")?;
    let save = |name: &str, target: &str| {
        let mut body = model(name, "raw");
        body["expected_head"] = json!(1);
        body["sources"][0]["upstream"] = parent(target);
        call(
            &server.1,
            TOKEN,
            &["save", name, "--request", "-", "--key", name],
            &body,
        )
    };
    for name in ["alpha", "beta"] {
        success(create(&model(name, "raw"), name)?)?;
    }
    let (first, second) = std::thread::scope(|scope| {
        let worker = scope.spawn(|| save("alpha", "beta").map_err(|error| error.to_string()));
        let second = save("beta", "alpha");
        (worker.join(), second)
    });
    let first = first.map_err(|_| "thread failed")??;
    let second = second?;
    let (winner, loser) = if first.status.success() {
        (first, second)
    } else {
        (second, first)
    };
    success(winner)?;
    rejected(loser, 2, "INVALID_MODEL")?;
    drop(server);
    let server = serve(Some(&config))?;
    assert_eq!(
        success(call(&server.1, TOKEN, &lineage, &Value::Null)?)?,
        graph
    );
    assert_eq!(
        success(call(
            &server.1,
            TOKEN,
            &["show", "totals", "1"],
            &Value::Null
        )?)?,
        original
    );
    Ok(())
}
