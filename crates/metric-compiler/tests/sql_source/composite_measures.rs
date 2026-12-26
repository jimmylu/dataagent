use super::decimal_semantics::{amounts, coefficients, payments};
use super::*;

const PATH: &str = "/metric_view/definition/measures/0/expr";
const TOTAL: &str = "SELECT MEASURE(total) AS value FROM sales_metrics";

fn formula(expression: &str) -> TestResult<CompileRequest> {
    let mut input = payments("int64", "payments", "amount")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(amount)", &format!("|-\n      {expression}"));
    Ok(input)
}

fn integers(values: &[Option<i64>]) -> TestResult<Arc<dyn TableProvider>> {
    let batch = RecordBatch::try_from_iter_with_nullable([(
        "amount",
        Arc::new(Int64Array::from(values.to_vec())) as _,
        true,
    )])?;
    Ok(Arc::new(MemTable::try_new(
        batch.schema(),
        vec![vec![batch]],
    )?))
}

#[tokio::test]
async fn computes_profit_and_weighted_price_at_query_grain() -> TestResult {
    let batch = RecordBatch::try_from_iter_with_nullable([
        (
            "bucket",
            Arc::new(Int64Array::from(vec![1, 1, 2, 2])) as _,
            false,
        ),
        (
            "price",
            Arc::new(Int64Array::from(vec![10, 20, 5, 100])) as _,
            true,
        ),
        (
            "quantity",
            Arc::new(Int64Array::from(vec![1, 2, 7, 10])) as _,
            true,
        ),
        (
            "cost",
            Arc::new(Int64Array::from(vec![4, 9, 10, -1])) as _,
            false,
        ),
    ])?;
    let table: Arc<dyn TableProvider> =
        Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    for (source, capability) in [
        ("items", ASSET_CAPABILITY),
        (
            "SELECT bucket, price, quantity, cost FROM items",
            SQL_CAPABILITY,
        ),
    ] {
        let mut input = global_request(source, "price", "cost >= 0")?;
        input.catalog = serde_json::from_value(json!({"tables":[{"name":"items","columns":[
            {"name":"bucket","type":"int64","nullable":false},
            {"name":"price","type":"int64","nullable":true},
            {"name":"quantity","type":"int64","nullable":true},
            {"name":"cost","type":"int64","nullable":false}
        ]}]}))?;
        input.metric_view.definition = format!(
            "version: 0.1
source: {source}
filter: cost >= 0
dimensions: [{{name: category, expr: bucket}}]
measures:
  - name: profit
    expr: SUM(price * quantity) - SUM(cost)
  - name: weighted_price
    expr: SUM(price * quantity) / SUM(quantity)
"
        );
        let measures = "MEASURE(profit) AS profit, MEASURE(weighted_price) AS price";
        input.query = format!(
            "SELECT category, {measures} FROM sales_metrics GROUP BY category ORDER BY price DESC"
        );
        let plan = compile_with_source(&input, Arc::clone(&table))?;
        assert_eq!(plan.response().capability_set, capability);
        assert_eq!(
            serde_json::to_value(plan.output_schema())?,
            json!([
                {"name":"category","type":"int64","nullable":false},
                {"name":"profit","type":"int64","nullable":true},
                {"name":"price","type":"decimal(23,4)","nullable":true}
            ])
        );
        assert_eq!(
            coefficients(&plan).await?,
            [
                [Some(1), Some(37), Some(166667)],
                [Some(2), Some(25), Some(50000)],
            ]
        );
        input.query = input
            .query
            .replace("GROUP BY", "WHERE category = 2 GROUP BY")
            + " LIMIT 1";
        let filtered = compile_with_source(&input, Arc::clone(&table))?;
        assert_eq!(
            coefficients(&filtered).await?,
            [[Some(2), Some(25), Some(50000)]]
        );
        input.query = format!("SELECT {measures} FROM sales_metrics");
        let global = compile_with_source(&input, Arc::clone(&table))?;
        assert_eq!(coefficients(&global).await?, [[Some(62), Some(85000)]]);
    }
    Ok(())
}

