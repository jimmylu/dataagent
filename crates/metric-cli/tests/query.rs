use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use mysql::Opts;
use mysql::prelude::Queryable;
use serde_json::{Value, json};
use uuid::Uuid;

#[path = "../../test-support/doris.rs"]
mod cluster;
#[path = "query/http.rs"]
mod http;
mod support;
use support::{Server, server_command};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const ITEMS: &str = include_str!("../../metric-doris/src/items.json");
const STDIN: [&str; 4] = ["--source", "local", "--request", "-"];

fn config(port: u16) -> Value {
    json!({
        "port":port,"table":"sales_detail","grain":true,
        "columns":{"bucket":true,"price":true,"quantity":true,"cost":true,"buyer":true,"amount":true},
        "max_rows":10,"max_bytes":1024,"timeout_secs":15
    })
}

fn command() -> Command {
    let mut command = support::metric();
    command
        .env_remove("METRIC_CATALOG_ADDR")
        .env_remove("METRIC_QUERY_TOKEN")
        .env_remove("METRIC_DORIS_CONFIG")
        .env_remove("METRIC_DORIS_PASSWORD");
    command
}

impl Server {
    fn query(&self) -> Command {
        let mut command = command();
        command
            .arg("query")
            .env("METRIC_CATALOG_ADDR", &self.1)
            .env("METRIC_QUERY_TOKEN", http::TOKEN);
        command
    }
}

fn rejects_configuration(source: Option<&Value>) -> TestResult {
    let mut command = server_command();
    command
        .arg("--enable-query")
        .env("METRIC_QUERY_TOKEN", http::TOKEN)
        .env("METRIC_DORIS_PASSWORD", "secret")
        .env_remove("METRIC_DORIS_CONFIG");
    if let Some(source) = source {
        command.env("METRIC_DORIS_CONFIG", source.to_string());
    }
    let output = command.output()?;
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8(output.stderr)?;
    assert!(
        message.contains("Configuration") && !message.contains("secret"),
        "{message}"
    );
    Ok(())
}

fn run(command: &mut Command, input: &str) -> TestResult<Output> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("missing stdin")?
        .write_all(input.as_bytes())?;
    Ok(child.wait_with_output()?)
}

fn identifier(body: &Value) -> TestResult<Uuid> {
    let id = Uuid::parse_str(body["query_id"].as_str().ok_or("missing query_id")?)?;
    assert_eq!(id.get_version_num(), 4);
    Ok(id)
}

fn failure(output: Output, status: i32, code: &str, stage: &str) -> TestResult<Uuid> {
    assert_eq!(output.status.code(), Some(status));
    assert!(output.stdout.is_empty());
    let body: Value = serde_json::from_slice(&output.stderr)?;
    let id = identifier(&body)?;
    assert_eq!(
        body,
        json!({"query_id":id.to_string(),"error":{"code":code,"stage":stage}})
    );
    Ok(id)
}

#[test]
fn restricts_query_inputs() -> TestResult {
    for args in [
        vec!["--request", "-"],
        vec!["--source", "local", "--request", "-", "--password=hidden"],
        vec!["--source", "local", "--request", "-", "--host", "hidden"],
        vec!["--source", "local", "--request", "-", "--query", "-"],
    ] {
        failure(
            command().arg("query").args(args).output()?,
            2,
            "INVALID_ARGUMENTS",
            "request",
        )?;
    }
    let server = http::serve(&config(1), "secret", true)?;
    let mut command_query = server.query();
    command_query.args(STDIN);
    let mut injected: Value = serde_json::from_str(ITEMS)?;
    injected["target"] = json!("hidden");
    failure(
        run(&mut command_query, &injected.to_string())?,
        2,
        "INVALID_REQUEST",
        "request",
    )?;
    failure(
        run(&mut command_query, &"x".repeat(262145))?,
        2,
        "RESOURCE_LIMIT",
        "request",
    )?;
    let output = run(
        command()
            .env("METRIC_CATALOG_ADDR", &server.1)
            .env("METRIC_DORIS_CONFIG", "bad")
            .args(["compile", "--request", "-"]),
        ITEMS,
    )?;
    assert!(output.status.success());
    let compiled: Value = serde_json::from_slice(&output.stdout)?;
    assert!(compiled.get("logical_plan").is_some() && compiled.get("rows").is_none());
    Ok(())
}

