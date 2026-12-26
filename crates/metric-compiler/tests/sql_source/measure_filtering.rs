use super::decimal_semantics::coefficients;
use super::*;

fn filtering() -> TestResult<CompileRequest> {
    Ok(CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/measure_filtering.json"
    ))?)
}

#[tokio::test]
async fn filters_measures_at_query_grain() -> TestResult {
    let table = decimal_ratios::sales()?;
    let select = "SELECT bucket, amount, cost FROM sales";
    for source in [select, "sales"] {
        let mut input = filtering()?;
        input.metric_view.definition = input.metric_view.definition.replace(select, source);
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(coefficients(&plan).await?, [[Some(2), Some(7000)]]);
        input.query = "SELECT category FROM sales_metrics WHERE price > 1 GROUP BY category
            HAVING 50.00 <= MEASURE(MARGIN) ORDER BY category LIMIT 1"
            .into();
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(coefficients(&plan).await?, [[Some(1)]]);
        input.query = "SELECT category FROM sales_metrics GROUP BY category
            HAVING NOT (MEASURE(margin) < 50 OR MEASURE(orders) > 1) ORDER BY category"
            .into();
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(coefficients(&plan).await?, [[Some(2)]]);
        input.query = "SELECT category FROM sales_metrics GROUP BY category
            HAVING MEASURE(margin) IS NULL AND MEASURE(revenue) IS NOT NULL ORDER BY category DESC LIMIT 1".into();
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(coefficients(&plan).await?, [[Some(3)]]);
    }
    Ok(())
}

#[tokio::test]
async fn filters_global_and_empty_results() -> TestResult {
    let table = decimal_ratios::sales()?;
    let mut input = filtering()?;
    input
        .metric_view
        .definition
        .push_str("  - name: excessive\n    expr: MEASURE(orders) + 9223372036854775807\n");
    let empty = "SELECT MEASURE(orders) AS count_rows FROM sales_metrics WHERE category > 4";
    input.query = format!("{empty} HAVING MEASURE(orders) = 0 AND MEASURE(revenue) IS NULL");
    let plan = compile_with_source(&input, table.clone())?;
    assert_eq!(coefficients(&plan).await?, [[Some(0)]]);
    for query in [
        format!("{empty} HAVING MEASURE(margin) > 0"),
        format!("{empty} HAVING MEASURE(orders) <> 0"),
        "SELECT category FROM sales_metrics WHERE category > 4 GROUP BY category HAVING MEASURE(orders) = 0".into(),
    ] {
        input.query = query;
        let plan = compile_with_source(&input, table.clone())?;
        assert!(coefficients(&plan).await?.is_empty());
    }
    input.query =
        "SELECT MEASURE(revenue) AS margin FROM sales_metrics HAVING MEASURE(margin) = 60".into();
    let plan = compile_with_source(&input, table.clone())?;
    assert_eq!(coefficients(&plan).await?, [[Some(10000)]]);
    input.query =
        "SELECT MEASURE(revenue) AS total FROM sales_metrics HAVING MEASURE(excessive) > 0".into();
    let plan = compile_with_source(&input, table)?;
    let error = execute(&plan).await.err().ok_or("未报告溢出")?;
    assert!(error.to_string().to_lowercase().contains("overflow"));
    Ok(())
}

#[test]
fn rejects_invalid_having() -> TestResult {
    use ErrorCode::{InvalidMeasure, UnsupportedSyntax};
    let mut input = filtering()?;
    let prefix = "SELECT MEASURE(revenue) AS total FROM sales_metrics AS m HAVING";
    for (predicate, code) in [
        ("MEASURE(total) > 0", InvalidMeasure),
        ("MEASURE(category) > 0", InvalidMeasure),
        ("MEASURE(sales_metrics.margin) > 0", InvalidMeasure),
        ("MEASURE(DISTINCT margin) > 0", InvalidMeasure),
        ("MEASURE(margin + 1) > 0", InvalidMeasure),
        ("MEASURE(margin) OVER () > 0", InvalidMeasure),
        ("margin > 0", InvalidMeasure),
        ("total > 0", UnsupportedSyntax),
        ("amount > 0", UnsupportedSyntax),
        ("SUM(amount) > 0", UnsupportedSyntax),
        ("MEASURE(margin) = NULL", UnsupportedSyntax),
        ("MEASURE(margin) * 2 > 0", UnsupportedSyntax),
        ("MEASURE(revenue) < MEASURE(margin)", UnsupportedSyntax),
    ] {
        input.query = format!("{prefix} {predicate}");
        assert_failure(compile(&input), code, Stage::QueryBind, "/query");
    }
    for predicate in [
        "MEASURE(margin) > 1.001",
        "MEASURE(orders) > 9223372036854775808",
        "MEASURE(revenue) = '1'",
    ] {
        input.query = format!("{prefix} {predicate}");
        assert_failure(compile(&input), ErrorCode::TypeError, Stage::Plan, "/query");
    }
    input.metric_view.definition.push_str(&format!(
        "  - name: base\n    expr: COALESCE(COUNT(*){})\n  - name: repeated\n    expr: COALESCE(0{})\n",
        ", 0".repeat(126), ", MEASURE(base)".repeat(16)
    ));
    input.query =
        "SELECT MEASURE(repeated) AS total FROM sales_metrics HAVING MEASURE(repeated) > 0".into();
    compile(&input)?;
    input.query.push_str(" OR MEASURE(repeated) = 0");
    assert_failure(
        compile(&input),
        ErrorCode::ResourceLimit,
        Stage::Request,
        "/query",
    );
    Ok(())
}
