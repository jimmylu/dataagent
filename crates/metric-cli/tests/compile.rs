use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use metric_compiler::contract::{CompileRequest, SEMANTIC_PROFILE};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use tower::ServiceExt;

mod support;
type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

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

fn run(args: &[&str], stdin: &str) -> TestResult<Output> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    run_in(&fixtures, args, stdin)
}

fn run_in(directory: &Path, args: &[&str], stdin: &str) -> TestResult<Output> {
    thread_local! {
        static SERVICE: TestResult<support::Server> = support::Server::start(&mut support::server_command());
    }
    let address = SERVICE.with(|result| {
        result
            .as_ref()
            .map(|server| server.1.clone())
            .map_err(ToString::to_string)
    })?;
    let mut child = support::metric()
        .env("METRIC_CATALOG_ADDR", address)
        .current_dir(directory)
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

fn cli_json(output: Output, status: u16) -> TestResult<Value> {
    if status == 200 {
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert!(output.stderr.is_empty());
        Ok(serde_json::from_slice(&output.stdout)?)
    } else {
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        Ok(serde_json::from_slice(&output.stderr)?)
    }
}

async fn compile_both(app: &Router, input: &str, status: u16) -> TestResult<(Value, Value)> {
    let request = Request::post("/v1/compile")
        .header("content-type", "application/json")
        .body(Body::from(input.to_owned()))?;
    let response = app.clone().oneshot(request).await?;
    assert_eq!(response.status(), status);
    let api = serde_json::from_slice(&to_bytes(response.into_body(), 256 * 1024).await?)?;

    let cli = cli_json(run(&["--request", "-"], input)?, status)?;
    Ok((api, cli))
}

struct InputDirectory(PathBuf);

impl Drop for InputDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

async fn compile_sql_source(
    app: &Router,
    request: &CompileRequest,
    status: u16,
) -> TestResult<Value> {
    let input = serde_json::to_string(request)?;
    let (api, cli) = compile_both(app, &input, status).await?;
    assert_eq!(api, cli, "--request -");

    let path = std::env::temp_dir().join(format!(
        "metric-sql-source-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir(&path)?;
    let directory = InputDirectory(path);
    fs::write(directory.0.join("request.json"), input)?;
    fs::write(
        directory.0.join("metrics.yaml"),
        &request.metric_view.definition,
    )?;
    fs::write(
        directory.0.join("catalog.json"),
        serde_json::to_vec(&request.catalog)?,
    )?;
    fs::write(directory.0.join("query.sql"), &request.query)?;
    let mut split = SPLIT;
    split[1] = &request.metric_view.name;
    for (args, stdin) in [
        (vec!["--request", "request.json"], ""),
        ([&split[..], &["query.sql"]].concat(), ""),
        ([&split[..], &["-"]].concat(), request.query.as_str()),
    ] {
        let output = run_in(&directory.0, &args, stdin)?;
        assert_eq!(api, cli_json(output, status)?, "{args:?}");
    }
    Ok(api)
}

#[tokio::test]
async fn closing_sum_compile_contract() -> TestResult {
    let app = metric_api::app()?;
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-doris/src/models/inventory_snapshots.json"
    ))?;
    let result = compile_sql_source(&app, &request, 200).await?;
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"region","type":"int64","nullable":true},
            {"name":"units","type":"int64","nullable":true},
            {"name":"amount","type":"decimal(22,2)","nullable":true}
        ])
    );
    let original = request.query.clone();
    let call = "CLOSING_SUM(stock, warehouse, snapshot_day)";
    request.query = original.replace(call, "CLOSING_SUM(inventory_metrics.stock, inventory_metrics.warehouse, inventory_metrics.snapshot_day)");
    compile_sql_source(&app, &request, 200).await?;
    for (from, to, code) in [
        (call, "CLOSING_SUM(stock, warehouse)", "INVALID_MEASURE"),
        (call, "CLOSING_SUM(stock, warehouse, 1)", "INVALID_MEASURE"),
        (
            call,
            "CLOSING_SUM(mean_balance, warehouse, snapshot_day)",
            "INVALID_QUERY",
        ),
        (
            call,
            "CLOSING_SUM(locations, warehouse, snapshot_day)",
            "INVALID_QUERY",
        ),
        (call, "MEASURE(stock)", "INVALID_QUERY"),
        (
            "warehouse, snapshot_day",
            "region, snapshot_day",
            "INVALID_QUERY",
        ),
        (
            "warehouse, snapshot_day",
            "warehouse, warehouse",
            "INVALID_QUERY",
        ),
        (" AS units", "", "INVALID_QUERY"),
        (
            "ORDER BY",
            "HAVING MEASURE(stock) > 1 ORDER BY",
            "INVALID_QUERY",
        ),
    ] {
        request.query = original.replace(from, to);
        let result = compile_sql_source(&app, &request, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "query_bind");
        assert_eq!(result["error"]["path"], "/query");
    }
    Ok(())
}

