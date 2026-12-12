use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};
use tower::ServiceExt;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const REQUEST: &str = include_str!("fixtures/request.json");
const GROUPED: &str = include_str!("fixtures/grouped.json");
const QUERY: &str = include_str!("fixtures/query.sql");
const SPLIT: [&str; 7] = [
    "--name",
    "sales_metrics",
    "--metric-view",
    "metrics.yaml",
    "--catalog",
    "catalog.json",
    "--query",
];

fn run(args: &[&str], stdin: &str) -> Result<Output, Box<dyn std::error::Error>> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_metric"))
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
        .arg("compile")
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

async fn compile_both(
    app: &Router,
    input: &str,
    status: u16,
) -> Result<(Value, Value), Box<dyn std::error::Error>> {
    let request = Request::post("/v1/compile")
        .header("content-type", "application/json")
        .body(Body::from(input.to_owned()))?;
    let response = app.clone().oneshot(request).await?;
    assert_eq!(response.status(), status);
    let api = serde_json::from_slice(&to_bytes(response.into_body(), 256 * 1024).await?)?;

    let output = run(&["--request", "-"], input)?;
    let cli = if status == 200 {
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(output.stderr.is_empty());
        serde_json::from_slice(&output.stdout)?
    } else {
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        serde_json::from_slice(&output.stderr)?
    };
    Ok((api, cli))
}

#[tokio::test]
async fn api_and_cli_share_compile_contract() -> TestResult {
    let app = metric_api::app()?;
    let (api, cli) = compile_both(&app, GROUPED, 200).await?;
    let expected = json!([
        {"name":"orders","type":"int64","nullable":false},
        {"name":"area","type":"utf8","nullable":true},
        {"name":"total","type":"int64","nullable":true}
    ]);
    for result in [&api, &cli] {
        assert_eq!(result["output_schema"], expected);
        assert_eq!(
            result["semantic_profile"],
            metric_compiler::contract::SEMANTIC_PROFILE
        );
        assert_eq!(result["capability_set"], "semantic_compile_v1");
        assert_eq!(result["diagnostics"], json!([]));
        assert_eq!(
            result["logical_plan"]["format"],
            "datafusion_logical_plan_text"
        );
        assert!(
            result["logical_plan"]["text"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
        );
    }

    let mut hidden: Value = serde_json::from_str(GROUPED)?;
    hidden["query"] = json!("SELECT amount FROM sales_metrics");
    let mut unsupported: Value = serde_json::from_str(GROUPED)?;
    unsupported["catalog"]["tables"][0]["columns"][1]["type"] = json!("decimal");
    for (body, status, code, stage, path) in [
        ("{".to_owned(), 400, "INVALID_REQUEST", "request", ""),
        (
            hidden.to_string(),
            422,
            "UNKNOWN_FIELD",
            "query_bind",
            "/query",
        ),
        (
            unsupported.to_string(),
            422,
            "UNSUPPORTED_TYPE",
            "catalog",
            "/catalog/tables/0/columns/1/type",
        ),
    ] {
        let (api, cli) = compile_both(&app, &body, status).await?;
        for result in [&api, &cli] {
            assert_eq!(result["error"]["code"], code);
            assert_eq!(result["error"]["stage"], stage);
            assert_eq!(result["error"]["path"], path);
        }
    }
    Ok(())
}

#[test]
fn compiles_offline_from_files_and_stdin() -> TestResult {
    for (args, input) in [
        (vec!["--request", "request.json"], ""),
        (vec!["--request", "-"], REQUEST),
        ([&SPLIT[..], &["query.sql"]].concat(), ""),
        ([&SPLIT[..], &["-"]].concat(), QUERY),
    ] {
        let output = run(&args, input)?;
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(output.stderr.is_empty());
        let result: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(
            result["output_schema"],
            json!([{"name":"total","type":"int64","nullable":true}])
        );
        assert_eq!(result["capability_set"], "semantic_compile_v1");
        assert_eq!(result["diagnostics"], json!([]));
        assert_eq!(
            result["logical_plan"]["format"],
            "datafusion_logical_plan_text"
        );
    }
    Ok(())
}

#[test]
fn rejects_bad_inputs_on_stderr() -> TestResult {
    let mut padded = REQUEST.to_owned();
    padded.push_str(&" ".repeat(256 * 1024 - padded.len()));
    assert!(run(&["--request", "-"], &padded)?.status.success());
    padded.push(' ');
    let split = [&SPLIT[..], &["-"]].concat();
    let mut bad_catalog = split.clone();
    bad_catalog[5] = "metrics.yaml";
    for (args, input, code, stage, path) in [
        (
            &["--request", "missing.json"][..],
            "",
            "INPUT_IO_ERROR",
            "request",
            "",
        ),
        (&["--request", "-"], "{", "INVALID_REQUEST", "request", ""),
        (&bad_catalog, "", "INVALID_REQUEST", "request", "/catalog"),
        (
            &split,
            &" ".repeat(256 * 1024),
            "RESOURCE_LIMIT",
            "request",
            "",
        ),
        (
            &["--request", "-"],
            padded.as_str(),
            "RESOURCE_LIMIT",
            "request",
            "",
        ),
        (
            &split,
            "SELECT amount FROM sales_metrics",
            "UNKNOWN_FIELD",
            "query_bind",
            "/query",
        ),
        (
            &split,
            &"x".repeat(16385),
            "RESOURCE_LIMIT",
            "request",
            "/query",
        ),
    ] {
        let output = run(args, input)?;
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let result: Value = serde_json::from_slice(&output.stderr)?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], stage);
        assert_eq!(result["error"]["path"], path);
    }
    Ok(())
}

#[test]
fn requires_one_complete_input_mode() -> TestResult {
    for args in [
        vec![],
        vec!["--name", "metrics"],
        vec!["--query", "-"],
        vec!["--request", "-", "--name", "metrics"],
        [&SPLIT[..], &["-", "--request", "request.json"]].concat(),
    ] {
        let output = run(&args, "")?;
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr)?.contains("Usage: metric compile"));
    }
    Ok(())
}
