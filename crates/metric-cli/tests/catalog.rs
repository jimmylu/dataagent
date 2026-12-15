use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Output, Stdio};

use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const OTHER: &str = "1123456789abcdef0123456789abcdef";

fn metric() -> Command {
    Command::new(env!("CARGO_BIN_EXE_metric"))
}

struct Server(Child, String);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn serve(config: Option<&Value>) -> TestResult<Server> {
    let mut command = metric();
    command.args(["serve", "--bind", "127.0.0.1:0"]);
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

fn call(address: &str, token: &str, args: &[&str], body: &Value) -> TestResult<Output> {
    let mut child = metric()
        .arg("model")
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
            "postgres",
            "-v",
            "ON_ERROR_STOP=1",
            "-c",
            script,
        ])
        .output()?;
    assert!(result.status.success(), "{result:?}");
    Ok(())
}

#[test]
#[ignore = "requires local initdb, pg_ctl, psql and a non-root account"]
fn postgres_revisions() -> TestResult {
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let port_text = port.to_string();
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
    assert!(start.status.success(), "{start:?}");
    let run = |script: &str| sql(&cluster, &port_text, script);
    run(&std::fs::read_to_string("../metric-catalog/schema.sql")?)?;
    run(
        "CREATE ROLE catalog_test LOGIN PASSWORD 'temporary'; GRANT USAGE ON SCHEMA metric TO catalog_test; GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test",
    )?;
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