#[tokio::test]
async fn fixed_grain_compile_contract() -> TestResult {
    let app = metric_api::app()?;
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-doris/src/models/store_lines.json"
    ))?;
    let result = compile_sql_source(&app, &request, 200).await?;
    assert_eq!(result["output_schema"][3]["type"], "decimal(22,2)");
    assert_eq!(
        result["output_schema"][4],
        json!({"name":"fraction","type":"decimal(38,6)","nullable":true})
    );
    assert_eq!(result["output_schema"][5]["type"], "decimal(26,6)");
    assert_eq!(
        result["output_schema"][6],
        json!({"name":"regional_buyers","type":"int64","nullable":false})
    );
    let original = request.query.clone();
    request.query = original.replace(
        "SHARE(gmv, region)",
        "SHARE(line_metrics.gmv, line_metrics.region)",
    );
    compile_sql_source(&app, &request, 200).await?;
    for (from, to, code) in [
        ("FIXED(gmv, region)", "FIXED(gmv)", "INVALID_MEASURE"),
        ("SHARE(gmv, region)", "SHARE(gmv, 1)", "INVALID_MEASURE"),
        (
            "SHARE(gmv, region)",
            "SHARE(weighted_price, region)",
            "INVALID_QUERY",
        ),
        (
            "SHARE(gmv, region)",
            "SHARE(buyers, region)",
            "INVALID_QUERY",
        ),
        (
            "SHARE(gmv, region)",
            "SHARE(gmv, store_id)",
            "INVALID_QUERY",
        ),
        (" AS fraction", "", "INVALID_QUERY"),
        ("MEASURE(gmv)", "YTD(gmv)", "INVALID_QUERY"),
        (
            "ORDER BY",
            "HAVING MEASURE(gmv) > 0 ORDER BY",
            "INVALID_QUERY",
        ),
        ("region, store_id", "store_id", "INVALID_QUERY"),
        ("region, store_id", "region", "INVALID_QUERY"),
    ] {
        request.query = original.replace(from, to);
        let result = compile_sql_source(&app, &request, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "query_bind");
        assert_eq!(result["error"]["path"], "/query");
    }
    Ok(())
}

#[tokio::test]
async fn ranking_compile_contract() -> TestResult {
    let app = metric_api::app()?;
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-doris/src/models/store_sales.json"
    ))?;
    let result = compile_sql_source(&app, &request, 200).await?;
    assert_eq!(
        result["output_schema"][3],
        json!({"name":"place","type":"int64","nullable":false})
    );
    let original = request.query.clone();
    for (from, to, code) in [
        ("RANK()", "RANK(1)", "INVALID_QUERY"),
        (" AS place", "", "INVALID_QUERY"),
        ("place <= 2", "sales <= 2", "INVALID_QUERY"),
        ("place <= 2", "place <= 0", "INVALID_QUERY"),
        ("place <= 2", "place <= 10001", "INVALID_QUERY"),
        ("MEASURE(gmv) DESC", "MEASURE(1) DESC", "INVALID_MEASURE"),
        (
            "PARTITION BY region",
            "PARTITION BY MEASURE(gmv)",
            "INVALID_MEASURE",
        ),
        ("MEASURE(gmv) DESC", "store_id DESC", "INVALID_QUERY"),
        (
            "MEASURE(gmv) AS sales",
            "MTD(gmv) AS sales",
            "INVALID_QUERY",
        ),
        ("NULLS LAST)", "NULLS LAST, store_id)", "INVALID_QUERY"),
        (
            "NULLS LAST)",
            "NULLS LAST ROWS CURRENT ROW)",
            "INVALID_QUERY",
        ),
    ] {
        request.query = original.replace(from, to);
        let result = compile_sql_source(&app, &request, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "query_bind");
        assert_eq!(result["error"]["path"], "/query");
    }
    Ok(())
}

