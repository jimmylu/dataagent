//! `metric assess` 经真实 `metric-server` 的应答与退出码。
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use tower::ServiceExt;

mod support;
type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const DEFINITION: &str = "version: 0.1\nsource: sales\ndimensions:\n  - name: area\n    expr: region\nmeasures:\n  - name: revenue\n    expr: SUM(amount)\n";
const OSSIE: &str = "version: 0.2.0.dev0\nname: shop\ndatasets:\n  - name: orders\n    source: main.shop.orders\n    fields:\n      - name: amount\n        expression:\n          dialects:\n            - dialect: ANSI_SQL\n              expression: amount\nmetrics:\n  - name: revenue\n    expression:\n      dialects:\n        - dialect: ANSI_SQL\n          expression: SUM(orders.amount)\n";

fn catalog() -> Value {
    json!({"tables":[{"name":"sales","columns":[
        {"name":"region","type":"utf8","nullable":true},
        {"name":"amount","type":"decimal(12,2)","nullable":true}
    ]}]})
}

struct InputDirectory(PathBuf);

impl Drop for InputDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(address: &str, directory: &Path, args: &[&str], stdin: &str) -> TestResult<Output> {
    let mut child = support::metric()
        .env("METRIC_CATALOG_ADDR", address)
        .current_dir(directory)
        .arg("assess")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("缺少stdin")?
        .write_all(stdin.as_bytes())?;
    Ok(child.wait_with_output()?)
}

/// 成功时标准错误为空、退出码 0；失败时标准输出为空、退出码如给定。
fn output(output: Output, code: i32) -> TestResult<Value> {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    if code == 0 {
        assert!(output.stderr.is_empty(), "{output:?}");
        Ok(serde_json::from_slice(&output.stdout)?)
    } else {
        assert!(output.stdout.is_empty(), "{output:?}");
        Ok(serde_json::from_slice(&output.stderr)?)
    }
}

async fn http(app: &Router, body: &Value, status: u16) -> TestResult<Value> {
    let request = Request::post("/v1/interop/assess")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))?;
    let response = app.clone().oneshot(request).await?;
    assert_eq!(response.status(), status);
    Ok(serde_json::from_slice(
        &to_bytes(response.into_body(), 512 * 1024).await?,
    )?)
}

