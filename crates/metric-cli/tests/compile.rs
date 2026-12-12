use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const REQUEST: &str = include_str!("fixtures/request.json");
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