#[test]
fn classifies_query_errors() -> TestResult {
    rejects_configuration(None)?;
    let output = run(command().arg("query").args(STDIN), ITEMS)?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let body: Value = serde_json::from_slice(&output.stderr)?;
    let absent = identifier(&body)?;
    assert_eq!(body["error"], json!({"code":"SERVICE_UNAVAILABLE"}));
    let unknown = failure(
        run(
            command().args(["query", "--source", "hidden", "--request", "-"]),
            ITEMS,
        )?,
        2,
        "UNKNOWN_SOURCE",
        "source",
    )?;
    assert_ne!(absent, unknown);
    let socket = std::net::TcpListener::bind("127.0.0.1:0")?;
    let source = config(socket.local_addr()?.port());
    let mut invalid = source.clone();
    invalid["host"] = json!("hidden");
    rejects_configuration(Some(&invalid))?;
    for (key, value, status, code, stage) in [
        ("grain", Value::Null, 2, "MISSING_SOURCE_FACT", "policy"),
        ("grain", json!(false), 2, "DATA_LOSS", "policy"),
    ] {
        let mut invalid = source.clone();
        invalid[key] = value;
        failure(
            run(
                http::serve(&invalid, "secret", true)?.query().args(STDIN),
                ITEMS,
            )?,
            status,
            code,
            stage,
        )?;
    }
    let server = http::serve(&source, "secret", true)?;
    let mut cmd = server.query();
    cmd.args(STDIN);
    failure(
        run(&mut cmd, &ITEMS.replace("cost >= 0", "cost >= 1"))?,
        2,
        "UNVERIFIED_COMBINATION",
        "policy",
    )?;
    failure(
        run(&mut cmd, &ITEMS.replace("weighted_price) AS", "hidden) AS"))?,
        2,
        "INVALID_REQUEST",
        "compile",
    )?;
    socket.set_nonblocking(true)?;
    assert!(
        matches!(socket.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
    drop(socket);
    failure(run(&mut cmd, ITEMS)?, 1, "CONNECTION_FAILED", "execute")?;
    Ok(())
}

struct Directory(PathBuf);

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn success(output: Output, schema: &Value, rows: &Value) -> TestResult<Uuid> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let body: Value = serde_json::from_slice(&output.stdout)?;
    let id = identifier(&body)?;
    assert_eq!(
        body,
        json!({"query_id":id.to_string(),"schema":schema,"rows":rows})
    );
    println!("{body}");
    Ok(id)
}

#[test]
#[ignore = "requires Docker and the local Doris 4.1.3 image"]
fn queries_local_doris() -> TestResult {
    let (_container, options, mut admin) = cluster::start("doris-4.1.3-rc02-7126cf65d96")?;
    let source = config(Opts::from(options).get_tcp_port());
    admin.query_drop("CREATE DATABASE readonly_lab")?;
    admin.query_drop("USE readonly_lab")?;
    cluster::load_table(&mut admin, "sales_detail", cluster::items()?)?;
    let password = Uuid::new_v4().to_string();
    admin.query_drop(format!(
        "CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{password}'"
    ))?;
    admin.query_drop("GRANT SELECT_PRIV ON readonly_lab.sales_detail TO 'metric_reader'@'%'")?;
    let path = std::env::temp_dir().join(format!("metric-query-{}", Uuid::new_v4()));
    fs::create_dir(&path)?;
    let directory = Directory(path);
    let mut request: Value = serde_json::from_str(ITEMS)?;
    let sql = request["query"].as_str().ok_or("query")?.to_owned();
    fs::write(directory.0.join("items.json"), ITEMS)?;
    fs::write(
        directory.0.join("items.yaml"),
        request["metric_view"]["definition"]
            .as_str()
            .ok_or("definition")?,
    )?;
    fs::write(
        directory.0.join("catalog.json"),
        request["catalog"].to_string(),
    )?;
    fs::write(directory.0.join("query.sql"), &sql)?;
    let schema = json!([
        {"name":"price","type":"decimal(23,4)","nullable":true},
        {"name":"total","type":"decimal(22,3)","nullable":true},
        {"name":"buyers","type":"int64","nullable":false}
    ]);
    let rows = json!([["8.5000", "2.006", "2"]]);
    let mut ids = std::collections::HashSet::new();
    let mut named = source.clone();
    named["host"] = json!("localhost");
    let server = Server::start(
        server_command()
            .args(["--enable-query", "--allow-private-databases"])
            .env("METRIC_DORIS_CONFIG", named.to_string())
            .env("METRIC_DORIS_PASSWORD", &password)
            .env("METRIC_QUERY_TOKEN", http::TOKEN),
    )?;
    for (args, input) in [
        (vec!["--request", "items.json"], ""),
        (vec!["--request", "-"], ITEMS),
        (
            vec![
                "--name",
                "sales_metrics",
                "--metric-view",
                "items.yaml",
                "--catalog",
                "catalog.json",
                "--query",
                "query.sql",
            ],
            "",
        ),
        (
            vec![
                "--name",
                "sales_metrics",
                "--metric-view",
                "items.yaml",
                "--catalog",
                "catalog.json",
                "--query",
                "-",
            ],
            sql.as_str(),
        ),
    ] {
        let mut cmd = server.query();
        cmd.current_dir(&directory.0)
            .args(["--source", "local"])
            .args(args);
        assert!(ids.insert(success(run(&mut cmd, input)?, &schema, &rows)?));
    }
    request["query"] = json!(format!("{sql} WHERE category > 100"));
    let mut cmd = server.query();
    cmd.args(STDIN);
    success(
        run(&mut cmd, &request.to_string())?,
        &schema,
        &json!([[null, null, "0"]]),
    )?;
    request["query"] = json!(
        "SELECT category, MEASURE(weighted_price) AS price FROM sales_metrics GROUP BY category ORDER BY category"
    );
    for (key, code) in [("max_rows", "ROW_LIMIT"), ("max_bytes", "BYTE_LIMIT")] {
        let mut limited = source.clone();
        limited[key] = json!(1);
        failure(
            run(
                http::serve(&limited, &password, true)?.query().args(STDIN),
                &request.to_string(),
            )?,
            1,
            code,
            "execute",
        )?;
    }
    success(
        run(&mut cmd, &request.to_string())?,
        &json!([{"name":"category","type":"int64","nullable":true},schema[0]]),
        &json!([["1", "16.6667"], ["2", "5.0000"], [null, null]]),
    )?;
    Ok(())
}
