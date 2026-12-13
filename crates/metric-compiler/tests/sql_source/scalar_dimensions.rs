use super::*;

const PATH: &str = "/metric_view/definition/dimensions/0/expr";
const REGION: &str = "COALESCE(UPPER(area), 'UNKNOWN')";

fn request(expression: &str) -> TestResult<CompileRequest> {
    let mut request = grouped_request("LEFT JOIN")?;
    request.metric_view.definition = request.metric_view.definition.replace(
        "[{name: region, expr: area}]",
        &format!("\n  - name: region\n    expr: |-\n      {expression}"),
    );
    request.query = "SELECT region, MEASURE(revenue) AS revenue, MEASURE(orders) AS orders FROM sales_metrics GROUP BY region ORDER BY region".into();
    Ok(request)
}

#[tokio::test]
async fn normalizes_join_regions_without_production_scans() -> TestResult {
    let input = request(REGION)?;
    let production = compile(&input)?;
    assert_no_join_scans(&production).await?;
    let compiled = compile_with_sources(&input, &join_inputs(CUSTOMER_ROWS)?)?;
    assert_eq!(compiled.output_schema(), production.output_schema());
    assert_eq!(
        serde_json::to_value(compiled.output_schema())?,
        json!([
            {"name":"region","type":"utf8","nullable":false},
            {"name":"revenue","type":"int64","nullable":true},
            {"name":"orders","type":"int64","nullable":false}
        ])
    );
    assert_eq!(
        result_rows(&compiled).await?,
        json!([["EAST", 10, 1], ["UNKNOWN", 12, 2], ["WEST", 20, 2]])
    );
    Ok(())
}

#[tokio::test]
async fn groups_case_variants_for_both_sources() -> TestResult {
    let customers = customer_table(
        "customer_id",
        &[
            (Some(1), "East"),
            (Some(2), "EAST"),
            (Some(3), "ÉTÉ"),
            (Some(4), ""),
            (Some(5), "skip"),
        ],
    )?;
    for (source, capability) in [
        ("customers", ASSET_CAPABILITY),
        ("SELECT region, customer_id FROM customers", SQL_CAPABILITY),
    ] {
        let mut input = global_request(source, "customer_id", "customer_id > 0")?;
        input
            .metric_view
            .definition
            .push_str("dimensions:\n  - name: normalized\n    expr: LoWer(\"region\")\n");
        input.query = "SELECT normalized AS label, MEASURE(orders) AS orders FROM sales_metrics WHERE normalized <> 'skip' GROUP BY normalized ORDER BY label".into();
        let compiled = compile_with_source(&input, Arc::clone(&customers))?;
        assert_eq!(compiled.response().capability_set, capability);
        assert!(compiled.output_schema()[0].nullable);
        assert_eq!(
            result_rows(&compiled).await?,
            json!([["", 1], ["east", 2], ["été", 1]])
        );
    }
    Ok(())
}

#[tokio::test]
async fn combines_typed_functions_and_case_results() -> TestResult {
    let providers = join_inputs(CUSTOMER_ROWS)?;
    for (expression, tag, nullable, expected) in [
        (
            "CASE WHEN net > 0 THEN lower(area) ELSE upper('unknown') END",
            "utf8",
            true,
            json!([["UNKNOWN", 1], ["east", 1], ["west", 1], [null, 2]]),
        ),
        (
            "coalesce(NULL, net, -1, 42)",
            "int64",
            false,
            json!([[-1, 1], [5, 1], [7, 1], [10, 1], [20, 1]]),
        ),
        (
            "coalesce(NULL, FALSE, TRUE)",
            "boolean",
            false,
            json!([[false, 5]]),
        ),
        (
            "coalesce(upper(NULL), \"upper\"(AREA))",
            "utf8",
            true,
            json!([["EAST", 1], ["WEST", 2], [null, 2]]),
        ),
    ] {
        let mut input = request(expression)?;
        input.query = "SELECT region, MEASURE(orders) AS orders FROM sales_metrics GROUP BY region ORDER BY region NULLS LAST".into();
        let compiled = compile_with_sources(&input, &providers)?;
        assert_eq!(
            serde_json::to_value(&compiled.output_schema()[0])?,
            json!({"name":"region","type":tag,"nullable":nullable}),
            "{expression}"
        );
        assert_eq!(result_rows(&compiled).await?, expected, "{expression}");
    }
    Ok(())
}

#[test]
fn validates_every_argument_and_call_shape() -> TestResult {
    for (code, expressions) in [
        (
            ErrorCode::TypeError,
            &[
                "upper(net)",
                "lower(TRUE)",
                "coalesce(NULL, NULL)",
                "coalesce('ok', area, net)",
                "upper(coalesce(net, 0))",
                "CASE WHEN net IS NULL THEN lower(area) ELSE 0 END",
            ][..],
        ),
        (
            ErrorCode::UnknownField,
            &["upper(region)", "coalesce('ok', amount)", "lower(\"AREA\")"],
        ),
        (
            ErrorCode::UnsupportedSyntax,
            &[
                "upper()",
                "lower(area, area)",
                "coalesce(area)",
                "reverse(area)",
                "\"UPPER\"(area)",
                "pg_catalog.upper(area)",
                "upper(c.region)",
                "upper(DISTINCT area)",
                "upper(ALL area)",
                "upper(*)",
                "upper(value => area)",
                "lower(area ORDER BY net)",
                "upper(area) OVER ()",
                "upper(SUM(net))",
                "lower(CASE WHEN net > 0 THEN area END)",
            ],
        ),
    ] {
        for expression in expressions {
            let mut input = request(expression)?;
            input.query = "SELECT MEASURE(orders) AS orders FROM sales_metrics".into();
            assert_failure(compile(&input), code, Stage::Definition, PATH);
        }
    }
    Ok(())
}

#[test]
fn keeps_other_expression_scopes_restricted() -> TestResult {
    for (original, replacement, path) in [
        ("c.region AS area", "upper(c.region) AS area", SOURCE_PATH),
        (
            "filter: net IS NULL",
            "filter: upper(area) IS NULL",
            "/metric_view/definition/filter",
        ),
        (
            "SUM(net)",
            "SUM(coalesce(net, 0))",
            "/metric_view/definition/measures/0/expr",
        ),
        (REGION, "CASE WHEN lower(area) IS NULL THEN 1 END", PATH),
    ] {
        let mut input = request(REGION)?;
        input.metric_view.definition = input.metric_view.definition.replace(original, replacement);
        assert_failure(
            compile(&input),
            ErrorCode::UnsupportedSyntax,
            Stage::Definition,
            path,
        );
    }
    let mut input = request(REGION)?;
    input.query = input.query.replace("SELECT region", "SELECT upper(region)");
    assert_failure(
        compile(&input),
        ErrorCode::UnsupportedSyntax,
        Stage::QueryBind,
        "/query",
    );
    Ok(())
}

#[test]
fn enforces_function_budgets() -> TestResult {
    let nested = |count| format!("{}area{}", "upper(".repeat(count), ")".repeat(count));
    let sized = |size: usize| format!("{REGION}/*{}*/", "x".repeat(size - REGION.len() - 4));
    for expression in [sized(16384), nested(63)] {
        compile(&request(&expression)?)?;
    }
    for expression in [sized(16385), nested(64), nested(1024)] {
        assert_failure(
            compile(&request(&expression)?),
            ErrorCode::ResourceLimit,
            Stage::Request,
            PATH,
        );
    }
    Ok(())
}
