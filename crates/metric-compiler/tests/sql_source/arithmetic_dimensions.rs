use super::*;

const PATH: &str = "/metric_view/definition/dimensions/0/expr";
const BUCKET: &str = "COALESCE(net / 10, -1)";

fn request(expression: &str) -> TestResult<CompileRequest> {
    let mut input = grouped_request("LEFT JOIN")?;
    input.metric_view.definition = input.metric_view.definition.replace(
        "[{name: region, expr: area}]",
        &format!("\n  - name: bucket\n    expr: |-\n      {expression}"),
    );
    input.query = "SELECT bucket, MEASURE(revenue) AS revenue, MEASURE(orders) AS orders FROM sales_metrics GROUP BY bucket ORDER BY bucket".into();
    Ok(input)
}

#[tokio::test]
async fn groups_amounts_without_scanning_production_sources() -> TestResult {
    let input = request(BUCKET)?;
    let production = compile(&input)?;
    assert_no_join_scans(&production).await?;
    let compiled = compile_with_sources(&input, &join_inputs(CUSTOMER_ROWS)?)?;
    assert_eq!(production.output_schema(), compiled.output_schema());
    assert_eq!(
        serde_json::to_value(compiled.output_schema())?,
        json!([
            {"name":"bucket","type":"int64","nullable":false},
            {"name":"revenue","type":"int64","nullable":true},
            {"name":"orders","type":"int64","nullable":false}
        ])
    );
    assert_eq!(
        result_rows(&compiled).await?,
        json!([[-1, null, 1], [0, 12, 2], [1, 10, 1], [2, 20, 1]])
    );
    Ok(())
}

#[tokio::test]
async fn filters_two_column_results_for_both_sources() -> TestResult {
    for (source, column, capability) in [
        ("sales", "amount", ASSET_CAPABILITY),
        (
            "SELECT amount AS net, customer_id, posted FROM sales",
            "net",
            SQL_CAPABILITY,
        ),
    ] {
        let mut input = global_request(source, column, "posted = TRUE")?;
        input.metric_view.definition.push_str(&format!(
            "dimensions:\n  - name: adjusted\n    expr: {column} - customer_id\n"
        ));
        input.query = "SELECT adjusted AS price, MEASURE(orders) AS orders FROM sales_metrics WHERE adjusted > 0 GROUP BY adjusted ORDER BY price DESC".into();
        let compiled = compile_with_source(&input, sales()?)?;
        assert_eq!(compiled.response().capability_set, capability);
        assert!(compiled.output_schema()[0].nullable);
        assert_eq!(
            result_rows(&compiled).await?,
            json!([[18, 1], [9, 1], [4, 1]])
        );
    }
    Ok(())
}

fn grouped(expression: &str, providers: &Providers) -> TestResult<CompiledQuery> {
    let mut input = request(expression)?;
    input.query = "SELECT bucket, MEASURE(orders) AS orders FROM sales_metrics GROUP BY bucket ORDER BY bucket NULLS LAST".into();
    Ok(compile_with_sources(&input, providers)?)
}

#[tokio::test]
async fn evaluates_integer_expressions_and_nulls() -> TestResult {
    let providers = join_inputs(CUSTOMER_ROWS)?;
    for (expression, nullable, expected) in [
        (
            "net + 2 * 3 - 4 - 1",
            true,
            json!([[6, 1], [8, 1], [11, 1], [21, 1], [null, 1]]),
        ),
        (
            "((+net + 2) * 3)",
            true,
            json!([[21, 1], [27, 1], [36, 1], [66, 1], [null, 1]]),
        ),
        (
            "-coalesce(net, 0) / 3",
            false,
            json!([[-6, 1], [-3, 1], [-2, 1], [-1, 1], [0, 1]]),
        ),
        ("-net % 3", true, json!([[-2, 2], [-1, 2], [null, 1]])),
        ("net + NULL", true, json!([[null, 5]])),
        ("NULL / 0", true, json!([[null, 5]])),
        (
            "CASE WHEN net = 10 THEN 0 ELSE 10 / (net - 10) END",
            true,
            json!([[-3, 1], [-2, 1], [0, 1], [1, 1], [null, 1]]),
        ),
        (
            "coalesce(net, 10 / (coalesce(net, 0) - 10))",
            false,
            json!([[-1, 1], [5, 1], [7, 1], [10, 1], [20, 1]]),
        ),
        (
            "CASE WHEN net > 0 THEN net + 1 END",
            true,
            json!([[6, 1], [8, 1], [11, 1], [21, 1], [null, 1]]),
        ),
        (
            "CASE WHEN net IS NULL THEN 0 ELSE coalesce(net * 2, 0) - 1 END",
            false,
            json!([[0, 1], [9, 1], [13, 1], [19, 1], [39, 1]]),
        ),
    ] {
        let compiled = grouped(expression, &providers)?;
        assert_eq!(
            serde_json::to_value(&compiled.output_schema()[0])?,
            json!({"name":"bucket","type":"int64","nullable":nullable}),
            "{expression}"
        );
        assert_eq!(result_rows(&compiled).await?, expected, "{expression}");
    }
    Ok(())
}