#[tokio::test]
async fn rolling_compile_contract() -> TestResult {
    let app = metric_api::app()?;
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-doris/src/models/rolling_events.json"
    ))?;
    let result = compile_sql_source(&app, &request, 200).await?;
    assert_eq!(result["output_schema"][2]["type"], "decimal(22,2)");
    assert_eq!(result["output_schema"][4]["nullable"], false);
    let original = request.query.clone();
    for (from, to, code) in [
        ("ROLLING_7D(gmv)", "ROLLING_7D(1)", "INVALID_MEASURE"),
        ("ROLLING_7D(gmv)", "MTD(gmv)", "INVALID_QUERY"),
        ("ROLLING_7D(gmv)", "YEAR_AGO(gmv)", "INVALID_QUERY"),
        ("2024-03-13", "2024-03-09", "INVALID_QUERY"),
        ("2024-03-09", "0001-01-01", "INVALID_QUERY"),
        (" AS sales_7d", "", "INVALID_QUERY"),
        (" AND business_day < DATE '2024-03-13'", "", "INVALID_QUERY"),
        (
            "GROUP BY business_day",
            "GROUP BY business_day HAVING MEASURE(gmv) > 0",
            "INVALID_QUERY",
        ),
    ] {
        request.query = original.replace(from, to);
        let result = compile_sql_source(&app, &request, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "query_bind");
        assert_eq!(result["error"]["path"], "/query");
    }
    request.query = original;
    request.metric_view.definition = request
        .metric_view
        .definition
        .replace("COUNT(DISTINCT user_id)", "COUNT(user_id)");
    let result = compile_sql_source(&app, &request, 422).await?;
    assert_eq!(result["error"]["code"], "INVALID_QUERY");
    Ok(())
}

#[tokio::test]
async fn to_date_compile_contract() -> TestResult {
    let app = metric_api::app()?;
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-doris/src/models/activity_events.json"
    ))?;
    let result = compile_sql_source(&app, &request, 200).await?;
    assert_eq!(result["output_schema"][5]["type"], "decimal(23,4)");
    let original = request.query.clone();
    for (from, to, code) in [
        ("MTD(gmv)", "MTD(1)", "INVALID_MEASURE"),
        ("MTD(gmv)", "YEAR_AGO(gmv)", "INVALID_QUERY"),
        ("2024-03-04", "2024-01-01", "INVALID_QUERY"),
        (
            "GROUP BY business_day",
            "GROUP BY business_day HAVING MEASURE(gmv) > 0",
            "INVALID_QUERY",
        ),
        ("MTD(gmv) AS month_gmv", "MTD(gmv)", "INVALID_QUERY"),
    ] {
        request.query = original.replace(from, to);
        let result = compile_sql_source(&app, &request, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "query_bind");
        assert_eq!(result["error"]["path"], "/query");
    }
    request.query = original;
    request.metric_view.definition = request
        .metric_view
        .definition
        .replace("SUM(amount)", "COUNT(*)");
    let result = compile_sql_source(&app, &request, 422).await?;
    assert_eq!(result["error"]["code"], "INVALID_QUERY");
    Ok(())
}

