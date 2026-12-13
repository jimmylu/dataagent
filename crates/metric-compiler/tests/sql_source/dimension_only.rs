use super::*;

fn dimensions(query: &str) -> TestResult<CompileRequest> {
    let mut input = grouped_request("LEFT JOIN")?;
    input.metric_view.definition = input.metric_view.definition.replace(
        "dimensions: [{name: region, expr: area}]",
        "dimensions:
  - name: region
    expr: UPPER(area)
  - name: bucket
    expr: COALESCE(net / 10, -1)",
    );
    input.query = query.into();
    Ok(input)
}

#[tokio::test]
async fn groups_computed_keys_without_measures() -> TestResult {
    let input = dimensions(
        "SELECT m.region AS market, m.bucket FROM sales_metrics AS m
         GROUP BY m.bucket, m.region ORDER BY market, bucket",
    )?;
    let production = compile(&input)?;
    assert_no_join_scans(&production).await?;
    let mut nodes = vec![production.logical_plan()];
    let mut groups = Vec::new();
    while let Some(node) = nodes.pop() {
        if let LogicalPlan::Aggregate(aggregate) = node {
            groups.push(aggregate.group_expr.len());
            assert!(aggregate.aggr_expr.is_empty());
        }
        nodes.extend(node.inputs());
    }
    assert_eq!(groups, [2]);
    let plan = compile_with_sources(&input, &join_inputs(CUSTOMER_ROWS)?)?;
    assert_eq!(plan.output_schema(), production.output_schema());
    assert_eq!(
        serde_json::to_value(plan.output_schema())?,
        json!([
            {"name":"market","type":"utf8","nullable":true},
            {"name":"bucket","type":"int64","nullable":false}
        ])
    );
    assert_eq!(
        result_rows(&plan).await?,
        json!([["EAST", 1], ["WEST", -1], ["WEST", 2], [null, 0]])
    );
    Ok(())
}

#[tokio::test]
async fn filters_and_limits_without_evaluating_measures() -> TestResult {
    let mut input = dimensions("")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(net)", "SUM(net / (net - net))");
    let providers = join_inputs(CUSTOMER_ROWS)?;
    for (predicate, order, expected) in [
        (
            "bucket > 0",
            "DESC",
            json!([["WEST", "WEST"], ["EAST", "EAST"]]),
        ),
        (
            "bucket >= 0",
            "DESC LIMIT 2",
            json!([[null, null], ["WEST", "WEST"]]),
        ),
        (
            "bucket >= 0",
            "ASC NULLS FIRST LIMIT 1",
            json!([[null, null]]),
        ),
        ("bucket > 2", "ASC", json!([])),
        ("bucket >= 0", "ASC LIMIT 0", json!([])),
    ] {
        input.query = format!(
            "SELECT region AS market, region AS copy FROM sales_metrics
             WHERE {predicate} GROUP BY region ORDER BY market {order}"
        );
        let plan = compile_with_sources(&input, &providers)?;
        assert_eq!(result_rows(&plan).await?, expected, "{}", input.query);
    }
    input.query = "SELECT MEASURE(revenue) AS total FROM sales_metrics".into();
    let plan = compile_with_sources(&input, &providers)?;
    let error = execute(&plan).await.err().ok_or("未触发除零")?;
    assert!(error.to_string().contains("Divide by zero"), "{error}");
    Ok(())
}

#[test]
fn requires_matching_explicit_groups() -> TestResult {
    use ErrorCode::{InvalidMeasure, InvalidQuery, UnknownField, UnsupportedSyntax};
    for (code, queries) in [
        (
            InvalidQuery,
            &[
                "SELECT FROM sales_metrics",
                "SELECT region FROM sales_metrics",
                "SELECT region, bucket FROM sales_metrics GROUP BY region",
                "SELECT region FROM sales_metrics GROUP BY region, bucket",
                "SELECT region, region FROM sales_metrics GROUP BY region",
                "SELECT region AS market FROM sales_metrics GROUP BY region ORDER BY region",
            ][..],
        ),
        (
            UnknownField,
            &[
                "SELECT region AS market FROM sales_metrics GROUP BY market",
                "SELECT area FROM sales_metrics GROUP BY area",
            ],
        ),
        (
            InvalidMeasure,
            &[
                "SELECT revenue FROM sales_metrics GROUP BY revenue",
                "SELECT region FROM sales_metrics GROUP BY MEASURE(orders)",
            ],
        ),
        (
            UnsupportedSyntax,
            &[
                "SELECT DISTINCT region FROM sales_metrics",
                "SELECT region FROM sales_metrics GROUP BY 1",
                "SELECT region FROM sales_metrics GROUP BY ALL",
                "SELECT region FROM sales_metrics GROUP BY region HAVING region IS NULL",
            ],
        ),
    ] {
        for query in queries {
            assert_failure(
                compile(&dimensions(query)?),
                code,
                Stage::QueryBind,
                "/query",
            );
        }
    }
    Ok(())
}

#[test]
fn still_validates_measure_definitions() -> TestResult {
    let mut input = dimensions("SELECT region FROM sales_metrics GROUP BY region")?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("SUM(net)", "SUM(area)");
    assert_failure(
        compile(&input),
        ErrorCode::TypeError,
        Stage::Definition,
        "/metric_view/definition/measures/0/expr",
    );
    input.metric_view.definition =
        "version: 0.1\nsource: customers\ndimensions: [{name: region, expr: region}]\nmeasures: []"
            .into();
    assert_failure(
        compile(&input),
        ErrorCode::InvalidDefinition,
        Stage::Definition,
        "/metric_view/definition/measures",
    );
    Ok(())
}
