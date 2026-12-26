use super::*;

#[tokio::test]
async fn executes_nested_projections() -> TestResult {
    let plain = global_request(
        "SELECT amount FROM (SELECT amount FROM sales) s",
        "amount",
        "amount >= 0",
    )?;
    assert_eq!(global_result(&plain, SQL_CAPABILITY).await?, [142, 5, 5]);
    let request = join_request(
        "SELECT S.value AS net FROM (SELECT s.gross AS value FROM (SELECT s.amount AS gross FROM sales s WHERE s.posted = TRUE) s WHERE s.gross < 20) S WHERE S.value > 5",
    )?;
    assert_eq!(global_result(&request, SQL_CAPABILITY).await?, [17, 2, 2]);
    let mut hidden = request;
    hidden.metric_view.definition = hidden
        .metric_view
        .definition
        .replace("SUM(net)", "SUM(value)");
    assert_failure(
        compile(&hidden),
        ErrorCode::UnknownField,
        Stage::Definition,
        "/metric_view/definition/measures/0/expr",
    );
    Ok(())
}

#[tokio::test]
async fn joins_derived_tables() -> TestResult {
    let simple = global_request(
        "SELECT amount FROM sales s JOIN (SELECT customer_id FROM customers) c ON s.customer_id = c.customer_id",
        "amount",
        "amount >= 0",
    )?;
    let providers = join_inputs(CUSTOMER_ROWS)?;
    assert_eq!(
        global_row(&compile_with_sources(&simple, &providers)?).await?,
        [130, 3, 3]
    );
    let mut request = join_request(
        "SELECT joined.area, joined.net FROM (SELECT c.area, s.net FROM (SELECT amount AS net, customer_id AS id FROM sales WHERE posted = TRUE) s LEFT JOIN (SELECT region AS area, customer_id AS id FROM customers WHERE region = 'east') c ON c.id = s.id) joined",
    )?;
    request
        .metric_view
        .definition
        .push_str("dimensions: [{name: region, expr: area}]\n");
    request.query = GROUPED_QUERY.into();
    assert_no_join_scans(&compile(&request)?).await?;
    assert_failure(
        compile_with_source(&request, sales()?),
        ErrorCode::InvalidRequest,
        Stage::Request,
        "/catalog/tables/0",
    );
    let duplicate = join_inputs(&[(Some(1), "east"), (Some(1), "east"), (Some(2), "west")])?;
    let compiled = compile_with_sources(&request, &duplicate)?;
    let frame = SessionContext::new()
        .execute_logical_plan(compiled.logical_plan().clone())
        .await?;
    let physical = frame.create_physical_plan().await?;
    let ordering = physical
        .properties()
        .output_ordering()
        .ok_or("missing region sort")?;
    assert!(!ordering[0].options.descending);
    assert!(!ordering[0].options.nulls_first);
    assert_eq!(
        join_rows(&request, &duplicate, Some(true)).await?,
        json!([["east", 20, 2, 2], [null, 32, 4, 3]])
    );
    request.metric_view.definition = request
        .metric_view
        .definition
        .replace("LEFT JOIN", "INNER JOIN");
    assert_eq!(
        join_rows(&request, &duplicate, Some(false)).await?,
        json!([["east", 20, 2, 2]])
    );
    Ok(())
}

#[test]
fn rejects_invalid_derived_tables() -> TestResult {
    for source in [
        "SELECT amount FROM (SELECT amount FROM sales) s(amount)",
        "SELECT amount FROM (SELECT * FROM missing) s",
        "SELECT amount FROM (SELECT amount FROM sales LIMIT ALL) s",
        "SELECT amount FROM (SELECT amount FROM sales ORDER BY amount) s",
        "SELECT amount FROM (SELECT SUM(amount) AS amount FROM sales) s",
        "SELECT amount FROM (SELECT amount FROM sales UNION SELECT amount FROM sales) s",
        "SELECT amount FROM (WITH tmp AS (SELECT amount FROM sales) SELECT amount FROM tmp) s",
        "SELECT s.amount FROM sales s JOIN (SELECT amount FROM sales) d ON s.amount = d.amount",
        "SELECT d.amount FROM (SELECT s.amount FROM sales s JOIN customers c ON s.customer_id = c.customer_id) d JOIN missing m ON d.amount = m.id",
    ] {
        source_error(source, ErrorCode::UnsupportedSyntax)?;
    }
    for source in [
        "SELECT sales.amount FROM (SELECT amount FROM sales) s",
        "SELECT inner_sales.amount FROM (SELECT amount FROM sales inner_sales) s",
        "SELECT amount FROM (SELECT s.amount FROM sales) s",
        "SELECT s.amount FROM sales s JOIN (SELECT s.customer_id FROM customers) c ON s.customer_id = c.customer_id",
    ] {
        source_error(source, ErrorCode::UnknownRelation)?;
    }
    for source in [
        "SELECT amount FROM (SELECT amount AS net FROM sales) s",
        "SELECT s.amount FROM (SELECT amount FROM sales) s WHERE s.posted = TRUE",
        "SELECT amount FROM (SELECT amount, missing FROM sales) s",
        "SELECT s.amount FROM sales s JOIN (SELECT region FROM customers) c ON s.customer_id = c.customer_id",
    ] {
        source_error(source, ErrorCode::UnknownField)?;
    }
    for source in [
        "SELECT amount FROM (SELECT amount, amount FROM sales) s",
        "SELECT amount FROM (SELECT amount FROM sales) s JOIN (SELECT customer_id AS amount FROM customers) c ON s.amount = c.amount",
    ] {
        source_error(source, ErrorCode::InvalidDefinition)?;
    }
    let mut nested = "SELECT amount FROM sales".to_owned();
    for depth in 1..=9 {
        nested = format!("SELECT amount FROM ({nested}) s");
        let request = global_request(&nested, "amount", "amount >= 0")?;
        if depth <= 8 {
            compile(&request)?.response();
        } else {
            assert_failure(
                compile(&request),
                ErrorCode::ResourceLimit,
                Stage::Request,
                SOURCE_PATH,
            );
        }
    }
    let columns = (0..129)
        .map(|index| format!("amount AS val{index}"))
        .collect::<Vec<_>>();
    let source = format!(
        "SELECT val0 AS net FROM (SELECT {} FROM sales) s",
        columns.join(", ")
    );
    assert_failure(
        compile(&join_request(&source)?),
        ErrorCode::ResourceLimit,
        Stage::Request,
        SOURCE_PATH,
    );
    Ok(())
}