#[tokio::test]
async fn period_compile_contract() -> TestResult {
    let app = metric_api::app()?;
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../metric-doris/src/models/period_sales.json"
    ))?;
    let result = compile_sql_source(&app, &request, 200).await?;
    assert_eq!(result["output_schema"][5]["type"], "decimal(38,6)");
    let original = request.query.clone();
    for (from, to, code) in [
        ("business_day", "business_month", "INVALID_QUERY"),
        ("2024-03-05", "2024-02-27", "INVALID_QUERY"),
        ("2024-02-28", "0001-02-28", "INVALID_QUERY"),
        (
            "PREVIOUS_PERIOD(gmv)",
            "PREVIOUS_PERIOD(1)",
            "INVALID_MEASURE",
        ),
        (
            "GROUP BY business_day",
            "GROUP BY business_day HAVING MEASURE(gmv) > 0",
            "INVALID_QUERY",
        ),
    ] {
        request.query = original.replace(from, to);
        let result = compile_sql_source(&app, &request, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "query_bind");
        assert_eq!(result["error"]["path"], "/query");
    }
    request.query = original;
    request.metric_view.definition = request
        .metric_view
        .definition
        .replace("SUM(amount)", "COUNT(*)");
    let result = compile_sql_source(&app, &request, 422).await?;
    assert_eq!(result["error"]["code"], "INVALID_QUERY");
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_sql_source_contract() -> TestResult {
    let app = metric_api::app()?;
    let fixture = || CompileRequest::from_json(include_bytes!("fixtures/sql_source.json"));
    let result = compile_sql_source(&app, &fixture()?, 200).await?;
    assert_eq!(result["semantic_profile"], SEMANTIC_PROFILE);
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(result["diagnostics"], json!([]));
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"region","type":"utf8","nullable":true},
            {"name":"total","type":"int64","nullable":true},
            {"name":"orders","type":"int64","nullable":false},
            {"name":"priced","type":"int64","nullable":false}
        ])
    );
    let plan = &result["logical_plan"];
    assert_eq!(plan["format"], "datafusion_logical_plan_text");
    let text = plan["text"].as_str().ok_or("缺少逻辑计划文本")?;
    for marker in ["Left Join", "sales", "customers"] {
        assert!(text.contains(marker), "{text}");
    }

    let mut missing = fixture()?;
    missing
        .catalog
        .tables
        .retain(|table| table.name != "customers");
    let mut duplicate = fixture()?;
    duplicate.metric_view.definition = duplicate
        .metric_view
        .definition
        .replace("s.amount AS net", "s.amount AS net, s.amount AS net");
    for (request, code) in [
        (missing, "UNKNOWN_RELATION"),
        (duplicate, "INVALID_DEFINITION"),
    ] {
        let result = compile_sql_source(&app, &request, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "definition");
        assert_eq!(result["error"]["path"], "/metric_view/definition/source");
    }
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_computed_dimension_contract() -> TestResult {
    let app = metric_api::app()?;
    let fixture = || CompileRequest::from_json(include_bytes!("fixtures/computed_dimension.json"));
    let result = compile_sql_source(&app, &fixture()?, 200).await?;
    assert_eq!(result["semantic_profile"], SEMANTIC_PROFILE);
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"amount_band","type":"utf8","nullable":false},
            {"name":"revenue","type":"int64","nullable":true},
            {"name":"orders","type":"int64","nullable":false}
        ])
    );
    let text = result["logical_plan"]["text"]
        .as_str()
        .ok_or("缺少逻辑计划文本")?;
    for marker in ["Left Join", "CASE WHEN", "amount_band"] {
        assert!(text.contains(marker), "{text}");
    }
    for (replacement, code) in [("42", "TYPE_ERROR"), ("amount", "UNKNOWN_FIELD")] {
        let mut request = fixture()?;
        request.metric_view.definition =
            request.metric_view.definition.replace("'low'", replacement);
        let result = compile_sql_source(&app, &request, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "definition");
        assert_eq!(
            result["error"]["path"],
            "/metric_view/definition/dimensions/0/expr"
        );
    }
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_scalar_dimension_contract() -> TestResult {
    let app = metric_api::app()?;
    let fixture = || CompileRequest::from_json(include_bytes!("fixtures/scalar_dimension.json"));
    let response = compile_sql_source(&app, &fixture()?, 200).await?;
    assert_eq!(response["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(response["semantic_profile"], SEMANTIC_PROFILE);
    assert_eq!(
        response["output_schema"],
        json!([
            {"name":"region","type":"utf8","nullable":false},
            {"name":"revenue","type":"int64","nullable":true},
            {"name":"orders","type":"int64","nullable":false}
        ])
    );
    let plan = response["logical_plan"]["text"]
        .as_str()
        .ok_or("缺少逻辑计划文本")?
        .to_ascii_lowercase();
    assert!(plan.contains("coalesce(upper("), "{plan}");
    for (column, code) in [("net", "TYPE_ERROR"), ("amount", "UNKNOWN_FIELD")] {
        let mut input = fixture()?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("UPPER(area)", &format!("UPPER({column})"));
        let result = compile_sql_source(&app, &input, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "definition");
        assert_eq!(
            result["error"]["path"],
            "/metric_view/definition/dimensions/0/expr"
        );
    }
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_arithmetic_dimension_contract() -> TestResult {
    let app = metric_api::app()?;
    let fixture =
        || CompileRequest::from_json(include_bytes!("fixtures/arithmetic_dimension.json"));
    let response = compile_sql_source(&app, &fixture()?, 200).await?;
    assert_eq!(response["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(response["semantic_profile"], SEMANTIC_PROFILE);
    assert_eq!(
        response["output_schema"],
        json!([
            {"name":"bucket","type":"int64","nullable":false},
            {"name":"revenue","type":"int64","nullable":true},
            {"name":"orders","type":"int64","nullable":false}
        ])
    );
    let plan = response["logical_plan"]["text"]
        .as_str()
        .ok_or("缺少逻辑计划文本")?;
    assert!(plan.contains("checked_div("), "{plan}");
    for (column, code) in [("area", "TYPE_ERROR"), ("amount", "UNKNOWN_FIELD")] {
        let mut input = fixture()?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("net /", &format!("{column} /"));
        let result = compile_sql_source(&app, &input, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "definition");
        assert_eq!(
            result["error"]["path"],
            "/metric_view/definition/dimensions/0/expr"
        );
    }
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_measure_input_contract() -> TestResult {
    let app = metric_api::app()?;
    let fixture = || CompileRequest::from_json(include_bytes!("fixtures/measure_input.json"));
    let response = compile_sql_source(&app, &fixture()?, 200).await?;
    assert_eq!(response["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(response["semantic_profile"], SEMANTIC_PROFILE);
    assert_eq!(
        response["output_schema"],
        json!([
            {"name":"bucket","type":"int64","nullable":false},
            {"name":"doubled","type":"int64","nullable":true},
            {"name":"large_orders","type":"int64","nullable":false},
            {"name":"regions","type":"int64","nullable":false}
        ])
    );
    let plan = response["logical_plan"]["text"]
        .as_str()
        .ok_or("缺少逻辑计划文本")?
        .to_ascii_lowercase();
    for marker in ["checked_mul(", "case when", "count(distinct upper("] {
        assert!(plan.contains(marker), "{plan}");
    }
    for (column, code) in [("net", "TYPE_ERROR"), ("region", "UNKNOWN_FIELD")] {
        let mut input = fixture()?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("UPPER(area)", &format!("UPPER({column})"));
        let result = compile_sql_source(&app, &input, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "definition");
        assert_eq!(
            result["error"]["path"],
            "/metric_view/definition/measures/2/expr"
        );
    }
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_typed_aggregate_contract() -> TestResult {
    let app = metric_api::app()?;
    let fixture = || CompileRequest::from_json(include_bytes!("fixtures/typed_aggregates.json"));
    let response = compile_sql_source(&app, &fixture()?, 200).await?;
    assert_eq!(response["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(response["semantic_profile"], SEMANTIC_PROFILE);
    assert_eq!(
        response["output_schema"],
        json!([
            {"name":"bucket","type":"int64","nullable":false},
            {"name":"low","type":"int64","nullable":true},
            {"name":"high","type":"int64","nullable":true},
            {"name":"total","type":"int64","nullable":true},
            {"name":"orders","type":"int64","nullable":false},
            {"name":"priced","type":"int64","nullable":false},
            {"name":"regions","type":"int64","nullable":false}
        ])
    );
    let plan = response["logical_plan"]["text"]
        .as_str()
        .ok_or("缺少逻辑计划文本")?
        .to_ascii_lowercase();
    assert!(
        plan.contains("min(net)") && plan.contains("max(net)"),
        "{plan}"
    );
    for (argument, code) in [
        ("area", "TYPE_ERROR"),
        ("amount", "UNKNOWN_FIELD"),
        ("DISTINCT net", "UNSUPPORTED_SYNTAX"),
    ] {
        let mut input = fixture()?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("MAX(net)", &format!("MAX({argument})"));
        let result = compile_sql_source(&app, &input, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "definition");
        assert_eq!(
            result["error"]["path"],
            "/metric_view/definition/measures/1/expr"
        );
    }
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_dimension_only_contract() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/dimension_only.json"))?;
    let response = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(response["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(response["semantic_profile"], SEMANTIC_PROFILE);
    assert_eq!(
        response["output_schema"],
        json!([
            {"name":"market","type":"utf8","nullable":true},
            {"name":"bucket","type":"int64","nullable":false}
        ])
    );
    for (query, code) in [
        ("SELECT region FROM sales_metrics", "INVALID_QUERY"),
        (
            "SELECT area FROM sales_metrics GROUP BY area",
            "UNKNOWN_FIELD",
        ),
        (
            "SELECT DISTINCT region FROM sales_metrics",
            "UNSUPPORTED_SYNTAX",
        ),
    ] {
        input.query = query.into();
        let result = compile_sql_source(&app, &input, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "query_bind");
        assert_eq!(result["error"]["path"], "/query");
    }
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_decimal_semantics() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/decimal_semantics.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["semantic_profile"], SEMANTIC_PROFILE);
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"cents","type":"decimal(22,2)","nullable":true},
            {"name":"total","type":"decimal(32,3)","nullable":true},
            {"name":"low","type":"decimal(22,3)","nullable":true},
            {"name":"high","type":"decimal(22,3)","nullable":true}
        ])
    );
    input.catalog.tables[0].columns[0].data_type = "decimal(39,3)".into();
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "UNSUPPORTED_TYPE");
    assert_eq!(result["error"]["stage"], "catalog");
    assert_eq!(result["error"]["path"], "/catalog/tables/0/columns/0/type");
    input.catalog.tables[0].columns[0].data_type = "decimal(22,3)".into();
    input.query = "SELECT MEASURE(total) AS total FROM sales_metrics WHERE cents > 1.005".into();
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "TYPE_ERROR");
    assert_eq!(result["error"]["stage"], "plan");
    assert_eq!(result["error"]["path"], "/query");
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_decimal_arithmetic() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/decimal_arithmetic.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"discounted","type":"decimal(14,2)","nullable":true},
            {"name":"gross","type":"decimal(38,3)","nullable":true},
            {"name":"net","type":"decimal(38,3)","nullable":true}
        ])
    );
    input.metric_view.definition = input.metric_view.definition.replace("* 0.85", "/ 0.85");
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "TYPE_ERROR");
    assert_eq!(result["error"]["stage"], "definition");
    assert_eq!(
        result["error"]["path"],
        "/metric_view/definition/dimensions/0/expr"
    );
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_temporal_filter() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/temporal_filter.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"local_quarter","type":"date","nullable":true},
            {"name":"events","type":"int64","nullable":false}
        ])
    );
    input.query = input.query.replace("-04:00", "-04:60");
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "TYPE_ERROR");
    assert_eq!(result["error"]["stage"], "plan");
    assert_eq!(result["error"]["path"], "/query");
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_time_grain() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/time_grain.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["capability_set"], "semantic_compile_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"week_start","type":"date","nullable":true},
            {"name":"events","type":"int64","nullable":false}
        ])
    );
    input.metric_view.definition = input.metric_view.definition.replacen("'week'", "'hour'", 1);
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "TYPE_ERROR");
    assert_eq!(result["error"]["stage"], "definition");
    assert_eq!(
        result["error"]["path"],
        "/metric_view/definition/dimensions/0/expr"
    );
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_temporal_types() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/temporal_types.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["capability_set"], "semantic_compile_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"business_day","type":"date","nullable":true},
            {"name":"instants","type":"int64","nullable":false}
        ])
    );
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("America/New_York", "Bad/Zone");
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "TYPE_ERROR");
    assert_eq!(result["error"]["stage"], "definition");
    assert_eq!(
        result["error"]["path"],
        "/metric_view/definition/dimensions/0/expr"
    );
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_source_union() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/source_union.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"category","type":"int64","nullable":true},
            {"name":"total","type":"int64","nullable":true}
        ])
    );
    input.metric_view.definition = input.metric_view.definition.replace("views", "spend");
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "TYPE_ERROR");
    assert_eq!(result["error"]["stage"], "definition");
    assert_eq!(result["error"]["path"], "/metric_view/definition/source");
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_source_cte() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/source_cte.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"category","type":"int64","nullable":true},
            {"name":"own_total","type":"int64","nullable":true},
            {"name":"peer_total","type":"int64","nullable":true}
        ])
    );
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("peer.net", "peer.price");
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "UNKNOWN_FIELD");
    assert_eq!(result["error"]["stage"], "definition");
    assert_eq!(result["error"]["path"], "/metric_view/definition/source");
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_derived_tables() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/derived_tables.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"category","type":"int64","nullable":true},
            {"name":"total","type":"int64","nullable":true},
            {"name":"impressions","type":"int64","nullable":true}
        ])
    );
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("matched.shown", "matched.views");
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "UNKNOWN_FIELD");
    assert_eq!(result["error"]["stage"], "definition");
    assert_eq!(result["error"]["path"], "/metric_view/definition/source");
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_business_models() -> TestResult {
    let app = metric_api::app()?;
    for (model, count, amount) in [
        ("commerce_metrics", 9, "net_sales"),
        ("advertising_metrics", 8, "cpc"),
    ] {
        let path = format!("tests/fixtures/{model}.json");
        let mut input = CompileRequest::from_json(&fs::read(path)?)?;
        let result = compile_sql_source(&app, &input, 200).await?;
        assert_eq!(
            result["output_schema"].as_array().ok_or("schema")?.len(),
            count
        );
        input
            .query
            .push_str(&format!(" HAVING MEASURE({amount}) > 0.001"));
        let result = compile_sql_source(&app, &input, 422).await?;
        assert_eq!(result["error"]["code"], "TYPE_ERROR");
        assert_eq!(result["error"]["stage"], "plan");
        assert_eq!(result["error"]["path"], "/query");
    }
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_measure_filtering() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/measure_filtering.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"category","type":"int64","nullable":false},
            {"name":"total","type":"decimal(22,3)","nullable":true}
        ])
    );
    input.query = input.query.replace("50.00", "50.001");
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "TYPE_ERROR");
    assert_eq!(result["error"]["stage"], "plan");
    assert_eq!(result["error"]["path"], "/query");
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_derived_measures() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/derived_measures.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"category","type":"int64","nullable":false},
            {"name":"profit","type":"decimal(23,3)","nullable":true},
            {"name":"margin","type":"decimal(38,2)","nullable":true}
        ])
    );
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(cost)", "MEASURE(margin)");
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "INVALID_DEFINITION");
    assert_eq!(result["error"]["stage"], "definition");
    assert_eq!(
        result["error"]["path"],
        "/metric_view/definition/measures/3/expr"
    );
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_aggregate_scalars() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/aggregate_scalars.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"share","type":"decimal(38,2)","nullable":true},
            {"name":"safe_total","type":"decimal(22,2)","nullable":false},
            {"name":"large","type":"decimal(22,3)","nullable":true}
        ])
    );
    input.metric_view.definition = input.metric_view.definition.replace("), 0)", "), 0.001)");
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "TYPE_ERROR");
    assert_eq!(result["error"]["stage"], "definition");
    assert_eq!(
        result["error"]["path"],
        "/metric_view/definition/measures/1/expr"
    );
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_decimal_ratios() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/decimal_ratios.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"category","type":"int64","nullable":false},
            {"name":"margin","type":"decimal(38,6)","nullable":true}
        ])
    );
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(cost)", "SUM(cost / amount)");
    let result = compile_sql_source(&app, &input, 422).await?;
    assert_eq!(result["error"]["code"], "TYPE_ERROR");
    assert_eq!(result["error"]["stage"], "definition");
    assert_eq!(
        result["error"]["path"],
        "/metric_view/definition/measures/0/expr"
    );
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_average_measures() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/average_measures.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["semantic_profile"], SEMANTIC_PROFILE);
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"market","type":"utf8","nullable":false},
            {"name":"average_amount","type":"decimal(26,7)","nullable":true},
            {"name":"average_items","type":"decimal(23,4)","nullable":true},
            {"name":"priced","type":"int64","nullable":false}
        ])
    );
    let original = input.metric_view.definition.clone();
    for (expression, code) in [
        ("AVG(region)", "TYPE_ERROR"),
        ("AVG(DISTINCT net)", "UNSUPPORTED_SYNTAX"),
    ] {
        input.metric_view.definition = original.replace("AVG(net)", expression);
        let result = compile_sql_source(&app, &input, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "definition");
        assert_eq!(
            result["error"]["path"],
            "/metric_view/definition/measures/0/expr"
        );
    }
    Ok(())
}

