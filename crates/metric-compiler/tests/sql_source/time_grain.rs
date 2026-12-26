use super::*;
use datafusion::arrow::array::{Date32Array, TimestampMicrosecondArray};

fn calendar() -> TestResult<CompileRequest> {
    Ok(CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/time_grain.json"
    ))?)
}

fn provider(days: Vec<i32>, times: Vec<i64>) -> TestResult<Arc<MemTable>> {
    let times = TimestampMicrosecondArray::from(times).with_timezone("UTC");
    let batch = RecordBatch::try_from_iter_with_nullable([
        ("recorded_on", Arc::new(Date32Array::from(days)) as _, false),
        ("occurred_at", Arc::new(times) as _, false),
    ])?;
    Ok(Arc::new(MemTable::try_new(
        batch.schema(),
        vec![vec![batch]],
    )?))
}

#[tokio::test]
async fn executes_time_grain() -> TestResult {
    let mut input = calendar()?;
    for column in &mut input.catalog.tables[0].columns {
        column.nullable = false;
    }
    input.query = "SELECT week_start, day_start FROM sales_metrics GROUP BY week_start, day_start ORDER BY week_start".into();
    let days = [-171606, 18628, 193943];
    let times = days.map(|day| i64::from(day) * 86_400_000_000 + 1);
    for source in [
        "calendar_events",
        "SELECT recorded_on, occurred_at FROM calendar_events",
    ] {
        input.metric_view.definition = calendar()?
            .metric_view
            .definition
            .replace("calendar_events", source)
            .replacen(
                "DATE_TRUNC('week', recorded_on)",
                "date_trunc('WeEk', COALESCE(recorded_on, NULL))",
                1,
            );
        let compiled = compile_with_source(&input, provider(days.to_vec(), times.to_vec())?)?;
        assert_eq!(
            serde_json::to_value(compiled.output_schema())?,
            json!([
                {"name":"week_start","type":"date","nullable":false},
                {"name":"day_start","type":"timestamp","nullable":false}
            ])
        );
        let mut actual = Vec::new();
        for batch in execute(&compiled).await? {
            for index in 0..batch.num_rows() {
                actual.push((
                    ScalarValue::try_from_array(batch.column(0), index)?,
                    ScalarValue::try_from_array(batch.column(1), index)?,
                ));
            }
        }
        let expected = [-171608, 18624, 193939]
            .into_iter()
            .zip(times)
            .map(|(day, time)| {
                (
                    ScalarValue::Date32(Some(day)),
                    ScalarValue::TimestampMicrosecond(Some(time - 1), Some("UTC".into())),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
    }
    for (day, time) in [(i32::MAX, 0), (0, i64::MIN)] {
        let compiled = compile_with_source(&input, provider(vec![day], vec![time])?)?;
        let error = execute(&compiled)
            .await
            .err()
            .ok_or("expected calendar error")?;
        assert!(error.to_string().contains("out of range"), "{error}");
    }
    Ok(())
}

#[test]
fn rejects_invalid_time_grain() -> TestResult {
    use ErrorCode::{TypeError, UnknownField, UnsupportedSyntax};
    for (expression, code) in [
        ("DATE_TRUNC('hour', recorded_on)", TypeError),
        ("DATE_TRUNC('week'';--', recorded_on)", TypeError),
        ("DATE_TRUNC('week', NULL)", TypeError),
        ("DATE_TRUNC('week', '2024-01-01')", TypeError),
        ("DATE_TRUNC('week', 1)", TypeError),
        ("DATE_TRUNC('week', week_start)", UnknownField),
        ("DATE_TRUNC(recorded_on, recorded_on)", UnsupportedSyntax),
        ("DATE_TRUNC('week')", UnsupportedSyntax),
        ("DATE_TRUNC('week', recorded_on, 'UTC')", UnsupportedSyntax),
        (
            "DATE_TRUNC(DISTINCT 'week', recorded_on)",
            UnsupportedSyntax,
        ),
        ("DATE_TRUNC('week', recorded_on) OVER ()", UnsupportedSyntax),
    ] {
        let mut input = calendar()?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("DATE_TRUNC('month', recorded_on)", expression);
        assert_failure(
            compile(&input),
            code,
            Stage::Definition,
            "/metric_view/definition/dimensions/2/expr",
        );
    }
    let mut input = calendar()?;
    input.metric_view.definition = input
        .metric_view
        .definition
        .replace("DISTINCT DATE_TRUNC('week'", "DISTINCT DATE_TRUNC('epoch'");
    assert_failure(
        compile(&input),
        TypeError,
        Stage::Definition,
        "/metric_view/definition/measures/1/expr",
    );
    let mut input = calendar()?;
    input.query =
        "SELECT DATE_TRUNC('year', week_start) FROM sales_metrics GROUP BY week_start".into();
    assert_failure(
        compile(&input),
        UnsupportedSyntax,
        Stage::QueryBind,
        "/query",
    );
    let mut input = calendar()?;
    input.metric_view.definition = input.metric_view.definition.replace(
        "calendar_events",
        "SELECT DATE_TRUNC('year', recorded_on) AS recorded_on, occurred_at FROM calendar_events",
    );
    assert_failure(
        compile(&input),
        UnsupportedSyntax,
        Stage::Definition,
        SOURCE_PATH,
    );
    Ok(())
}
