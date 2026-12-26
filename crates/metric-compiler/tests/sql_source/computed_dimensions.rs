use super::*;

const EXPR_PATH: &str = "/metric_view/definition/dimensions/0/expr";
const BAND: &str =
    "CASE WHEN net IS NULL THEN 'unpriced' WHEN net >= 10 THEN 'high' ELSE 'low' END";

fn band_request(expression: &str) -> TestResult<CompileRequest> {
    let mut request = grouped_request("LEFT JOIN")?;
    request.metric_view.definition = request.metric_view.definition.replace(
        "[{name: region, expr: area}]",
        &format!("\n  - name: amount_band\n    expr: |-\n      {expression}"),
    );
    request.query = "SELECT amount_band, MEASURE(revenue) AS revenue, MEASURE(orders) AS orders FROM sales_metrics GROUP BY amount_band ORDER BY amount_band ASC NULLS LAST".into();
    Ok(request)
}

#[tokio::test]
async fn groups_sales_by_amount_band() -> TestResult {
    let request = band_request(BAND)?;
    let compiled = compile_with_sources(&request, &join_inputs(CUSTOMER_ROWS)?)?;
    assert_eq!(
        serde_json::to_value(compiled.output_schema())?,
        json!([
            {"name":"amount_band","type":"utf8","nullable":false},
            {"name":"revenue","type":"int64","nullable":true},
            {"name":"orders","type":"int64","nullable":false}
        ])
    );
    assert_eq!(
        result_rows(&compiled).await?,
        json!([["high", 30, 2], ["low", 12, 2], ["unpriced", null, 1]])
    );
    Ok(())
}

#[tokio::test]
async fn filters_first_match_for_both_sources() -> TestResult {
    for (source, column, filter, capability) in [
        ("sales", "amount", "posted = TRUE", ASSET_CAPABILITY),
        (
            SQL_SOURCE,
            "net",
            "net IS NULL OR net >= -2",
            SQL_CAPABILITY,
        ),
    ] {
        let mut request = global_request(source, column, filter)?;
        request.metric_view.definition.push_str(&format!(
            "dimensions:\n  - name: band\n    expr: CASE WHEN NOT ({column} < 10 OR {column} = 0) AND 10 <= {column} THEN 1 WHEN {column} >= 0 THEN 2 ELSE 3 END\n"
        ));
        for (predicate, expected) in [
            ("band <> 2", json!([[3, 2], [1, 2]])),
            ("band = 4", json!([])),
        ] {
            request.query = format!(
                "SELECT band AS bucket, MEASURE(orders) AS orders FROM sales_metrics WHERE {predicate} GROUP BY band ORDER BY bucket DESC"
            );
            let compiled = compile_with_source(&request, sales()?)?;
            assert_eq!(compiled.response().capability_set, capability);
            assert_eq!(result_rows(&compiled).await?, expected);
        }
    }
    Ok(())
}

#[tokio::test]
async fn infers_result_types_and_nullability() -> TestResult {
    let providers = join_inputs(CUSTOMER_ROWS)?;
    for (expression, tag, nullable, expected) in [
        (
            "CASE WHEN net >= 10 THEN NULL WHEN net >= 0 THEN TRUE ELSE FALSE END",
            "boolean",
            true,
            json!([[false, 1], [true, 2], [null, 2]]),
        ),
        (
            "CASE WHEN net >= 10 THEN +1 END",
            "int64",
            true,
            json!([[1, 2], [null, 3]]),
        ),
        (
            "CASE WHEN net >= 10 THEN 'high' ELSE NULL END",
            "utf8",
            true,
            json!([["high", 2], [null, 3]]),
        ),
        (
            "CASE WHEN net IS NOT NULL THEN NET ELSE -9223372036854775808 END",
            "int64",
            false,
            json!([[i64::MIN, 1], [5, 1], [7, 1], [10, 1], [20, 1]]),
        ),
        (
            "CASE WHEN net IS NULL THEN 'unknown' ELSE \"area\" END",
            "utf8",
            true,
            json!([["east", 1], ["unknown", 1], ["west", 1], [null, 2]]),
        ),
    ] {
        let mut request = band_request(expression)?;
        request.query = request.query.replace("MEASURE(revenue) AS revenue, ", "");
        let compiled = compile_with_sources(&request, &providers)?;
        assert_eq!(
            serde_json::to_value(&compiled.output_schema()[0])?,
            json!({"name":"amount_band","type":tag,"nullable":nullable}),
            "{expression}"
        );
        assert_eq!(result_rows(&compiled).await?, expected, "{expression}");
    }
    Ok(())
}

