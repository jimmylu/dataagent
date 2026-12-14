use super::*;

const PATH: &str = "/metric_view/definition/measures/0/expr";

fn fixture() -> TestResult<CompileRequest> {
    let mut input = grouped_request("LEFT JOIN")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace(
            "[{name: region, expr: area}]",
            "\n  - name: bucket\n    expr: COALESCE(net / 10, -1)",
        )
        .replace("revenue", "doubled")
        .replace("SUM(net)", "SUM(net * 2)")
        .replace("orders", "large_orders")
        .replace("COUNT(*)", "COUNT(CASE WHEN net >= 10 THEN net END)")
        .replace("priced", "regions")
        .replace("COUNT(net)", "COUNT(DISTINCT UPPER(area))");
    input.query = "SELECT bucket, MEASURE(doubled) AS doubled, MEASURE(large_orders) AS large_orders, MEASURE(regions) AS regions FROM sales_metrics GROUP BY bucket ORDER BY bucket".into();
    Ok(input)
}

fn request(expression: &str) -> TestResult<CompileRequest> {
    let mut input = grouped_request("LEFT JOIN")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(net)", &format!("|-\n      {expression}"));
    input.query = "SELECT MEASURE(revenue) AS total FROM sales_metrics".into();
    Ok(input)
}

#[tokio::test]
async fn groups_expression_measures_without_production_scans() -> TestResult {
    let mut input = fixture()?;
    let production = compile(&input)?;
    assert_no_join_scans(&production).await?;
    let providers = join_inputs(CUSTOMER_ROWS)?;
    let plan = compile_with_sources(&input, &providers)?;
    assert_eq!(plan.output_schema(), production.output_schema());
    assert_eq!(
        serde_json::to_value(plan.output_schema())?,
        json!([
            {"name":"bucket","type":"int64","nullable":false},
            {"name":"doubled","type":"int64","nullable":true},
            {"name":"large_orders","type":"int64","nullable":false},
            {"name":"regions","type":"int64","nullable":false}
        ])
    );
    assert_eq!(
        result_rows(&plan).await?,
        json!([
            [-1, null, 0, 1],
            [0, 24, 0, 0],
            [1, 20, 1, 1],
            [2, 40, 1, 1]
        ])
    );
    input.query = input.query.replace("GROUP BY", "WHERE bucket > 2 GROUP BY");
    let empty = compile_with_sources(&input, &providers)?;
    assert_eq!(result_rows(&empty).await?, json!([]));
    Ok(())
}

#[tokio::test]
async fn aggregates_filtered_rows_for_both_sources() -> TestResult {
    let batch = RecordBatch::try_from_iter_with_nullable([
        (
            "price",
            Arc::new(Int64Array::from(vec![Some(5), Some(3), None, Some(9)])) as _,
            true,
        ),
        (
            "quantity",
            Arc::new(Int64Array::from(vec![2, 4, 3, 0])) as _,
            false,
        ),
        (
            "paid",
            Arc::new(BooleanArray::from(vec![true, false, true, true])) as _,
            false,
        ),
    ])?;
    let items: Arc<dyn TableProvider> =
        Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    for (source, capability) in [
        ("items", ASSET_CAPABILITY),
        ("SELECT price, quantity, paid FROM items", SQL_CAPABILITY),
    ] {
        let mut input = global_request(source, "price", "quantity > 0")?;
        input.catalog = serde_json::from_value(json!({"tables":[{"name":"items","columns":[
            {"name":"price","type":"int64","nullable":true},
            {"name":"quantity","type":"int64","nullable":false},
            {"name":"paid","type":"boolean","nullable":false}
        ]}]}))?;
        input.metric_view.definition = format!(
            "version: 0.1
source: {source}
filter: quantity > 0
dimensions: [{{name: settled, expr: paid}}]
measures:
  - name: revenue
    expr: SUM(price * quantity)
  - name: received
    expr: SUM(CASE WHEN paid = TRUE THEN price * quantity ELSE 0 END)
  - name: orders
    expr: COUNT(coalesce(price, 0))
  - name: priced
    expr: COUNT(price + 1)
"
        );
        for (predicate, expected) in [
            ("", json!([[22, 10, 3, 2]])),
            ("WHERE settled = TRUE", json!([[10, 10, 2, 1]])),
            ("WHERE settled IS NULL", json!([[null, null, 0, 0]])),
        ] {
            input.query = format!(
                "SELECT MEASURE(revenue) AS total, MEASURE(received) AS received, MEASURE(orders) AS orders, MEASURE(priced) AS priced FROM sales_metrics {predicate}"
            );
            let plan = compile_with_source(&input, Arc::clone(&items))?;
            assert_eq!(plan.response().capability_set, capability);
            assert_eq!(result_rows(&plan).await?, expected);
        }
    }
    let providers = join_inputs(CUSTOMER_ROWS)?;
    for (expression, expected) in [("SUM(net + 1)", 46), ("SUM(coalesce(net, 0))", 42)] {
        let plan = compile_with_sources(&request(expression)?, &providers)?;
        assert_eq!(result_rows(&plan).await?, json!([[expected]]));
    }
    Ok(())
}

