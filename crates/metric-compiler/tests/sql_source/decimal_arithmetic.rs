use super::decimal_semantics::{amounts, coefficients, payments};
use super::*;
use datafusion::arrow::array::Decimal128Array;

fn expression(tag: &str, value: &str) -> TestResult<CompileRequest> {
    let mut input = payments(tag, "payments", "amount")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(amount)", &format!("SUM({value})"));
    Ok(input)
}

#[tokio::test]
async fn computes_decimal_rows() -> TestResult {
    let mut input = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/decimal_arithmetic.json"
    ))?;
    let prices = Decimal128Array::from(vec![Some(1005), Some(1005), Some(-1005), None])
        .with_precision_and_scale(12, 3)?;
    let batch = RecordBatch::try_from_iter_with_nullable([
        ("amount", Arc::new(prices) as _, true),
        (
            "quantity",
            Arc::new(Int64Array::from(vec![1, 2, 1, 7])) as _,
            false,
        ),
    ])?;
    let table: Arc<dyn TableProvider> =
        Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    for source in ["SELECT amount, quantity FROM payments", "payments"] {
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("SELECT amount, quantity FROM payments", source);
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(
            coefficients(&plan).await?,
            [[Some(85), Some(3015), Some(2995)]]
        );
    }
    for (value, tag, expected) in [
        ("amount + 1", "decimal(33,3)", 4005),
        ("+amount - 0.0100", "decimal(24,4)", 9750),
        ("-.05 * (-amount)", "decimal(24,5)", 5025),
        ("amount * amount", "decimal(34,6)", 3030075),
        ("amount + ROUND(amount, 2)", "decimal(24,3)", 2015),
        (
            "CASE WHEN amount > 0 THEN amount * .5 END",
            "decimal(23,4)",
            10050,
        ),
        ("COALESCE(NULL, amount * 2)", "decimal(38,3)", 2010),
    ] {
        let input = expression("decimal(12,3)", value)?;
        let table = amounts(12, 3, &[Some(1005), Some(-1005), None, Some(1005)])?;
        let plan = compile_with_source(&input, table)?;
        assert_eq!(plan.output_schema()[0].data_type, tag, "{value}");
        assert_eq!(coefficients(&plan).await?, [[Some(expected)]], "{value}");
    }
    Ok(())
}

#[tokio::test]
async fn checks_decimal_steps() -> TestResult {
    let maximum = 10_i128.pow(38) - 1;
    for bound in [maximum, -maximum] {
        let input = expression("decimal(38,0)", "amount * 1")?;
        let values = [Some(bound), Some(bound), Some(-bound)];
        let plan = compile_with_source(&input, amounts(38, 0, &values)?)?;
        assert_eq!(coefficients(&plan).await?, [[Some(bound)]]);
        for (value, extra) in [
            ("(amount + amount) - amount", None),
            ("amount * amount", None),
            ("amount * 1", Some(bound.signum())),
        ] {
            let input = expression("decimal(38,0)", value)?;
            compile(&input)?;
            let plan = compile_with_source(&input, amounts(38, 0, &[Some(bound), extra])?)?;
            let error = execute(&plan).await.err().ok_or("未报告越界")?;
            let message = error.to_string().to_lowercase();
            assert!(
                message.contains("precision") || message.contains("overflow"),
                "{message}"
            );
        }
    }
    let input = expression("decimal(38,38)", "amount * -1")?;
    for values in [vec![], vec![None], vec![Some(maximum)]] {
        let plan = compile_with_source(&input, amounts(38, 38, &values)?)?;
        assert_eq!(plan.output_schema()[0].data_type, "decimal(38,38)");
        assert_eq!(
            coefficients(&plan).await?,
            [[values.first().copied().flatten().map(|value| -value)]]
        );
    }
    Ok(())
}

#[test]
fn rejects_invalid_decimal_operations() -> TestResult {
    for value in [
        "amount / 1",
        "1 % amount",
        "amount + TRUE",
        "amount - '1'",
        "amount * 1e2",
        "amount * .1",
        "amount + 12345678901234567890123456789012345678.0",
        "COALESCE(amount + 1, 0)",
    ] {
        let mut input = expression("decimal(38,38)", value)?;
        input.query = "SELECT price FROM sales_metrics GROUP BY price".into();
        assert_failure(
            compile(&input),
            ErrorCode::TypeError,
            Stage::Definition,
            "/metric_view/definition/measures/0/expr",
        );
    }
    Ok(())
}