#[test]
fn checks_all_result_types() -> TestResult {
    for expression in [
        "CASE WHEN net = '10' THEN 1 END",
        "CASE WHEN net IS NULL THEN area ELSE net END",
        "CASE WHEN net > 0 THEN 1 WHEN net > 1 THEN FALSE END",
        "CASE WHEN net IS NULL THEN NULL END",
        "CASE WHEN net IS NULL THEN NULL ELSE NULL END",
        "CASE WHEN net IS NULL THEN 9223372036854775808 END",
        "CASE WHEN net IS NULL THEN -9223372036854775809 END",
        "CASE WHEN net IS NULL THEN 1.5 END",
    ] {
        assert_failure(
            compile(&band_request(expression)?),
            ErrorCode::TypeError,
            Stage::Definition,
            EXPR_PATH,
        );
    }
    Ok(())
}

#[test]
fn enforces_dimension_scope_and_syntax() -> TestResult {
    for expression in [
        "CASE WHEN amount > 0 THEN 1 END",
        "CASE WHEN net > 0 THEN 1 WHEN net > 1 THEN revenue END",
        "CASE WHEN net IS NULL THEN net ELSE amount_band END",
        "CASE WHEN net IS NULL THEN \"NET\" END",
    ] {
        let mut request = band_request(expression)?;
        request.query = "SELECT MEASURE(orders) AS orders FROM sales_metrics".into();
        assert_failure(
            compile(&request),
            ErrorCode::UnknownField,
            Stage::Definition,
            EXPR_PATH,
        );
    }
    for expression in [
        "CASE net WHEN 1 THEN 2 END",
        "CASE WHEN net > 0 THEN CASE WHEN net > 1 THEN 1 END END",
        "CASE WHEN TRUE THEN 1 END",
        "CASE WHEN net = net THEN 1 END",
        "CASE WHEN net > 0 THEN s.amount END",
        "CASE WHEN net > 0 THEN net ^ 2 END",
        "CASE WHEN net > 0 THEN CAST(net AS TEXT) END",
        "CASE WHEN net > 0 THEN reverse(area) END",
        "CASE WHEN net > 0 THEN SUM(net) END",
        "CASE WHEN net > 0 THEN MEASURE(revenue) END",
        "1",
    ] {
        assert_failure(
            compile(&band_request(expression)?),
            ErrorCode::UnsupportedSyntax,
            Stage::Definition,
            EXPR_PATH,
        );
    }
    for expression in ["CASE WHEN net > 0 THEN 1", "CASE WHEN net > 0 THEN 1 END;"] {
        assert_failure(
            compile(&band_request(expression)?),
            ErrorCode::SqlParseError,
            Stage::Definition,
            EXPR_PATH,
        );
    }
    let mut request = band_request(BAND)?;
    request.query = request.query.replace("GROUP BY", "WHERE net > 0 GROUP BY");
    assert_failure(
        compile(&request),
        ErrorCode::UnknownField,
        Stage::QueryBind,
        "/query",
    );
    Ok(())
}

#[test]
fn enforces_case_budgets() -> TestResult {
    let sized = |size: usize| format!("{BAND}/*{}*/", "x".repeat(size - BAND.len() - 4));
    let nested = |depth| {
        format!(
            "CASE WHEN {}net > 0{} THEN 1 END",
            "(".repeat(depth),
            ")".repeat(depth)
        )
    };
    let negated = |depth| format!("CASE WHEN {}net > 0 THEN 1 END", "NOT ".repeat(depth));
    let wide = format!("CASE {} END", "WHEN NOT net > 0 THEN -1 ".repeat(100));
    for expression in [sized(16384), nested(61), negated(61), wide] {
        compile(&band_request(&expression)?)?;
    }
    for expression in [
        sized(16385),
        nested(62),
        nested(1024),
        negated(62),
        negated(1024),
    ] {
        assert_failure(
            compile(&band_request(&expression)?),
            ErrorCode::ResourceLimit,
            Stage::Request,
            EXPR_PATH,
        );
    }
    Ok(())
}

#[tokio::test]
async fn production_case_never_scans() -> TestResult {
    assert_no_join_scans(&compile(&band_request(BAND)?)?).await
}
