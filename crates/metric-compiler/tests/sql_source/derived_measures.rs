use super::decimal_semantics::coefficients;
use super::*;

fn derived() -> TestResult<CompileRequest> {
    Ok(CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/derived_measures.json"
    ))?)
}

#[tokio::test]
async fn derived_measures_at_query_grain() -> TestResult {
    let table = decimal_ratios::sales()?;
    let select = "SELECT bucket, amount, cost FROM sales";
    for source in [select, "sales"] {
        let mut input = derived()?;
        input.metric_view.definition = input.metric_view.definition.replace(select, source);
        input.metric_view.definition.push_str(
            "  - name: unused
    expr: COUNT(*) + 9223372036854775807
  - name: copy
    expr: MEASURE(margin)
  - name: safe
    expr: CASE WHEN MEASURE(revenue) > 0 THEN MEASURE(copy) ELSE COALESCE(MEASURE(copy), 0) END
",
        );
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(
            coefficients(&plan).await?,
            [
                [Some(1), Some(1000), Some(3333)],
                [Some(2), Some(5000), Some(7143)],
                [Some(3), Some(0), None],
                [Some(4), None, None],
            ]
        );
        input.query =
            "SELECT MEASURE(copy) AS margin, MEASURE(safe) AS safe FROM sales_metrics".into();
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(coefficients(&plan).await?, [[Some(6000), Some(6000)]]);
        input.query.push_str(" WHERE category > 4");
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(coefficients(&plan).await?, [[None, Some(0)]]);
    }
    Ok(())
}

#[test]
fn rejects_invalid_derived_measures() -> TestResult {
    use ErrorCode::{InvalidDefinition, TypeError, UnknownField, UnsupportedSyntax};
    for (expr, code) in [
        ("MEASURE(cost)", InvalidDefinition),
        ("MEASURE(margin)", InvalidDefinition),
        ("MEASURE(missing)", UnknownField),
        ("MEASURE(category)", UnknownField),
        ("MEASURE(\"REVENUE\")", UnknownField),
        ("MEASURE(sales.revenue)", UnsupportedSyntax),
        ("MEASURE()", UnsupportedSyntax),
        ("MEASURE(*)", UnsupportedSyntax),
        ("MEASURE(revenue) OVER ()", UnsupportedSyntax),
        ("MEASURE(revenue) FILTER (WHERE TRUE)", UnsupportedSyntax),
        ("MEASURE(MEASURE(revenue))", UnsupportedSyntax),
        ("SUM(MEASURE(cost))", UnsupportedSyntax),
        ("MEASURE(revenue) + amount", UnsupportedSyntax),
        ("MEASURE(revenue) + COUNT(*)", TypeError),
        (
            "CASE WHEN COUNT(*) > 0 THEN 0 ELSE MEASURE(missing) END",
            UnknownField,
        ),
    ] {
        let mut input = derived()?;
        input.query = "SELECT MEASURE(revenue) AS total FROM sales_metrics".into();
        input.metric_view.definition = input.metric_view.definition.replace("SUM(cost)", expr);
        assert_failure(
            compile(&input),
            code,
            Stage::Definition,
            "/metric_view/definition/measures/3/expr",
        );
    }
    Ok(())
}

#[test]
fn bounds_derived_measures() -> TestResult {
    let mut input = derived()?;
    input.query = "SELECT MEASURE(result) AS value FROM sales_metrics".into();
    let definition = |base: &str, result: &str| {
        format!(
            "version: 0.1\nsource: sales\nmeasures:\n  - name: base\n    expr: {base}\n  - name: result\n    expr: {result}\n"
        )
    };
    let nested = |count| format!("{}MEASURE(base){}", "(".repeat(count), ")".repeat(count));
    let base = "((SUM(amount)))";
    input.metric_view.definition = definition(base, &nested(60));
    compile(&input)?;
    input.metric_view.definition = definition(base, &nested(61));
    let path = "/metric_view/definition/measures/1/expr";
    assert_failure(
        compile(&input),
        ErrorCode::ResourceLimit,
        Stage::Request,
        path,
    );

    let base = format!("COALESCE(COUNT(*){})", ", 0".repeat(126));
    let repeated = |count| format!("COALESCE(0{})", ", MEASURE(base)".repeat(count));
    input.metric_view.definition = definition(&base, &repeated(32));
    compile(&input)?;
    input.metric_view.definition = definition(&base, &repeated(33));
    assert_failure(
        compile(&input),
        ErrorCode::ResourceLimit,
        Stage::Request,
        path,
    );
    input.metric_view.definition = definition(&base, &repeated(16));
    input.query =
        "SELECT MEASURE(result) AS first_value, MEASURE(result) AS second_value FROM sales_metrics"
            .into();
    compile(&input)?;
    input.query = input
        .query
        .replace(" FROM", ", MEASURE(result) AS third_value FROM");
    assert_failure(
        compile(&input),
        ErrorCode::ResourceLimit,
        Stage::Request,
        "/query",
    );

    input.metric_view.definition =
        "version: 0.1\nsource: sales\nmeasures:\n  - name: level0\n    expr: COUNT(*)\n".into();
    input.query = "SELECT MEASURE(level8) AS value FROM sales_metrics".into();
    for level in 1..=8 {
        let previous = level - 1;
        input.metric_view.definition.push_str(&format!(
            "  - name: level{level}\n    expr: MEASURE(level{previous}) + MEASURE(level{previous})\n"
        ));
    }
    let plan = compile(&input)?;
    assert!(!plan.output_schema()[0].nullable);
    input
        .metric_view
        .definition
        .push_str("  - name: level9\n    expr: MEASURE(level8) + MEASURE(level8)\n");
    assert_failure(
        compile(&input),
        ErrorCode::ResourceLimit,
        Stage::Request,
        "/metric_view/definition/measures/9/expr",
    );
    Ok(())
}