#[tokio::test]
async fn counts_non_null_expression_values_after_normalization() -> TestResult {
    let customers = customer_table(
        "customer_id",
        &[
            (Some(1), "East"),
            (Some(2), "EAST"),
            (Some(3), ""),
            (None, "other"),
        ],
    )?;
    for (expression, expected) in [
        ("COUNT(lower(region))", 4),
        ("COUNT(DISTINCT UPPER(region))", 3),
        (
            "COUNT(DISTINCT CASE WHEN customer_id > 0 THEN lower(region) END)",
            2,
        ),
        ("COUNT(CASE WHEN customer_id > 0 THEN FALSE END)", 3),
        (
            "COUNT(DISTINCT CASE WHEN customer_id > 0 THEN FALSE END)",
            1,
        ),
        ("COUNT(DISTINCT customer_id + NULL)", 0),
    ] {
        let mut input = global_request("customers", "customer_id", "region IS NOT NULL")?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("COUNT(customer_id)", expression);
        let plan = compile_with_source(&input, Arc::clone(&customers))?;
        assert_eq!(global_row(&plan).await?, [6, 4, expected], "{expression}");
    }
    Ok(())
}

#[tokio::test]
async fn distinguishes_row_and_aggregate_errors() -> TestResult {
    let providers = join_inputs(CUSTOMER_ROWS)?;
    for (expression, message) in [
        ("SUM(net * 9223372036854775807)", "arithmetic overflow"),
        ("SUM(net / (net - net))", "divide by zero"),
        ("COUNT(coalesce(net, 0) / 0)", "divide by zero"),
        (
            "COUNT(DISTINCT net + 9223372036854775807)",
            "arithmetic overflow",
        ),
        ("SUM(net + 3000000000000000000)", "cast"),
    ] {
        let input = request(expression)?;
        compile(&input)?;
        let plan = compile_with_sources(&input, &providers)?;
        let error = execute(&plan).await.err().ok_or(expression)?;
        let reason = error.to_string().to_lowercase();
        assert!(reason.contains(message), "{expression}: {reason}");
        if message == "cast" {
            assert!(
                reason.contains("overflow") || reason.contains("out of range"),
                "{reason}"
            );
        }
    }
    let guarded = request("SUM(CASE WHEN net = 10 THEN 0 ELSE 10 / (net - 10) END)")?;
    let plan = compile_with_sources(&guarded, &providers)?;
    assert_eq!(result_rows(&plan).await?, json!([[-4]]));
    Ok(())
}

#[test]
fn checks_unused_measure_arguments_and_call_shapes() -> TestResult {
    for (code, expressions) in [
        (
            ErrorCode::TypeError,
            &[
                "SUM(upper(area))",
                "SUM(coalesce(net, area))",
                "COUNT(net + 9223372036854775808)",
                "COUNT(CASE WHEN net > 0 THEN net ELSE FALSE END)",
            ][..],
        ),
        (
            ErrorCode::UnknownField,
            &[
                "SUM(net + amount)",
                "COUNT(upper(region))",
                "COUNT(coalesce(1, orders))",
                "SUM(CASE WHEN net IS NULL THEN 0 ELSE missing END)",
            ],
        ),
        (
            ErrorCode::UnsupportedSyntax,
            &[
                "SUM(DISTINCT net + 1)",
                "SUM(ALL net)",
                "SUM(net, net)",
                "SUM(*)",
                "SUM(s.amount + 1)",
                "SUM(net + COUNT(*))",
                "SUM(MEASURE(orders))",
                "COUNT(DISTINCT *)",
                "COUNT(1)",
                "COUNT(NULL)",
                "COUNT(arg => net)",
                "COUNT(net ORDER BY net)",
                "COUNT(net) FILTER (WHERE net > 0)",
                "COUNT(upper(area)) OVER ()",
                "SUM(net) + net",
                "MEDIAN(net * 2)",
                "SUM(CASE WHEN net + 1 > 0 THEN net END)",
            ],
        ),
        (ErrorCode::SqlParseError, &["SUM(net + )", "SUM(net) extra"]),
    ] {
        for expression in expressions {
            let mut input = request("SUM(net)")?;
            input.metric_view.definition = input
                .metric_view
                .definition
                .replace("COUNT(net)", expression);
            assert_failure(
                compile(&input),
                code,
                Stage::Definition,
                "/metric_view/definition/measures/2/expr",
            );
        }
    }
    Ok(())
}

#[test]
fn includes_aggregate_in_expression_budget() -> TestResult {
    let chain = |count| format!("SUM(net{})", " + 1".repeat(count));
    let nested = |count| format!("COUNT({}area{})", "upper(".repeat(count), ")".repeat(count));
    let case = |count| {
        format!(
            "SUM(CASE WHEN {}net > 0{} THEN net END)",
            "(".repeat(count),
            ")".repeat(count)
        )
    };
    let sized = |size: usize| format!("SUM(net+1)/*{}*/", "x".repeat(size - 14));
    for expression in [chain(62), nested(62), case(60), sized(16384)] {
        compile(&request(&expression)?)?;
    }
    for expression in [
        chain(63),
        nested(63),
        nested(1024),
        case(61),
        case(1024),
        sized(16385),
    ] {
        assert_failure(
            compile(&request(&expression)?),
            ErrorCode::ResourceLimit,
            Stage::Request,
            PATH,
        );
    }
    Ok(())
}
