use super::*;

#[tokio::test]
async fn combines_source_rows() -> TestResult {
    let basic = global_request(
        "SELECT amount FROM sales UNION ALL SELECT amount FROM sales",
        "amount",
        "amount >= 0",
    )?;
    assert_eq!(global_result(&basic, SQL_CAPABILITY).await?, [284, 10, 10]);
    for (operator, expected) in [
        ("UNION ALL", [184, 11, 9]),
        ("UNION", [142, 6, 5]),
        ("UNION DISTINCT", [142, 6, 5]),
    ] {
        let request = join_request(&format!(
            "WITH eligible AS (SELECT amount FROM sales WHERE posted = TRUE) SELECT src.amount AS net FROM eligible src {operator} SELECT src.amount AS other FROM (SELECT amount FROM sales) src"
        ))?;
        assert_eq!(global_result(&request, SQL_CAPABILITY).await?, expected);
    }
    let request = join_request(
        "SELECT customer_id AS net, amount FROM sales UNION SELECT customer_id, amount FROM sales",
    )?;
    assert_eq!(global_result(&request, SQL_CAPABILITY).await?, [10, 7, 6]);
    Ok(())
}

#[tokio::test]
async fn aligns_union_inputs() -> TestResult {
    let request = join_request(
        "SELECT amount AS net FROM sales WHERE posted = TRUE UNION ALL SELECT customer_id FROM customers",
    )?;
    assert_failure(
        compile_with_source(&request, sales()?),
        ErrorCode::InvalidRequest,
        Stage::Request,
        "/catalog/tables/0",
    );
    let providers = join_inputs(CUSTOMER_ROWS)?;
    let compiled = compile_with_sources(&request, &providers)?;
    assert_eq!(global_row(&compiled).await?, [45, 8, 6]);
    let joined = join_request(&format!("{JOIN_SOURCE} UNION ALL {JOIN_SOURCE}"))?;
    let compiled = compile_with_sources(&joined, &providers)?;
    assert_eq!(global_row(&compiled).await?, [60, 6, 4]);
    let mut mixed = join_request(
        "SELECT posted AS flag, amount AS net FROM sales UNION ALL SELECT posted, amount FROM sales",
    )?;
    mixed
        .metric_view
        .definition
        .push_str("dimensions: [{name: flag, expr: flag}]\n");
    mixed.query = "SELECT flag FROM sales_metrics GROUP BY flag".into();
    assert!(!compile(&mixed)?.output_schema()[0].nullable);
    mixed.metric_view.definition = mixed.metric_view.definition.replace(
        "SELECT posted, amount FROM sales",
        "SELECT s.posted, s.amount FROM customers c LEFT JOIN sales s ON c.customer_id = s.customer_id",
    );
    assert!(compile(&mixed)?.output_schema()[0].nullable);
    Ok(())
}

#[test]
fn rejects_invalid_unions() -> TestResult {
    for source in [
        "SELECT amount FROM sales UNION SELECT amount, posted FROM sales",
        "SELECT amount, posted FROM sales UNION ALL SELECT amount FROM sales",
    ] {
        source_error(source, ErrorCode::InvalidDefinition)?;
    }
    source_error(
        "SELECT amount FROM sales UNION SELECT posted FROM sales",
        ErrorCode::TypeError,
    )?;
    let mut decimal = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/source_union.json"
    ))?;
    decimal.metric_view.definition = decimal
        .metric_view
        .definition
        .replace("price AS net", "amount AS net")
        .replace("views FROM", "spend FROM");
    for data_type in ["decimal(12,2)", "decimal(13,3)"] {
        decimal.catalog.tables[0].columns[5].data_type = data_type.into();
        assert_failure(
            compile(&decimal),
            ErrorCode::TypeError,
            Stage::Definition,
            SOURCE_PATH,
        );
    }
    decimal.catalog.tables[0].columns[5].data_type = "decimal(12,3)".into();
    assert_eq!(
        compile(&decimal)?.output_schema()[1].data_type,
        "decimal(22,3)"
    );
    source_error(
        "SELECT amount FROM sales UNION SELECT absent FROM sales",
        ErrorCode::UnknownField,
    )?;
    source_error(
        "SELECT src.amount FROM sales src UNION SELECT src.amount FROM sales",
        ErrorCode::UnknownRelation,
    )?;
    for source in [
        "SELECT amount FROM sales UNION SELECT amount FROM sales UNION SELECT amount FROM sales",
        "SELECT amount FROM sales UNION ALL SELECT amount FROM sales LIMIT 1",
        "SELECT amount FROM sales UNION ALL SELECT amount FROM sales ORDER BY amount",
        "SELECT amount FROM sales UNION (SELECT amount FROM sales)",
        "SELECT amount FROM sales UNION SELECT * FROM sales",
        "SELECT amount FROM sales EXCEPT SELECT amount FROM sales",
        "WITH merged AS (SELECT amount FROM sales UNION SELECT amount FROM sales) SELECT amount FROM merged",
    ] {
        source_error(source, ErrorCode::UnsupportedSyntax)?;
    }
    let hidden = join_request("SELECT amount FROM sales UNION SELECT amount AS net FROM sales")?;
    assert_failure(
        compile(&hidden),
        ErrorCode::UnknownField,
        Stage::Definition,
        "/metric_view/definition/filter",
    );
    Ok(())
}