/// H6207：两种输入方式得到与 HTTP 相同的应答；`rejected` 退出 0；输入错误退出 2
/// 且标准输出为空。
#[tokio::test]
async fn assess_command() -> TestResult {
    let app = metric_api::app()?;
    let server = support::Server::start(&mut support::server_command())?;
    let address = server.1.clone();
    let address = address.as_str();
    let path = std::env::temp_dir().join(format!("metric-assess-{}", std::process::id()));
    fs::create_dir(&path)?;
    let directory = InputDirectory(path);
    let home = directory.0.as_path();
    fs::write(home.join("catalog.json"), catalog().to_string())?;

    let divided = DEFINITION.replace("SUM(amount)", "SUM(amount) / COUNT(*)");
    let cases = [
        ("unity_metric_view", DEFINITION, true, 200, "equivalent"),
        ("unity_metric_view", divided.as_str(), true, 200, "rejected"),
        ("unity_metric_view", DEFINITION, false, 200, "unverified"),
        ("ossie", OSSIE, false, 200, "unverified"),
        (
            "ossie",
            "{\"name\": \"m\", \"datasets\": []}",
            true,
            200,
            "rejected",
        ),
        ("unity_metric_view", "a: 1\na: 2\n", true, 422, ""),
        ("ossie", "- a\n", false, 422, ""),
    ];
    for (format, document, with_catalog, status, verdict) in cases {
        let mut body = json!({"format":format,"document":document});
        if with_catalog {
            body["catalog"] = catalog();
        }
        let api = http(&app, &body, status).await?;
        let code = if status == 200 { 0 } else { 2 };
        if status == 200 {
            assert_eq!(api["verdict"], verdict, "{api}");
        } else {
            assert_eq!(api["error"]["code"], "INVALID_DEFINITION", "{api}");
            assert_eq!(api["error"]["path"], "/document", "{api}");
        }
        fs::write(home.join("request.json"), body.to_string())?;
        fs::write(home.join("document.yaml"), document)?;
        let mut split = vec!["--format", format, "--document", "document.yaml"];
        let mut piped = vec!["--format", format, "--document", "-"];
        if with_catalog {
            split.extend(["--catalog", "catalog.json"]);
            piped.extend(["--catalog", "catalog.json"]);
        }
        let text = body.to_string();
        for (args, stdin) in [
            (vec!["--request", "-"], text.as_str()),
            (vec!["--request", "request.json"], ""),
            (split, ""),
            (piped, document),
        ] {
            let cli = output(run(address, home, &args, stdin)?, code)?;
            assert_eq!(cli, api, "{args:?}");
        }
    }

    // 输入错误：不发请求，退出码 2，标准输出为空。
    fs::write(home.join("broken.json"), "{")?;
    fs::write(home.join("binary.yaml"), [0xff, 0xfe])?;
    fs::write(home.join("long.yaml"), "x".repeat(256 * 1024 + 1))?;
    fs::write(home.join("document.yaml"), DEFINITION)?;
    let unity = ["--format", "unity_metric_view"];
    for (args, code, path) in [
        (vec!["--document", "document.yaml"], "INVALID_ARGUMENTS", ""),
        (
            vec!["--format", "unity_metric_view"],
            "INVALID_ARGUMENTS",
            "",
        ),
        (
            vec!["--format", "lookml", "--document", "document.yaml"],
            "INVALID_ARGUMENTS",
            "",
        ),
        (
            vec![
                "--format",
                "unity-metric-view",
                "--document",
                "document.yaml",
            ],
            "INVALID_ARGUMENTS",
            "",
        ),
        (
            vec!["--request", "request.json", "--document", "document.yaml"],
            "INVALID_ARGUMENTS",
            "",
        ),
        (
            vec!["--request", "request.json", "--format", "ossie"],
            "INVALID_ARGUMENTS",
            "",
        ),
        (
            vec!["--request", "request.json", "--catalog", "catalog.json"],
            "INVALID_ARGUMENTS",
            "",
        ),
        (vec!["--catalog", "catalog.json"], "INVALID_ARGUMENTS", ""),
        (vec![], "INVALID_ARGUMENTS", ""),
        (vec!["--request", "missing.json"], "INPUT_IO_ERROR", ""),
        (
            [&unity[..], &["--document", "missing.yaml"]].concat(),
            "INPUT_IO_ERROR",
            "",
        ),
        (
            [&unity[..], &["--document", "binary.yaml"]].concat(),
            "INPUT_IO_ERROR",
            "",
        ),
        (
            [
                &unity[..],
                &["--document", "document.yaml", "--catalog", "missing.json"],
            ]
            .concat(),
            "INPUT_IO_ERROR",
            "",
        ),
        (
            [
                &unity[..],
                &["--document", "document.yaml", "--catalog", "broken.json"],
            ]
            .concat(),
            "INVALID_REQUEST",
            "/catalog",
        ),
        (
            [&unity[..], &["--document", "long.yaml"]].concat(),
            "RESOURCE_LIMIT",
            "",
        ),
        (vec!["--request", "long.yaml"], "RESOURCE_LIMIT", ""),
    ] {
        let value = output(run(address, home, &args, "")?, 2)?;
        assert_eq!(
            value,
            json!({"error":{"code":code,"stage":"request","path":path}}),
            "{args:?}"
        );
    }
    // 服务拒绝的请求体（形状不符）同样退出 2，错误来自服务。
    let value = output(
        run(address, home, &["--request", "-"], "{\"format\":\"ossie\"}")?,
        2,
    )?;
    assert_eq!(value["error"]["code"], "INVALID_REQUEST");
    assert_eq!(value["error"]["stage"], "request");
    // 服务不可达：退出码 1。
    drop(server);
    let value = output(run(address, home, &["--request", "request.json"], "")?, 1)?;
    assert_eq!(value, json!({"error":{"code":"SERVICE_UNAVAILABLE"}}));
    Ok(())
}
