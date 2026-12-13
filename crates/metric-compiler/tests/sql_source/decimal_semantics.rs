use super::*;
use datafusion::arrow::array::Decimal128Array;

const TOTAL: &str = "SELECT MEASURE(total) AS total FROM sales_metrics";
const MEASURE_PATH: &str = "/metric_view/definition/measures/0/expr";

pub(super) fn payments(tag: &str, source: &str, column: &str) -> TestResult<CompileRequest> {
    let definition = format!(
        "version: 0.1
source: {source}
dimensions:
  - name: price
    expr: {column}
measures:
  - name: total
    expr: SUM({column})
  - name: lowest
    expr: MIN({column})
  - name: highest
    expr: MAX({column})
  - name: priced
    expr: COUNT({column})
  - name: prices
    expr: COUNT(DISTINCT {column})
"
    );
    Ok(serde_json::from_value(json!({
        "input_dialect": "postgresql",
        "semantic_profile": SEMANTIC_PROFILE,
        "metric_view": {"name":"sales_metrics","definition":definition},
        "catalog": {"tables":[{"name":"payments","columns":[
            {"name":"amount","type":tag,"nullable":true}
        ]}]},
        "query": TOTAL
    }))?)
}

pub(super) fn amounts(
    precision: u8,
    scale: i8,
    values: &[Option<i128>],
) -> TestResult<Arc<dyn TableProvider>> {
    let array =
        Decimal128Array::from(values.to_vec()).with_precision_and_scale(precision, scale)?;
    array.validate_decimal_precision(precision)?;
    let batch = RecordBatch::try_from_iter_with_nullable([("amount", Arc::new(array) as _, true)])?;
    Ok(Arc::new(MemTable::try_new(
        batch.schema(),
        vec![vec![batch]],
    )?))
}

pub(super) async fn coefficients(plan: &CompiledQuery) -> TestResult<Vec<Vec<Option<i128>>>> {
    let mut rows = Vec::new();
    for batch in execute(plan).await? {
        assert_eq!(
            batch.schema().fields(),
            plan.logical_plan().schema().fields()
        );
        for index in 0..batch.num_rows() {
            let mut row = Vec::new();
            for column in batch.columns() {
                row.push(match ScalarValue::try_from_array(column, index)? {
                    ScalarValue::Decimal128(value, ..) => value,
                    ScalarValue::Int64(value) => value.map(i128::from),
                    other => return Err(format!("结果类型错误 {other:?}").into()),
                });
            }
            rows.push(row);
        }
    }
    Ok(rows)
}

#[test]
fn checks_decimal_types_and_provider_schema() -> TestResult {
    for (precision, scale) in [(1, 0), (1, 1), (38, 9), (38, 38)] {
        let tag = format!("decimal({precision},{scale})");
        let mut input = payments(&tag, "payments", "amount")?;
        input.query = "SELECT price FROM sales_metrics GROUP BY price".into();
        let plan = compile_with_source(&input, amounts(precision, scale, &[])?)?;
        assert_eq!(plan.output_schema()[0].data_type, tag);
        assert_eq!(
            plan.logical_plan().schema().field(0).data_type(),
            &DataType::Decimal128(precision, scale)
        );
    }
    let input = payments("decimal(38,9)", "payments", "amount")?;
    assert_failure(
        compile_with_source(&input, amounts(38, 8, &[])?),
        ErrorCode::InvalidRequest,
        Stage::Request,
        "/catalog/tables/0/columns",
    );
    for tag in [
        "decimal",
        "decimal(0,0)",
        "decimal(39,0)",
        "decimal(8,-1)",
        "decimal(2,3)",
        "decimal(8, 2)",
        "decimal(08,2)",
        "decimal(8,02)",
        "decimal(+8,2)",
        "decimal(8,+2)",
        "DECIMAL(8,2)",
        "decimal(8)",
        "decimal(8,2,0)",
        "decimal(8,2)x",
    ] {
        assert_failure(
            compile(&payments(tag, "payments", "amount")?),
            ErrorCode::UnsupportedType,
            Stage::Catalog,
            "/catalog/tables/0/columns/0/type",
        );
    }
    Ok(())
}

