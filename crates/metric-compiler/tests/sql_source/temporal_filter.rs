use super::*;
use datafusion::arrow::array::{Date32Array, TimestampMicrosecondArray};

fn request() -> TestResult<CompileRequest> {
    Ok(CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/temporal_types.json"
    ))?)
}

#[tokio::test]
async fn executes_temporal_filter() -> TestResult {
    let days = Date32Array::from(vec![-171606, -1, 0, 19782, 193943]);
    let times = TimestampMicrosecondArray::from(vec![
        -171606 * 86_400_000_000,
        -1,
        0,
        1709208000000000,
        193943 * 86_400_000_000 + 1,
    ])
    .with_timezone("UTC");
    let batch = RecordBatch::try_from_iter_with_nullable([
        ("recorded_on", Arc::new(days) as _, true),
        ("occurred_at", Arc::new(times) as _, true),
    ])?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    for source in [
        "temporal_events",
        "SELECT recorded_on, occurred_at FROM temporal_events WHERE DATE '1500-02-28' <= recorded_on",
    ] {
        let mut input = request()?;
        input.metric_view.definition = input.metric_view.definition
            .replace("temporal_events", source)
            .replace("COUNT(recorded_on)", "COUNT(CASE WHEN CAST(occurred_at AS DATE) < DATE '1970-01-01' THEN recorded_on END)");
        input
            .metric_view
            .definition
            .push_str("filter: DATE_TRUNC('year', recorded_on) IS NOT NULL\n");
        for (predicate, expected) in [
            ("DATE '1500-02-28' >= recorded", json!([[1, 1]])),
            (
                "TIMESTAMP '1970-01-01 00:00:00' > instant AND instant >= TIMESTAMPTZ '1970-01-01T05:29:59.999999+05:30'",
                json!([[1, 1]]),
            ),
            (
                "instant = TIMESTAMP WITH TIME ZONE '2500-12-31T00:00:00.000001Z'",
                json!([[1, 0]]),
            ),
            (
                "NOT (recorded <> DATE '2024-02-29') OR instant = TIMESTAMP '1970-01-01T00:00:00.0'",
                json!([[2, 0]]),
            ),
            ("TIMESTAMP '1970-01-01 00:00:00' < instant", json!([[2, 0]])),
        ] {
            input.query = format!(
                "SELECT MEASURE(instants) AS total, MEASURE(dates) AS early FROM sales_metrics WHERE {predicate}"
            );
            let compiled = compile_with_source(&input, table.clone())?;
            assert_eq!(result_rows(&compiled).await?, expected, "{predicate}");
        }
    }
    Ok(())
}

#[test]
fn rejects_invalid_temporal_filter() -> TestResult {
    use ErrorCode::{TypeError, UnknownField, UnsupportedSyntax};
    for predicate in [
        "recorded = '2024-02-29'",
        "recorded = DATE '2023-02-29'",
        "recorded = DATE '2024-2-29'",
        "recorded = DATE '0000-01-01'",
        "instant = DATE '2024-02-29'",
        "instant = TIMESTAMP '2024-02-29 12:00:00Z'",
        "instant = TIMESTAMP '2024-02-29 12:00:00.0000001'",
        "instant = TIMESTAMP '2024-02-29 12:00:60'",
        "instant = TIMESTAMP '2024-02-29 24:00:00'",
        "instant = TIMESTAMPTZ '2024-02-29 12:00:00'",
        "instant = TIMESTAMPTZ '2024-02-29 12:00:00+14:01'",
        "instant = TIMESTAMPTZ '0001-01-01 00:00:00+01:00'",
        "instant = TIMESTAMPTZ '9999-12-31 23:59:59-01:00'",
        "instant = TIMESTAMPTZ '2024-11-03 01:30:00 America/New_York'",
        "instant = TIMESTAMP '2024-02-29T12:00:0秒'",
    ] {
        let mut input = request()?;
        input.query =
            format!("SELECT MEASURE(dates) AS total FROM sales_metrics WHERE {predicate}");
        assert_failure(compile(&input), TypeError, Stage::Plan, "/query");
    }
    for (predicate, code) in [
        (
            "occurred_at = TIMESTAMP '2000-01-01 00:00:00'",
            UnknownField,
        ),
        (
            "CAST(instant AS DATE) = DATE '2024-01-01'",
            UnsupportedSyntax,
        ),
        (
            "instant = TIMESTAMP(3) '2024-01-01 00:00:00'",
            UnsupportedSyntax,
        ),
    ] {
        let mut input = request()?;
        input.query =
            format!("SELECT MEASURE(dates) AS total FROM sales_metrics WHERE {predicate}");
        assert_failure(compile(&input), code, Stage::QueryBind, "/query");
    }
    let mut input = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/temporal_filter.json"
    ))?;
    let definition = input.metric_view.definition.clone();
    for (from, to, code, path) in [
        ("2024-02-29", "2024-02-30", TypeError, SOURCE_PATH),
        (
            "04:00:00",
            "04:60:00",
            TypeError,
            "/metric_view/definition/filter",
        ),
        (
            "occurred_at <",
            "COALESCE(occurred_at, occurred_at) <",
            UnsupportedSyntax,
            "/metric_view/definition/filter",
        ),
        (
            "occurred_at <",
            "DATE_TRUNC('day', instant) <",
            UnknownField,
            "/metric_view/definition/filter",
        ),
    ] {
        input.metric_view.definition = definition.replace(from, to);
        assert_failure(compile(&input), code, Stage::Definition, path);
    }
    Ok(())
}