#[tokio::test]
async fn api_and_cli_share_composite_measures() -> TestResult {
    let app = metric_api::app()?;
    let mut input = CompileRequest::from_json(include_bytes!("fixtures/composite_measures.json"))?;
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(result["semantic_profile"], SEMANTIC_PROFILE);
    assert_eq!(result["capability_set"], "semantic_compile_sql_source_v1");
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"category","type":"int64","nullable":false},
            {"name":"profit","type":"int64","nullable":true},
            {"name":"price","type":"decimal(23,4)","nullable":true}
        ])
    );
    let original = input.metric_view.definition.clone();
    input.metric_view.definition = original.replace("SUM(quantity)", "AVG(quantity)");
    let result = compile_sql_source(&app, &input, 200).await?;
    assert_eq!(
        result["output_schema"][2],
        json!({"name":"price","type":"decimal(38,6)","nullable":true})
    );
    for (operand, code) in [
        ("quantity", "UNSUPPORTED_SYNTAX"),
        ("(AVG(quantity) + COUNT(*))", "TYPE_ERROR"),
        ("SUM(hidden)", "UNKNOWN_FIELD"),
    ] {
        input.metric_view.definition = original.replace("SUM(quantity)", operand);
        let result = compile_sql_source(&app, &input, 422).await?;
        assert_eq!(result["error"]["code"], code);
        assert_eq!(result["error"]["stage"], "definition");
        assert_eq!(
            result["error"]["path"],
            "/metric_view/definition/measures/1/expr"
        );
    }
    Ok(())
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
        assert_eq!(result["semantic_profile"], SEMANTIC_PROFILE);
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
fn compiles_over_http_from_files_and_stdin() -> TestResult {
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
        let error: Value = serde_json::from_slice(&output.stderr)?;
        assert_eq!(error["error"]["code"], "INVALID_ARGUMENTS");
    }
    Ok(())
}
