use super::decimal_semantics::{amounts, coefficients, payments};
use super::*;
use datafusion::arrow::array::Decimal128Array;

pub(super) fn sales() -> TestResult<Arc<dyn TableProvider>> {
    let amounts = Decimal128Array::from(vec![
        Some(1000),
        Some(2000),
        Some(7000),
        Some(1000),
        Some(-1000),
        None,
    ])
    .with_precision_and_scale(12, 3)?;
    let costs =
        Decimal128Array::from(vec![1000, 1000, 2000, 0, 0, 0]).with_precision_and_scale(12, 3)?;
    let batch = RecordBatch::try_from_iter_with_nullable([
        (
            "bucket",
            Arc::new(Int64Array::from(vec![1, 1, 2, 3, 3, 4])) as _,
            false,
        ),
        ("amount", Arc::new(amounts) as _, true),
        ("cost", Arc::new(costs) as _, true),
    ])?;
    Ok(Arc::new(MemTable::try_new(
        batch.schema(),
        vec![vec![batch]],
    )?))
}

#[tokio::test]
async fn decimal_ratios_at_query_grain() -> TestResult {
    let table = sales()?;
    let select = "SELECT bucket, amount, cost FROM sales";
    for source in [select, "sales"] {
        let mut input = CompileRequest::from_json(include_bytes!(
            "../../../metric-cli/tests/fixtures/decimal_ratios.json"
        ))?;
        input.metric_view.definition = input.metric_view.definition.replace(select, source);
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(
            coefficients(&plan).await?,
            [
                [Some(1), Some(333333)],
                [Some(2), Some(714286)],
                [Some(3), None],
                [Some(4), None]
            ]
        );
        input.query = "SELECT MEASURE(margin) AS margin FROM sales_metrics".into();
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(coefficients(&plan).await?, [[Some(600000)]]);
        input.query.push_str(" WHERE category > 4");
        let plan = compile_with_source(&input, table.clone())?;
        assert_eq!(coefficients(&plan).await?, [[None]]);
    }
    Ok(())
}

#[tokio::test]
async fn decimal_ratios_check_precision() -> TestResult {
    let mut input = payments("int64", "payments", "amount")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(amount)", "SUM(amount) / AVG(amount)");
    let batch = RecordBatch::try_from_iter_with_nullable([(
        "amount",
        Arc::new(Int64Array::from(vec![1, 2])) as _,
        true,
    )])?;
    let table = MemTable::try_new(batch.schema(), vec![vec![batch]])?;
    let plan = compile_with_source(&input, Arc::new(table))?;
    assert_eq!(coefficients(&plan).await?, [[Some(2000000)]]);
    let maximum = 10_i128.pow(38) - 1;
    for (scale, expression, values, expected) in [
        (0, "MIN(amount) / MAX(amount)", vec![1, 2000001], 0),
        (0, "MIN(amount) / MAX(amount)", vec![1, 2000000], 1),
        (0, "MIN(amount) / MAX(amount)", vec![-1, 2000000], -1),
        (0, "MAX(amount) / MIN(amount)", vec![1, -1999999], -1),
        (
            0,
            "MAX(amount) / MIN(amount)",
            vec![maximum, maximum],
            1000000,
        ),
        (
            0,
            "MAX(amount) / MIN(amount)",
            vec![maximum, 1000000],
            maximum,
        ),
        (38, "MAX(amount) / MIN(amount)", vec![1, 3], 3000000),
        (38, "COUNT(*) / MAX(amount)", vec![-maximum], -1000000),
        (
            38,
            "MIN(amount) / MAX(ROUND(amount, 0))",
            vec![1, maximum],
            0,
        ),
        (3, "COUNT(*) / AVG(amount)", vec![1250, 750], 2000000),
        (
            3,
            "COUNT(*) / (MAX(amount) / MIN(amount))",
            vec![1000, 3000],
            666667,
        ),
    ] {
        let mut input = payments(&format!("decimal(38,{scale})"), "payments", "amount")?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("SUM(amount)", expression);
        let values = values.into_iter().map(Some).collect::<Vec<_>>();
        let plan = compile_with_source(&input, amounts(38, scale, &values)?)?;
        assert_eq!(plan.output_schema()[0].data_type, "decimal(38,6)");
        assert!(plan.output_schema()[0].nullable);
        assert_eq!(
            coefficients(&plan).await?,
            [[Some(expected)]],
            "{expression}"
        );
    }
    for (scale, expression, values) in [
        (38, "COUNT(*) / MIN(amount)", vec![Some(-1)]),
        (
            38,
            "MAX(ROUND(amount, 0)) / MIN(amount)",
            vec![Some(1), Some(maximum)],
        ),
        (0, "MAX(amount) / MIN(amount)", vec![Some(1), Some(maximum)]),
    ] {
        let mut input = payments(&format!("decimal(38,{scale})"), "payments", "amount")?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("SUM(amount)", expression);
        let plan = compile_with_source(&input, amounts(38, scale, &values)?)?;
        let error = execute(&plan).await.err().ok_or("未报告商溢出")?;
        assert!(
            error.to_string().to_lowercase().contains("overflow"),
            "{error}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn decimal_ratios_scale_before_division() -> TestResult {
    let mut input = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/decimal_ratios.json"
    ))?;
    input.metric_view.definition = input.metric_view.definition.replace(
        "(SUM(amount) - SUM(cost)) / SUM(amount)",
        "MAX(amount) / MIN(cost)",
    );
    let columns = &mut input.catalog.tables[0].columns;
    columns[1].data_type = "decimal(38,0)".into();
    columns[2].data_type = "decimal(38,38)".into();
    let maximum = 10_i128.pow(38) - 1;
    for (amount, cost, expected) in [
        (Some(maximum), Some(0), Some(None)),
        (Some(maximum), None, Some(None)),
        (None, Some(1), Some(None)),
        (Some(1), Some(-maximum), Some(Some(-1000000))),
        (Some(maximum), Some(maximum), None),
    ] {
        let amounts = Decimal128Array::from(vec![amount]).with_precision_and_scale(38, 0)?;
        let costs = Decimal128Array::from(vec![cost]).with_precision_and_scale(38, 38)?;
        let batch = RecordBatch::try_from_iter_with_nullable([
            ("bucket", Arc::new(Int64Array::from(vec![1])) as _, false),
            ("amount", Arc::new(amounts) as _, true),
            ("cost", Arc::new(costs) as _, true),
        ])?;
        let table = MemTable::try_new(batch.schema(), vec![vec![batch]])?;
        let plan = compile_with_source(&input, Arc::new(table))?;
        if let Some(value) = expected {
            assert_eq!(coefficients(&plan).await?, [[Some(1), value]]);
        } else {
            let error = execute(&plan).await.err().ok_or("未报告扩位溢出")?;
            assert!(
                error.to_string().contains("Decimal ratio overflow"),
                "{error}"
            );
        }
    }
    Ok(())
}
