use super::*;

#[tokio::test]
async fn binds_cte_dependencies() -> TestResult {
    let basic = global_request(
        "WITH recent AS (SELECT amount FROM sales) SELECT amount FROM recent",
        "amount",
        "amount >= 0",
    )?;
    assert_eq!(global_result(&basic, SQL_CAPABILITY).await?, [142, 5, 5]);
    let shadow = join_request(
        "WITH unused AS (SELECT region FROM customers), SALES AS (SELECT amount AS gross FROM sales WHERE posted = TRUE), filtered AS (SELECT gross FROM sales WHERE gross < 20) SELECT sub.gross AS net FROM (SELECT gross FROM FILTERED) sub",
    )?;
    assert_eq!(global_result(&shadow, SQL_CAPABILITY).await?, [22, 3, 3]);
    assert!(
        !compile(&shadow)?
            .response()
            .logical_plan
            .text
            .contains("customers")
    );
    let mut qualified = join_request(
        "WITH sales AS (SELECT region FROM customers) SELECT amount AS net FROM shop.sales",
    )?;
    qualified.catalog.tables[1].name = "shop.sales".into();
    assert_eq!(
        global_result(&qualified, SQL_CAPABILITY).await?,
        [142, 6, 5]
    );
    let joined = join_request(
        "WITH linked AS (SELECT s.amount AS net FROM sales s JOIN customers c ON s.customer_id = c.customer_id WHERE s.posted = TRUE) SELECT net FROM linked",
    )?;
    let compiled = compile_with_sources(&joined, &join_inputs(CUSTOMER_ROWS)?)?;
    assert_eq!(global_row(&compiled).await?, [30, 3, 2]);
    let independent = join_request(&format!("WITH unused AS ({JOIN_SOURCE}) {JOIN_SOURCE}"))?;
    let compiled = compile_with_sources(&independent, &join_inputs(CUSTOMER_ROWS)?)?;
    assert_eq!(global_row(&compiled).await?, [30, 3, 2]);
    assert_failure(
        compile_with_source(&joined, sales()?),
        ErrorCode::InvalidRequest,
        Stage::Request,
        "/catalog/tables/0",
    );
    Ok(())
}

#[tokio::test]
async fn isolates_cte_references() -> TestResult {
    let mut request = join_request(
        "WITH clients AS (SELECT customer_id AS id, region FROM customers) SELECT lhs.region AS origin, rhs.region AS peer, lhs.id AS net FROM clients lhs LEFT JOIN clients rhs ON lhs.id = rhs.id",
    )?;
    request
        .metric_view
        .definition
        .push_str("dimensions: [{name: origin, expr: origin}, {name: peer, expr: peer}]\n");
    request.query = "SELECT origin, peer, MEASURE(orders) AS orders FROM sales_metrics GROUP BY origin, peer ORDER BY origin, peer".into();
    let customers = customer_table(
        "customer_id",
        &[(Some(1), "east"), (Some(1), "west"), (None, "ghost")],
    )?;
    let single = compile_with_source(&request, customers.clone())?;
    let mapped = compile_with_sources(&request, &BTreeMap::from([(0, customers)]))?;
    let expected = json!([
        ["east", "east", 1],
        ["east", "west", 1],
        ["ghost", null, 1],
        ["west", "east", 1],
        ["west", "west", 1]
    ]);
    for compiled in [&single, &mapped] {
        assert!(!compiled.output_schema()[0].nullable);
        assert!(compiled.output_schema()[1].nullable);
        assert_eq!(result_rows(compiled).await?, expected);
    }
    Ok(())
}

#[test]
fn rejects_invalid_ctes() -> TestResult {
    for source in [
        "WITH first_set AS (SELECT amount FROM later), later AS (SELECT amount FROM sales) SELECT amount FROM first_set",
        "WITH bad AS (SELECT amount FROM bad) SELECT amount FROM bad",
        "WITH good AS (SELECT amount FROM sales) SELECT good.amount FROM good renamed",
        "WITH missing_input AS (SELECT amount FROM absent) SELECT amount FROM sales",
    ] {
        source_error(source, ErrorCode::UnknownRelation)?;
    }
    for source in [
        "WITH good AS (SELECT amount AS net FROM sales) SELECT amount FROM good",
        "WITH unused AS (SELECT missing FROM sales) SELECT amount FROM sales",
        "WITH good AS (SELECT amount FROM sales) SELECT posted FROM good",
    ] {
        source_error(source, ErrorCode::UnknownField)?;
    }
    for source in [
        "WITH recent AS (SELECT amount FROM sales), RECENT AS (SELECT amount FROM sales) SELECT amount FROM recent",
        "WITH recent AS (SELECT amount FROM sales) SELECT amount FROM recent lhs JOIN recent rhs ON lhs.amount = rhs.amount",
    ] {
        source_error(source, ErrorCode::InvalidDefinition)?;
    }
    for source in [
        "WITH recent(net) AS (SELECT amount FROM sales) SELECT net FROM recent",
        "WITH recent AS MATERIALIZED (SELECT amount FROM sales) SELECT amount FROM recent",
        "WITH recent AS NOT MATERIALIZED (SELECT amount FROM sales) SELECT amount FROM recent",
        "WITH recent AS (WITH tmp AS (SELECT amount FROM sales) SELECT amount FROM tmp) SELECT amount FROM recent",
        "WITH unused AS (SELECT * FROM sales) SELECT amount FROM sales",
        "WITH recent AS (DELETE FROM sales RETURNING amount) SELECT amount FROM recent",
        "WITH linked AS (SELECT s.amount FROM sales s JOIN customers c ON s.customer_id = c.customer_id) SELECT lhs.amount FROM linked lhs JOIN linked rhs ON lhs.amount = rhs.amount",
        "WITH linked AS (SELECT s.amount FROM sales s JOIN customers c ON s.customer_id = c.customer_id), unused AS (SELECT s.amount FROM sales s JOIN linked other ON s.amount = other.amount) SELECT amount FROM sales",
    ] {
        source_error(source, ErrorCode::UnsupportedSyntax)?;
    }
    let mut declarations = vec!["step0 AS (SELECT amount FROM sales)".to_owned()];
    for index in 1..8 {
        declarations.push(format!(
            "step{index} AS (SELECT amount FROM step{})",
            index - 1
        ));
    }
    let chain = declarations.join(", ");
    compile(&join_request(&format!(
        "WITH {chain} SELECT amount AS net FROM step7"
    ))?)?;
    for source in [
        format!(
            "WITH {chain}, extra AS (SELECT amount FROM sales) SELECT amount AS net FROM step0"
        ),
        format!("WITH {chain} SELECT amount AS net FROM (SELECT amount FROM step7) sub"),
        format!(
            "WITH {} SELECT amount AS net FROM sales",
            chain.replace(
                "FROM sales",
                "FROM (SELECT amount FROM (SELECT amount FROM sales) detail) projected"
            )
        ),
    ] {
        assert_failure(
            compile(&join_request(&source)?),
            ErrorCode::ResourceLimit,
            Stage::Request,
            SOURCE_PATH,
        );
    }
    Ok(())
}