#[tokio::test]
async fn aggregates_exact_values_for_both_sources() -> TestResult {
    let large = 9_007_199_254_740_993_125_i128;
    let table = amounts(22, 3, &[Some(large), Some(large), Some(-1250), None])?;
    for (source, column, capability) in [
        ("payments", "amount", ASSET_CAPABILITY),
        ("SELECT amount AS net FROM payments", "net", SQL_CAPABILITY),
    ] {
        let mut input = payments("decimal(22,3)", source, column)?;
        input.query = "SELECT MEASURE(total) AS total, MEASURE(lowest) AS low,
            MEASURE(highest) AS high, MEASURE(priced) AS priced, MEASURE(prices) AS prices
            FROM sales_metrics"
            .into();
        let production = compile(&input)?;
        assert_eq!(production.response().capability_set, capability);
        let mut nodes = vec![production.logical_plan()];
        let mut scans = Vec::new();
        while let Some(node) = nodes.pop() {
            if let LogicalPlan::TableScan(scan) = node {
                let provider = source_as_provider(&scan.source)?;
                let source = provider
                    .downcast_ref::<SchemaOnlySource>()
                    .ok_or("缺少无数据来源")?;
                scans.push(source.scan_count());
            }
            nodes.extend(node.inputs());
        }
        assert_eq!(scans, [0]);
        let plan = compile_with_source(&input, Arc::clone(&table))?;
        assert_eq!(production.output_schema(), plan.output_schema());
        assert_eq!(
            serde_json::to_value(plan.output_schema())?,
            json!([
                {"name":"total","type":"decimal(32,3)","nullable":true},
                {"name":"low","type":"decimal(22,3)","nullable":true},
                {"name":"high","type":"decimal(22,3)","nullable":true},
                {"name":"priced","type":"int64","nullable":false},
                {"name":"prices","type":"int64","nullable":false}
            ])
        );
        assert_eq!(
            coefficients(&plan).await?,
            [[
                Some(18_014_398_509_481_985_000),
                Some(-1250),
                Some(large),
                Some(3),
                Some(2)
            ]]
        );
        for empty in [amounts(22, 3, &[])?, amounts(22, 3, &[None])?] {
            let plan = compile_with_source(&input, empty)?;
            assert_eq!(
                coefficients(&plan).await?,
                [[None, None, None, Some(0), Some(0)]]
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn rounds_before_grouping_and_summing() -> TestResult {
    let mut input = payments("decimal(4,3)", "payments", "amount")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("expr: amount", "expr: ROUND(amount, 2)")
        .replace("SUM(amount)", "SUM(ROUND(amount, 2))");
    input.query =
        "SELECT price, MEASURE(total) AS total FROM sales_metrics GROUP BY price ORDER BY price"
            .into();
    let values = [
        Some(-1245),
        Some(-1244),
        Some(1244),
        Some(1245),
        Some(1245),
        Some(9995),
        None,
    ];
    let plan = compile_with_source(&input, amounts(4, 3, &values)?)?;
    assert_eq!(plan.output_schema()[0].data_type, "decimal(4,2)");
    assert_eq!(plan.output_schema()[1].data_type, "decimal(14,2)");
    assert_eq!(
        coefficients(&plan).await?,
        [
            [Some(-125), Some(-125)],
            [Some(-124), Some(-124)],
            [Some(124), Some(124)],
            [Some(125), Some(250)],
            [Some(1000), Some(1000)],
            [None, None]
        ]
    );
    let empty = compile_with_source(&input, amounts(4, 3, &[])?)?;
    assert!(coefficients(&empty).await?.is_empty());
    input.query = TOTAL.into();
    let pair = amounts(4, 3, &[Some(1245), Some(1245)])?;
    let rounded = compile_with_source(&input, Arc::clone(&pair))?;
    assert_eq!(coefficients(&rounded).await?, [[Some(250)]]);
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(ROUND(amount, 2))", "SUM(amount)");
    let exact = compile_with_source(&input, pair)?;
    assert_eq!(coefficients(&exact).await?, [[Some(2490)]]);

    let mut fractional = payments("decimal(38,38)", "payments", "amount")?;
    fractional.metric_view.definition = fractional
        .metric_view
        .definition
        .replace("expr: amount", "expr: ROUND(amount, 0)");
    fractional.query = "SELECT price FROM sales_metrics GROUP BY price ORDER BY price".into();
    let half = 10_i128.pow(38) / 2;
    let values = [Some(-half), Some(half - 1), Some(half)];
    let plan = compile_with_source(&fractional, amounts(38, 38, &values)?)?;
    assert_eq!(
        coefficients(&plan).await?,
        [[Some(-1)], [Some(0)], [Some(1)]]
    );
    Ok(())
}

#[tokio::test]
async fn compares_fixed_point_literals_exactly() -> TestResult {
    let mut input = payments(
        "decimal(24,3)",
        "SELECT amount AS net FROM payments WHERE -1.2500 <= amount",
        "net",
    )?;
    input.metric_view.definition = input.metric_view.definition.replace(
        "SUM(net)",
        "SUM(CASE WHEN net <> 90071992547409930000.002 THEN COALESCE(NULL, net) END)",
    );
    input
        .metric_view
        .definition
        .push_str("filter: net <= 90071992547409930000.003\n");
    let base = 90_071_992_547_409_930_000_000_i128;
    let values = [
        Some(-1251),
        Some(-1250),
        Some(base + 1),
        Some(base + 2),
        Some(base + 3),
        Some(base + 4),
    ];
    for (condition, expected) in [
        ("price < 0", -1250),
        ("price >= 90071992547409930000.002", base + 3),
        ("90071992547409930000.0010 = price", base + 1),
    ] {
        input.query = format!("{TOTAL} WHERE {condition}");
        let plan = compile_with_source(&input, amounts(24, 3, &values)?)?;
        assert_eq!(coefficients(&plan).await?, [[Some(expected)]]);
    }
    let mut units = payments("decimal(1,0)", "payments", "amount")?;
    units.query = format!("{TOTAL} WHERE price = .0");
    let plan = compile_with_source(&units, amounts(1, 0, &[Some(0), Some(1)])?)?;
    assert_eq!(coefficients(&plan).await?, [[Some(0)]]);
    Ok(())
}

#[tokio::test]
async fn checks_final_precision_after_cancellation() -> TestResult {
    let mut input = payments("decimal(38,9)", "payments", "amount")?;
    let maximum = 10_i128.pow(38) - 1;
    for bound in [maximum, -maximum] {
        input.query = TOTAL.into();
        let values = [Some(bound), Some(bound), Some(-bound)];
        let plan = compile_with_source(&input, amounts(38, 9, &values)?)?;
        assert_eq!(plan.output_schema()[0].data_type, "decimal(38,9)");
        assert_eq!(coefficients(&plan).await?, [[Some(bound)]]);
        for (query, extra) in [
            (TOTAL, bound.signum()),
            (
                "SELECT price, MEASURE(total) AS total FROM sales_metrics GROUP BY price",
                bound,
            ),
        ] {
            input.query = query.into();
            let plan = compile_with_source(&input, amounts(38, 9, &[Some(bound), Some(extra)])?)?;
            let error = execute(&plan).await.err().ok_or("Decimal溢出未报错")?;
            let message = error.to_string().to_lowercase();
            assert!(
                message.contains("precision") || message.contains("overflow"),
                "{message}"
            );
        }
    }
    Ok(())
}

#[test]
fn rejects_lossy_literals_and_mixed_types() -> TestResult {
    let mut joined = grouped_request("LEFT JOIN")?;
    joined.catalog.tables[0].columns[0].data_type = "decimal(8,2)".into();
    joined.catalog.tables[1].columns[0].data_type = "decimal(8,2)".into();
    compile(&joined)?;
    for tag in ["decimal(9,2)", "decimal(8,3)", "int64"] {
        joined.catalog.tables[1].columns[0].data_type = tag.into();
        assert_failure(
            compile(&joined),
            ErrorCode::TypeError,
            Stage::Definition,
            SOURCE_PATH,
        );
    }
    let mut input = payments("decimal(5,2)", "payments", "amount")?;
    for number in ["1000", "-1000.00", "0.001", "1e2", "'1.00'"] {
        input.query = format!("{TOTAL} WHERE price = {number}");
        assert_failure(compile(&input), ErrorCode::TypeError, Stage::Plan, "/query");
    }
    input.query = TOTAL.into();
    let original = input.metric_view.definition.clone();
    for expression in [
        "amount + 1",
        "COALESCE(amount, 0)",
        "COALESCE(amount, ROUND(amount,1))",
        "ROUND(amount,3)",
        "ROUND(amount,-1)",
        "ROUND(1,0)",
        "CASE WHEN amount > 0.001 THEN amount END",
    ] {
        input.metric_view.definition =
            original.replace("SUM(amount)", &format!("SUM({expression})"));
        assert_failure(
            compile(&input),
            ErrorCode::TypeError,
            Stage::Definition,
            MEASURE_PATH,
        );
    }
    for expression in [
        "ROUND(amount)",
        "ROUND(amount,amount)",
        "ROUND(DISTINCT amount,1)",
    ] {
        input.metric_view.definition =
            original.replace("SUM(amount)", &format!("SUM({expression})"));
        assert_failure(
            compile(&input),
            ErrorCode::UnsupportedSyntax,
            Stage::Definition,
            MEASURE_PATH,
        );
    }
    Ok(())
}
