use super::decimal_semantics::{amounts, coefficients, payments};
use super::*;

fn formula(expression: &str) -> TestResult<CompileRequest> {
    let mut input = payments("decimal(12,3)", "payments", "amount")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(amount)", expression);
    Ok(input)
}

#[tokio::test]
async fn aggregate_scalars_at_query_grain() -> TestResult {
    let mut input = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/aggregate_scalars.json"
    ))?;
    let table = amounts(12, 3, &[Some(1005), Some(2005), None])?;
    for source in ["SELECT amount FROM payments", "payments"] {
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("SELECT amount FROM payments", source);
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(
            coefficients(&plan).await?,
            [[Some(6661), Some(301), Some(3010)]]
        );
        let empty = compile_with_source(&input, amounts(12, 3, &[])?)?;
        assert_eq!(coefficients(&empty).await?, [[None, Some(0), None]]);
    }
    for (expr, tag, expected) in [
        ("SUM(ROUND(amount,2))", "decimal(22,2)", 302),
        ("ROUND(MAX(amount),2)", "decimal(12,2)", 201),
        ("COUNT(*) + 1", "int64", 4),
        ("AVG(amount) + 1", "decimal(27,7)", 25050000),
        ("COUNT(*) / 100", "decimal(23,4)", 300),
        ("COUNT(*) * -0.01", "decimal(21,2)", -3),
        ("SUM(amount) + 0.0001", "decimal(24,4)", 30101),
        ("2 - COUNT(*)", "int64", -1),
        ("COALESCE(0, SUM(amount))", "decimal(22,3)", 0),
        (
            "CASE WHEN MAX(amount) IS NOT NULL THEN MAX(amount) ELSE 0 END",
            "decimal(12,3)",
            2005,
        ),
        ("CASE WHEN COUNT(*) > 0 THEN 1 END", "int64", 1),
        ("COALESCE(COUNT(*) / 0, 1)", "decimal(23,4)", 10000),
    ] {
        let plan = compile_with_source(&formula(expr)?, table.clone())?;
        assert_eq!(plan.output_schema()[0].data_type, tag, "{expr}");
        assert_eq!(coefficients(&plan).await?, [[Some(expected)]], "{expr}");
    }
    Ok(())
}

#[tokio::test]
async fn aggregate_scalars_choose_results() -> TestResult {
    let input = formula(
        "CASE WHEN SUM(amount) > 0 THEN NULL WHEN SUM(amount) IS NULL OR NOT (COUNT(*) > 0) THEN -1 WHEN 0 >= SUM(amount) AND COUNT(amount) > 0 THEN 2 ELSE 3 END",
    )?;
    for (values, expected) in [
        (vec![Some(1)], None),
        (vec![None], Some(-1)),
        (vec![], Some(-1)),
        (vec![Some(-1)], Some(2)),
    ] {
        let plan = compile_with_source(&input, amounts(12, 3, &values)?)?;
        assert_eq!(coefficients(&plan).await?, [[expected]]);
    }
    let table = amounts(12, 3, &[Some(1005)])?;
    for expr in [
        "CASE WHEN COUNT(*) > 0 THEN COUNT(*) ELSE COUNT(*) + 9223372036854775807 END",
        "COALESCE(NULL, COUNT(*), COUNT(*) + 9223372036854775807)",
    ] {
        let plan = compile_with_source(&formula(expr)?, table.clone())?;
        assert_eq!(coefficients(&plan).await?, [[Some(1)]]);
    }
    let plan = compile_with_source(&formula("COUNT(*) + 9223372036854775807")?, table)?;
    let error = execute(&plan).await.err().ok_or("未报告溢出")?;
    assert!(error.to_string().to_lowercase().contains("overflow"));
    Ok(())
}

#[test]
fn rejects_invalid_aggregate_scalars() -> TestResult {
    for (expr, code) in [
        ("1 + 2", ErrorCode::UnsupportedSyntax),
        ("COALESCE(0, NULL)", ErrorCode::UnsupportedSyntax),
        ("ROUND(SUM(amount), COUNT(*))", ErrorCode::UnsupportedSyntax),
        (
            "CASE WHEN COUNT(*) > 0 THEN 0 ELSE amount END",
            ErrorCode::UnsupportedSyntax,
        ),
        (
            "CASE WHEN COUNT(*) = 0 THEN 1 ELSE SUM(missing) END",
            ErrorCode::UnknownField,
        ),
        ("ROUND(COUNT(*), 0)", ErrorCode::TypeError),
        ("ROUND(SUM(amount), 4)", ErrorCode::TypeError),
        ("COALESCE(SUM(amount), 0.0001)", ErrorCode::TypeError),
        ("COALESCE(SUM(amount), COUNT(*))", ErrorCode::TypeError),
        ("CASE WHEN COUNT(*) > 0 THEN NULL END", ErrorCode::TypeError),
        ("SUM(amount) * 1e2", ErrorCode::TypeError),
        ("COUNT(*) + 9223372036854775808", ErrorCode::TypeError),
    ] {
        let mut input = formula(expr)?;
        input.query = "SELECT MEASURE(priced) AS priced FROM sales_metrics".into();
        assert_failure(
            compile(&input),
            code,
            Stage::Definition,
            "/metric_view/definition/measures/0/expr",
        );
    }
    Ok(())
}