#[tokio::test]
async fn handles_zero_null_empty_and_precedence() -> TestResult {
    let values = integers(&[Some(4), Some(-4), None])?;
    for (expression, expected, nullable) in [
        ("MAX(amount) / SUM(amount)", None, true),
        ("COUNT(*) / (COUNT(*) - COUNT(*))", None, true),
        ("COUNT(*) - COUNT(amount) * COUNT(*)", Some(-3), false),
        ("(COUNT(*) - COUNT(amount)) * COUNT(*)", Some(3), false),
        ("COUNT(*) + COUNT(DISTINCT amount)", Some(5), false),
    ] {
        let plan = compile_with_source(&formula(expression)?, Arc::clone(&values))?;
        assert_eq!(plan.output_schema()[0].nullable, nullable);
        assert_eq!(coefficients(&plan).await?, [[expected]], "{expression}");
    }
    let mut input = formula("SUM(amount) / COUNT(amount)")?;
    for table in [integers(&[])?, integers(&[None])?] {
        let plan = compile_with_source(&input, table)?;
        assert_eq!(coefficients(&plan).await?, [[None]]);
    }
    let values = integers(&[Some(5), None])?;
    let priced = compile_with_source(&input, Arc::clone(&values))?;
    let all = compile_with_source(&formula("SUM(amount) / COUNT(*)")?, values)?;
    assert_eq!(coefficients(&priced).await?, [[Some(50000)]]);
    assert_eq!(coefficients(&all).await?, [[Some(25000)]]);
    input.query = "SELECT price, MEASURE(total) AS mean FROM sales_metrics GROUP BY price".into();
    let empty = compile_with_source(&input, integers(&[])?)?;
    assert!(coefficients(&empty).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn shares_aggregates_and_recomputes_distinct_counts() -> TestResult {
    let mut input = grouped_request("LEFT JOIN")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(net)", "SUM(net) / COUNT(DISTINCT area)")
        .replace("COUNT(*)", "MAX(net) - MIN(net)")
        .replace("COUNT(net)", "SUM(net) + SUM(net)")
        .replace("expr: area", "expr: 'COALESCE(net / 10, -1)'");
    input.query = "SELECT MEASURE(revenue) AS ratio, MEASURE(priced) AS twice,
        MEASURE(orders) AS spread, MEASURE(revenue) AS repeated FROM sales_metrics"
        .into();
    let production = compile(&input)?;
    assert_no_join_scans(&production).await?;
    let mut nodes = vec![production.logical_plan()];
    let mut counts = Vec::new();
    while let Some(node) = nodes.pop() {
        if let LogicalPlan::Aggregate(aggregate) = node {
            counts.push(aggregate.aggr_expr.len());
        }
        nodes.extend(node.inputs());
    }
    assert_eq!(counts, [4]);
    let providers = join_inputs(CUSTOMER_ROWS)?;
    let plan = compile_with_sources(&input, &providers)?;
    assert_eq!(
        coefficients(&plan).await?,
        [[Some(210000), Some(84), Some(15), Some(210000)]]
    );
    input.query = "SELECT region, MEASURE(revenue) AS ratio FROM sales_metrics GROUP BY region ORDER BY region".into();
    let grouped = compile_with_sources(&input, &providers)?;
    assert_eq!(
        coefficients(&grouped).await?,
        [
            [Some(-1), None],
            [Some(0), None],
            [Some(1), Some(100000)],
            [Some(2), Some(200000)]
        ]
    );
    Ok(())
}

#[tokio::test]
async fn checks_decimal_precision_and_ratio_rounding() -> TestResult {
    for (numerator, denominator, expected) in [
        (1, 32, 313_i128),
        (1, -32, -313),
        (1, 20001, 0),
        (i64::MAX, 1, i128::from(i64::MAX) * 10000),
        (i64::MIN, -1, -i128::from(i64::MIN) * 10000),
        (1, i64::MIN, 0),
    ] {
        let expression = if numerator < denominator {
            "MIN(amount) / MAX(amount)"
        } else {
            "MAX(amount) / MIN(amount)"
        };
        let plan = compile_with_source(
            &formula(expression)?,
            integers(&[Some(numerator), Some(denominator)])?,
        )?;
        assert_eq!(coefficients(&plan).await?, [[Some(expected)]]);
    }
    for (expression, tag, expected) in [
        ("SUM(amount) / COUNT(*)", "decimal(36,7)", 15000000),
        ("MAX(amount) - MIN(amount)", "decimal(23,3)", 1000),
        ("SUM(amount) + MAX(amount)", "decimal(33,3)", 5000),
        ("AVG(amount) - AVG(amount)", "decimal(27,7)", 0),
    ] {
        let mut input = formula(expression)?;
        input.catalog.tables[0].columns[0].data_type = "decimal(22,3)".into();
        let plan = compile_with_source(&input, amounts(22, 3, &[Some(1000), Some(2000)])?)?;
        assert_eq!(plan.output_schema()[0].data_type, tag);
        assert_eq!(coefficients(&plan).await?, [[Some(expected)]]);
    }
    let mut input = formula("SUM(amount) / COUNT(*)")?;
    input.catalog.tables[0].columns[0].data_type = "decimal(38,38)".into();
    for value in [-1, 1] {
        let plan = compile_with_source(&input, amounts(38, 38, &[Some(value), Some(0)])?)?;
        assert_eq!(plan.output_schema()[0].data_type, "decimal(38,38)");
        assert_eq!(coefficients(&plan).await?, [[Some(value)]]);
    }
    let mut input = formula("MAX(amount) + MIN(amount)")?;
    input.catalog.tables[0].columns[0].data_type = "decimal(38,0)".into();
    let plan = compile_with_source(&input, amounts(38, 0, &[Some(10_i128.pow(38) - 1)])?)?;
    let error = execute(&plan).await.err().ok_or("Decimal 组合未检查精度")?;
    let message = error.to_string().to_lowercase();
    assert!(
        message.contains("overflow") || message.contains("precision"),
        "{message}"
    );
    Ok(())
}

#[tokio::test]
async fn propagates_errors_at_each_stage() -> TestResult {
    let table = integers(&[Some(i64::MAX), Some(1)])?;
    for (expression, kind) in [
        (
            "SUM(amount / (amount - amount)) + COUNT(*)",
            "divide by zero",
        ),
        ("SUM(amount * amount) - COUNT(*)", "overflow"),
        ("SUM(amount) / COUNT(*)", "cast"),
        ("MAX(amount) + MIN(amount)", "overflow"),
        ("MAX(amount) * COUNT(*)", "overflow"),
    ] {
        let mut input = formula(expression)?;
        input.query = "SELECT MEASURE(priced) AS priced FROM sales_metrics".into();
        let unused = compile_with_source(&input, Arc::clone(&table))?;
        assert_eq!(global_row(&unused).await?, [2]);
        input.query = TOTAL.into();
        let plan = compile_with_source(&input, Arc::clone(&table))?;
        let error = execute(&plan).await.err().ok_or(expression)?;
        let message = error.to_string().to_lowercase();
        assert!(message.contains(kind), "{expression}: {message}");
        if kind == "cast" {
            assert!(
                message.contains("overflow") || message.contains("out of range"),
                "{message}"
            );
        }
    }
    Ok(())
}

#[test]
fn enforces_composite_scope_and_limits() -> TestResult {
    compile(&formula("SUM(amount) + MEASURE(priced)")?)?;
    assert_failure(
        compile(&formula("SUM(amount) + MEASURE(total)")?),
        ErrorCode::InvalidDefinition,
        Stage::Definition,
        PATH,
    );
    for (code, expressions) in [
        (
            ErrorCode::UnsupportedSyntax,
            &[
                "SUM(amount) + amount",
                "SUM(amount) + MEASURE(priced + 1)",
                "SUM(amount) / total",
                "SUM(amount) + SUM(MAX(amount))",
                "SUM(amount) + MEASURE(DISTINCT total)",
                "SUM(amount) % COUNT(*)",
                "COUNT(*) + COUNT(*) OVER ()",
                "COALESCE(SUM(amount))",
            ][..],
        ),
        (
            ErrorCode::TypeError,
            &[
                "AVG(amount) + COUNT(*)",
                "SUM(amount) - AVG(amount)",
                "AVG(amount) * COUNT(*)",
            ],
        ),
        (ErrorCode::UnknownField, &["SUM(amount) + SUM(missing)"]),
    ] {
        for expression in expressions {
            let mut input = formula(expression)?;
            input.query = "SELECT MEASURE(priced) AS priced FROM sales_metrics".into();
            assert_failure(compile(&input), code, Stage::Definition, PATH);
        }
    }
    let mut input = formula("MAX(amount) - MIN(ROUND(amount, 2))")?;
    input.catalog.tables[0].columns[0].data_type = "decimal(22,3)".into();
    assert_failure(
        compile(&input),
        ErrorCode::TypeError,
        Stage::Definition,
        PATH,
    );
    let chain = |count| format!("SUM(amount){}", " + SUM(amount)".repeat(count));
    let sized = |bytes: usize| {
        let expr = "SUM(amount) / COUNT(*)";
        format!("{expr}/*{}*/", "x".repeat(bytes - expr.len() - 4))
    };
    for expression in [chain(62), sized(16384)] {
        compile(&formula(&expression)?)?;
    }
    for expression in [chain(63), sized(16385)] {
        assert_failure(
            compile(&formula(&expression)?),
            ErrorCode::ResourceLimit,
            Stage::Request,
            PATH,
        );
    }
    let mut input = formula("SUM(amount) - COUNT(*)")?;
    input.query = "SELECT MEASURE(total) + MEASURE(priced) AS value FROM sales_metrics".into();
    assert_failure(
        compile(&input),
        ErrorCode::InvalidMeasure,
        Stage::QueryBind,
        "/query",
    );
    Ok(())
}