#[tokio::test]
async fn checks_every_integer_operation_at_execution() -> TestResult {
    let providers = join_inputs(CUSTOMER_ROWS)?;
    for (expression, expected) in [
        ("9223372036854775807 * 1", i64::MAX),
        ("-9223372036854775808 / 1", i64::MIN),
        ("-9223372036854775808 % -1", 0),
    ] {
        let compiled = grouped(expression, &providers)?;
        assert_eq!(result_rows(&compiled).await?, json!([[expected, 5]]));
    }
    for (expression, message) in [
        ("net + 9223372036854775807 - net", "Arithmetic overflow"),
        ("-9223372036854775808 - net", "Arithmetic overflow"),
        ("net * 9223372036854775807", "Arithmetic overflow"),
        (
            "-coalesce(net, -9223372036854775808)",
            "Arithmetic overflow",
        ),
        (
            "coalesce(net, -9223372036854775808) / -1",
            "Arithmetic overflow",
        ),
        ("net / (net - net)", "Divide by zero"),
        ("net % 0", "Divide by zero"),
        ("1 / 0", "Divide by zero"),
    ] {
        compile(&request(expression)?)?;
        let compiled = grouped(expression, &providers)?;
        let error = execute(&compiled).await.err().ok_or(expression)?;
        assert!(error.to_string().contains(message), "{expression}: {error}");
    }
    Ok(())
}

#[test]
fn restricts_integer_types_names_and_scopes() -> TestResult {
    for (expression, code) in [
        ("area + 1", ErrorCode::TypeError),
        ("net * TRUE", ErrorCode::TypeError),
        ("net + 1.5", ErrorCode::TypeError),
        ("net - 9223372036854775808", ErrorCode::TypeError),
        ("net + -9223372036854775809", ErrorCode::TypeError),
        ("coalesce(1, net + 'bad')", ErrorCode::TypeError),
        ("upper(net + 1)", ErrorCode::TypeError),
        ("net + amount", ErrorCode::UnknownField),
        ("net + bucket", ErrorCode::UnknownField),
        ("net + s.amount", ErrorCode::UnsupportedSyntax),
        ("net ^ 2", ErrorCode::UnsupportedSyntax),
        ("checked_add(net, 1)", ErrorCode::UnsupportedSyntax),
        ("-1", ErrorCode::UnsupportedSyntax),
        ("net + sum(net)", ErrorCode::UnsupportedSyntax),
        (
            "net + CASE WHEN net > 0 THEN 1 END",
            ErrorCode::UnsupportedSyntax,
        ),
        (
            "CASE WHEN net + 1 > 2 THEN 1 END",
            ErrorCode::UnsupportedSyntax,
        ),
        ("net +", ErrorCode::SqlParseError),
    ] {
        let mut input = request(expression)?;
        input.query = "SELECT MEASURE(orders) AS orders FROM sales_metrics".into();
        assert_failure(compile(&input), code, Stage::Definition, PATH);
    }
    for (original, replacement, path) in [
        ("s.amount AS net", "s.amount + 1 AS net", SOURCE_PATH),
        (
            "filter: net",
            "filter: net + 1",
            "/metric_view/definition/filter",
        ),
        (
            "SUM(net)",
            "SUM(net + 1)",
            "/metric_view/definition/measures/0/expr",
        ),
    ] {
        let mut input = request(BUCKET)?;
        input.metric_view.definition = input.metric_view.definition.replace(original, replacement);
        assert_failure(
            compile(&input),
            ErrorCode::UnsupportedSyntax,
            Stage::Definition,
            path,
        );
    }
    let mut input = request(BUCKET)?;
    input.query = input.query.replace("SELECT bucket", "SELECT bucket + 1");
    assert_failure(
        compile(&input),
        ErrorCode::UnsupportedSyntax,
        Stage::QueryBind,
        "/query",
    );
    Ok(())
}

#[test]
fn bounds_arithmetic_depth_and_size() -> TestResult {
    let chain = |count| format!("net{}", " + 1".repeat(count));
    let sized = |size: usize| format!("net+1/*{}*/", "x".repeat(size - 9));
    for expression in [chain(63), sized(16384)] {
        compile(&request(&expression)?)?;
    }
    for expression in [chain(64), sized(16385)] {
        assert_failure(
            compile(&request(&expression)?),
            ErrorCode::ResourceLimit,
            Stage::Request,
            PATH,
        );
    }
    Ok(())
}
