use super::decimal_semantics::{amounts, coefficients, payments};
use super::*;
use datafusion::physical_plan::aggregates::{AggregateExec, AggregateMode};
use datafusion::prelude::SessionConfig;

const MEAN: &str = "SELECT MEASURE(revenue) AS mean FROM sales_metrics";
const PATH: &str = "/metric_view/definition/measures/0/expr";

#[tokio::test]
async fn averages_filtered_expressions_for_both_sources() -> TestResult {
    for (source, column, capability) in [
        ("sales", "amount", ASSET_CAPABILITY),
        (
            "SELECT amount AS net, posted FROM sales",
            "net",
            SQL_CAPABILITY,
        ),
    ] {
        let mut input = global_request(source, column, "posted = TRUE")?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace(&format!("SUM({column})"), &format!("AvG({column})"))
            .replace("COUNT(*)", &format!("AVG(COALESCE({column}, 0))"))
            .replace(
                &format!("COUNT({column})"),
                &format!("AVG(CASE WHEN {column} >= 10 THEN {column} * 2 END)"),
            );
        input
            .metric_view
            .definition
            .push_str(&format!("dimensions: [{{name: price, expr: {column}}}]\n"));
        let query = input.query.clone();
        for (predicate, expected) in [
            ("", [Some(80000), Some(66667), Some(300000)]),
            ("WHERE price < 0", [Some(-20000), Some(-20000), None]),
            ("WHERE price IS NULL", [None, Some(0), None]),
            ("WHERE price > 20", [None, None, None]),
        ] {
            input.query = format!("{query} {predicate}");
            let plan = compile_with_source(&input, sales()?)?;
            assert_eq!(plan.response().capability_set, capability);
            assert!(
                plan.output_schema()
                    .iter()
                    .all(|field| { field.nullable && field.data_type == "decimal(23,4)" })
            );
            assert_eq!(
                coefficients(&plan).await?,
                [expected],
                "{source} {predicate}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn merges_unequal_partitions_by_count() -> TestResult {
    let mut input = global_request("sales", "amount", "posted = TRUE")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(amount)", "AVG(amount)");
    input
        .metric_view
        .definition
        .push_str("dimensions: [{name: bucket, expr: customer_id}]\n");
    let batch = |keys: Vec<i64>, values: Vec<Option<i64>>| {
        let posted = BooleanArray::from(vec![true; values.len()]);
        RecordBatch::try_from_iter_with_nullable([
            ("customer_id", Arc::new(Int64Array::from(keys)) as _, true),
            ("amount", Arc::new(Int64Array::from(values)) as _, true),
            ("posted", Arc::new(posted) as _, false),
        ])
    };
    let first = batch(vec![1, 3], vec![Some(10), None])?;
    let second = batch(vec![1, 1, 2, 1], vec![Some(0), Some(0), Some(0), None])?;
    let table: Arc<dyn TableProvider> = Arc::new(MemTable::try_new(
        first.schema(),
        vec![vec![first], vec![second]],
    )?);
    let plan = compile_with_source(&input, Arc::clone(&table))?;
    let context = SessionContext::new_with_config(SessionConfig::new().with_target_partitions(2));
    let physical = context
        .state()
        .create_physical_plan(plan.logical_plan())
        .await?;
    let mut nodes = vec![&physical];
    let mut modes = Vec::new();
    while let Some(node) = nodes.pop() {
        if let Some(aggregate) = node.downcast_ref::<AggregateExec>() {
            modes.push(*aggregate.mode());
        }
        nodes.extend(node.children());
    }
    assert_eq!(modes, [AggregateMode::Final, AggregateMode::Partial]);
    let batches = datafusion::physical_plan::collect(physical, context.task_ctx()).await?;
    let rows = batches
        .iter()
        .filter(|batch| batch.num_rows() > 0)
        .collect::<Vec<_>>();
    let [row] = rows.as_slice() else {
        return Err("全局均值缺少唯一结果批次".into());
    };
    assert_eq!(row.num_rows(), 1);
    assert_eq!(
        ScalarValue::try_from_array(row.column(0), 0)?,
        ScalarValue::Decimal128(Some(25000), 23, 4)
    );
    for (index, expected) in [(1, 6), (2, 4)] {
        assert_eq!(
            ScalarValue::try_from_array(row.column(index), 0)?,
            ScalarValue::Int64(Some(expected))
        );
    }
    input.query = "SELECT bucket, MEASURE(revenue) AS mean, MEASURE(priced) AS priced
        FROM sales_metrics GROUP BY bucket ORDER BY mean, bucket"
        .into();
    let grouped = compile_with_source(&input, Arc::clone(&table))?;
    assert_eq!(
        coefficients(&grouped).await?,
        [
            [Some(2), Some(0), Some(1)],
            [Some(1), Some(33333), Some(3)],
            [Some(3), None, Some(0)]
        ]
    );
    input.query = input.query.replace("GROUP BY", "WHERE bucket > 3 GROUP BY");
    let empty = compile_with_source(&input, table)?;
    assert!(coefficients(&empty).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn rounds_integer_averages_exactly() -> TestResult {
    let mut input = global_request("customers", "customer_id", "region IS NOT NULL")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(customer_id)", "AVG(customer_id)");
    input.query = MEAN.into();
    for (values, expected) in [
        (vec![i64::MAX; 2], i128::from(i64::MAX) * 10000),
        (vec![i64::MIN; 2], i128::from(i64::MIN) * 10000),
        (vec![i64::MAX, i64::MIN], -5000),
        (
            vec![9007199254740993, 9007199254740994],
            90071992547409935000,
        ),
        (vec![2, 0, 0], 6667),
        (vec![-2, 0, 0], -6667),
    ] {
        let rows = values
            .into_iter()
            .map(|value| (Some(value), "east"))
            .collect::<Vec<_>>();
        let plan = compile_with_source(&input, customer_table("customer_id", &rows)?)?;
        assert_eq!(coefficients(&plan).await?, [[Some(expected)]]);
    }
    for (count, expected) in [(32, 313), (33, 303), (19999, 1), (20001, 0)] {
        for sign in [-1, 1] {
            let mut rows = vec![(Some(0), "east"); count];
            rows[0].0 = Some(sign);
            let plan = compile_with_source(&input, customer_table("customer_id", &rows)?)?;
            assert_eq!(
                coefficients(&plan).await?,
                [[Some(i128::from(sign) * expected)]]
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn preserves_decimal_range_and_scale() -> TestResult {
    let maximum = 10_i128.pow(38) - 1;
    for (precision, scale, values, tag, expected) in [
        (
            22,
            3,
            vec![Some(1000), None, Some(0), Some(0)],
            "decimal(26,7)",
            Some(3333333),
        ),
        (
            36,
            2,
            vec![Some(1), Some(1), Some(0)],
            "decimal(38,4)",
            Some(67),
        ),
        (
            38,
            9,
            vec![Some(maximum); 2],
            "decimal(38,9)",
            Some(maximum),
        ),
        (
            38,
            0,
            vec![Some(-maximum); 2],
            "decimal(38,0)",
            Some(-maximum),
        ),
        (38, 38, vec![Some(-1), Some(0)], "decimal(38,38)", Some(-1)),
        (38, 38, vec![Some(1), Some(0)], "decimal(38,38)", Some(1)),
        (38, 38, vec![None], "decimal(38,38)", None),
        (38, 38, vec![], "decimal(38,38)", None),
    ] {
        let mut input = payments(
            &format!("decimal({precision},{scale})"),
            "payments",
            "amount",
        )?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("SUM(amount)", "AVG(amount)");
        let plan = compile_with_source(&input, amounts(precision, scale, &values)?)?;
        assert_eq!(plan.output_schema()[0].data_type, tag);
        assert!(plan.output_schema()[0].nullable);
        assert_eq!(coefficients(&plan).await?, [[expected]]);
    }
    let mut input = payments("decimal(22,3)", "SELECT amount AS net FROM payments", "net")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(net)", "AVG(ROUND(net, 2))");
    let plan = compile_with_source(&input, amounts(22, 3, &[Some(1245), Some(1244)])?)?;
    assert_eq!(plan.output_schema()[0].data_type, "decimal(26,6)");
    assert_eq!(coefficients(&plan).await?, [[Some(1245000)]]);
    Ok(())
}

fn joined_average(expression: &str) -> TestResult<CompileRequest> {
    let mut input = grouped_request("LEFT JOIN")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(net)", &format!("|-\n      {expression}"));
    input.query = "SELECT MEASURE(orders) AS orders FROM sales_metrics".into();
    Ok(input)
}

#[tokio::test]
async fn checks_join_scans_and_row_errors() -> TestResult {
    let providers = join_inputs(CUSTOMER_ROWS)?;
    let mut input = joined_average("AVG(net * 2)")?;
    input.query =
        "SELECT MEASURE(revenue) AS mean, MEASURE(priced) AS priced FROM sales_metrics".into();
    let production = compile(&input)?;
    assert_no_join_scans(&production).await?;
    let plan = compile_with_sources(&input, &providers)?;
    assert_eq!(production.output_schema(), plan.output_schema());
    assert_eq!(coefficients(&plan).await?, [[Some(210000), Some(4)]]);
    for (expression, message) in [
        ("AVG(net + 9223372036854775807)", "Arithmetic overflow"),
        ("AVG(net / (net - net))", "Divide by zero"),
    ] {
        let mut input = joined_average(expression)?;
        let unused = compile_with_sources(&input, &providers)?;
        assert_eq!(global_row(&unused).await?, [5]);
        input.query = MEAN.into();
        let plan = compile_with_sources(&input, &providers)?;
        let error = execute(&plan).await.err().ok_or(expression)?;
        assert!(error.to_string().contains(message), "{expression}: {error}");
    }
    Ok(())
}

#[test]
fn rejects_invalid_average_calls() -> TestResult {
    for (code, expressions) in [
        (
            ErrorCode::TypeError,
            &["AVG(area)", "AVG(COALESCE(NULL, FALSE))"][..],
        ),
        (ErrorCode::UnknownField, &["AVG(amount)", "AVG(revenue)"]),
        (
            ErrorCode::UnsupportedSyntax,
            &[
                "AVG(DISTINCT net)",
                "AVG(ALL net)",
                "AVG(*)",
                "AVG()",
                "AVG(1)",
                "AVG(NULL)",
                "AVG(net, net)",
                "AVG(net ORDER BY net)",
                "AVG(net) FILTER (WHERE net > 0)",
                "AVG(net) OVER ()",
                "AVG(SUM(net))",
                "SUM(AVG(net))",
                "AVG(net) + net",
                "AVG(value => net)",
                "pg_catalog.avg(net)",
                "\"AVG\"(net)",
            ],
        ),
    ] {
        for expression in expressions {
            assert_failure(
                compile(&joined_average(expression)?),
                code,
                Stage::Definition,
                PATH,
            );
        }
    }
    let chain = |count| format!("AVG(net{})", " + 1".repeat(count));
    let sized = |size: usize| format!("AVG(net)/*{}*/", "x".repeat(size - 12));
    for expression in [chain(62), sized(16384)] {
        compile(&joined_average(&expression)?)?;
    }
    for expression in [chain(63), sized(16385)] {
        assert_failure(
            compile(&joined_average(&expression)?),
            ErrorCode::ResourceLimit,
            Stage::Request,
            PATH,
        );
    }
    let mut input = joined_average("AVG(net)")?;
    input.query = "SELECT AVG(region) AS mean FROM sales_metrics".into();
    assert_failure(
        compile(&input),
        ErrorCode::UnsupportedSyntax,
        Stage::QueryBind,
        "/query",
    );
    Ok(())
}
