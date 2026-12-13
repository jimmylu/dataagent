use super::*;

const PATH: &str = "/metric_view/definition/measures/2/expr";
const EXTREMA: &str = "SELECT MEASURE(lowest) AS low, MEASURE(highest) AS high FROM sales_metrics";

fn add_extrema(input: &mut CompileRequest, lowest: &str, highest: &str) {
    input.metric_view.definition.push_str(&format!(
        "  - name: lowest\n    expr: |-\n      {lowest}\n  - name: highest\n    expr: |-\n      {highest}\n"
    ));
    input.query = EXTREMA.into();
}

#[tokio::test]
async fn groups_mixed_aggregates_without_production_scans() -> TestResult {
    let mut input = grouped_request("LEFT JOIN")?;
    input.metric_view.definition = input.metric_view.definition.replace(
        "dimensions: [{name: region, expr: area}]",
        "  - name: lowest
    expr: MIN(net)
  - name: highest
    expr: MAX(net)
  - name: regions
    expr: COUNT(DISTINCT UPPER(area))
dimensions:
  - name: bucket
    expr: COALESCE(net / 10, -1)",
    );
    input.query = "SELECT bucket, MEASURE(lowest) AS low, MEASURE(highest) AS high,
        MEASURE(revenue) AS total, MEASURE(orders) AS orders, MEASURE(priced) AS priced,
        MEASURE(regions) AS regions FROM sales_metrics GROUP BY bucket ORDER BY bucket"
        .into();
    let production = compile(&input)?;
    assert_no_join_scans(&production).await?;
    let providers = join_inputs(CUSTOMER_ROWS)?;
    let plan = compile_with_sources(&input, &providers)?;
    assert_eq!(plan.output_schema(), production.output_schema());
    assert_eq!(
        serde_json::to_value(plan.output_schema())?,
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
    assert_eq!(
        result_rows(&plan).await?,
        json!([
            [-1, null, null, null, 1, 0, 1],
            [0, 5, 7, 12, 2, 2, 0],
            [1, 10, 10, 10, 1, 1, 1],
            [2, 20, 20, 20, 1, 1, 1]
        ])
    );
    input.query = input.query.replace("GROUP BY", "WHERE bucket > 2 GROUP BY");
    let empty = compile_with_sources(&input, &providers)?;
    assert_eq!(result_rows(&empty).await?, json!([]));
    Ok(())
}

#[tokio::test]
async fn binds_extrema_on_filtered_rows_for_both_sources() -> TestResult {
    for (source, column, capability) in [
        ("sales", "amount", ASSET_CAPABILITY),
        (
            "SELECT amount AS net, posted FROM sales",
            "net",
            SQL_CAPABILITY,
        ),
    ] {
        let mut input = global_request(source, column, "posted = TRUE")?;
        add_extrema(
            &mut input,
            &format!("MiN(COALESCE({column}, 0) * 2)"),
            &format!("\"max\"(CASE WHEN {column} IS NULL THEN 0 ELSE {column} + 1 END)"),
        );
        input
            .metric_view
            .definition
            .push_str(&format!("dimensions: [{{name: price, expr: {column}}}]\n"));
        for (predicate, expected) in [
            ("", json!([[-4, 21]])),
            ("WHERE price < 0", json!([[-4, -1]])),
            ("WHERE price IS NULL", json!([[0, 0]])),
            ("WHERE price > 20", json!([[null, null]])),
        ] {
            input.query = format!("{EXTREMA} {predicate}");
            let plan = compile_with_source(&input, sales()?)?;
            assert_eq!(plan.response().capability_set, capability);
            assert!(plan.output_schema().iter().all(|field| field.nullable));
            assert_eq!(result_rows(&plan).await?, expected, "{source} {predicate}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn preserves_integer_extremes_and_nulls() -> TestResult {
    let mut input = global_request("customers", "customer_id", "region IS NOT NULL")?;
    add_extrema(&mut input, "MIN(customer_id)", "MAX(customer_id)");
    for (values, expected) in [
        (
            vec![Some(i64::MAX), None, Some(i64::MIN)],
            json!([[i64::MIN, i64::MAX]]),
        ),
        (vec![None, None], json!([[null, null]])),
    ] {
        let rows: Vec<_> = values.into_iter().map(|value| (value, "east")).collect();
        let plan = compile_with_source(&input, customer_table("customer_id", &rows)?)?;
        assert_eq!(result_rows(&plan).await?, expected);
    }
    Ok(())
}

fn with_measure(expression: &str) -> TestResult<CompileRequest> {
    let mut input = grouped_request("LEFT JOIN")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("COUNT(net)", &format!("|-\n      {expression}"));
    input.query = "SELECT MEASURE(priced) AS value FROM sales_metrics".into();
    Ok(input)
}

#[tokio::test]
async fn propagates_errors_from_extrema_inputs() -> TestResult {
    let providers = join_inputs(CUSTOMER_ROWS)?;
    for (expression, message) in [
        ("MIN(net + 9223372036854775807)", "Arithmetic overflow"),
        ("MAX(net / (net - net))", "Divide by zero"),
    ] {
        let input = with_measure(expression)?;
        compile(&input)?;
        let plan = compile_with_sources(&input, &providers)?;
        let error = execute(&plan).await.err().ok_or(expression)?;
        assert!(error.to_string().contains(message), "{expression}: {error}");
    }
    Ok(())
}

#[test]
fn restricts_extrema_signatures_and_scope() -> TestResult {
    for (code, expressions) in [
        (
            ErrorCode::TypeError,
            &[
                "MIN(area)",
                "MAX(upper(area))",
                "MIN(coalesce(NULL, FALSE))",
                "MAX(CASE WHEN net > 0 THEN TRUE END)",
                "MAX(net + 9223372036854775808)",
            ][..],
        ),
        (
            ErrorCode::UnknownField,
            &["MIN(amount)", "MAX(region)", "MIN(revenue)"],
        ),
        (
            ErrorCode::UnsupportedSyntax,
            &[
                "MIN(DISTINCT net)",
                "MAX(ALL net)",
                "MIN(*)",
                "MAX()",
                "MIN(net, net)",
                "MAX(1)",
                "MIN(NULL)",
                "MAX(s.amount)",
                "MIN(value => net)",
                "MAX(net ORDER BY net)",
                "MIN(net) FILTER (WHERE net > 0)",
                "MAX(net) OVER ()",
                "MIN(SUM(net))",
                "SUM(MAX(net))",
                "MAX(MEASURE(revenue))",
                "MAX(net) - MIN(net) + net",
                "pg_catalog.min(net)",
                "\"MAX\"(net)",
            ],
        ),
        (ErrorCode::SqlParseError, &["MIN(net + )", "MAX(net) extra"]),
    ] {
        for expression in expressions {
            let mut input = with_measure(expression)?;
            input.query = "SELECT MEASURE(orders) AS orders FROM sales_metrics".into();
            assert_failure(compile(&input), code, Stage::Definition, PATH);
        }
    }
    let mut input = with_measure("MIN(net)")?;
    input.query = "SELECT MAX(region) AS high FROM sales_metrics".into();
    assert_failure(
        compile(&input),
        ErrorCode::UnsupportedSyntax,
        Stage::QueryBind,
        "/query",
    );
    Ok(())
}

#[test]
fn checks_extrema_expression_budgets() -> TestResult {
    let chain = |count| format!("MIN(net{})", " + 1".repeat(count));
    let sized = |size: usize| format!("MAX(net)/*{}*/", "x".repeat(size - 12));
    for expression in [chain(62), sized(16384)] {
        compile(&with_measure(&expression)?)?;
    }
    for expression in [chain(63), sized(16385)] {
        assert_failure(
            compile(&with_measure(&expression)?),
            ErrorCode::ResourceLimit,
            Stage::Request,
            PATH,
        );
    }
    Ok(())
}
