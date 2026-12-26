use super::*;
use datafusion::arrow::datatypes::TimeUnit;

fn events() -> TestResult<CompileRequest> {
    Ok(CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/temporal_types.json"
    ))?)
}

#[test]
fn binds_temporal_types() -> TestResult {
    let mut input = events()?;
    input.query = "SELECT recorded, instant, utc_day FROM sales_metrics WHERE instant IS NOT NULL GROUP BY recorded, instant, utc_day ORDER BY instant".into();
    for source in [
        "temporal_events",
        "SELECT recorded_on, occurred_at FROM temporal_events",
    ] {
        input.metric_view.definition = events()?
            .metric_view
            .definition
            .replace("temporal_events", source);
        input.catalog.tables[0].columns[1].nullable = false;
        assert_eq!(
            serde_json::to_value(compile(&input)?.output_schema())?,
            json!([
                {"name":"recorded","type":"date","nullable":true},
                {"name":"instant","type":"timestamp","nullable":false},
                {"name":"utc_day","type":"date","nullable":false}
            ])
        );
    }
    for (unit, zone) in [
        (TimeUnit::Microsecond, None),
        (TimeUnit::Microsecond, Some("Asia/Shanghai")),
        (TimeUnit::Millisecond, Some("UTC")),
        (TimeUnit::Nanosecond, Some("UTC")),
    ] {
        let schema = Arc::new(Schema::new(vec![
            Field::new("recorded_on", DataType::Date32, true),
            Field::new(
                "occurred_at",
                DataType::Timestamp(unit, zone.map(Into::into)),
                false,
            ),
        ]));
        let table = Arc::new(MemTable::try_new(schema, vec![vec![]])?);
        assert_failure(
            compile_with_source(&input, table),
            ErrorCode::InvalidRequest,
            Stage::Request,
            "/catalog/tables/0/columns",
        );
    }
    Ok(())
}

#[test]
fn rejects_invalid_temporal_types() -> TestResult {
    use ErrorCode::{TypeError, UnsupportedSyntax};
    for tag in ["datetime", "timestamp(3)", "Date", "timestamptz"] {
        let mut input = events()?;
        input.catalog.tables[0].columns[1].data_type = tag.into();
        assert_failure(
            compile(&input),
            ErrorCode::UnsupportedType,
            Stage::Catalog,
            "/catalog/tables/0/columns/1/type",
        );
    }
    for (expr, code) in [
        ("CAST(recorded_on AS DATE)", TypeError),
        (
            "CAST(occurred_at AT TIME ZONE 'Bad/Zone' AS DATE)",
            TypeError,
        ),
        ("CAST(occurred_at AT TIME ZONE '+08:00' AS DATE)", TypeError),
        (
            "CAST(occurred_at AT TIME ZONE recorded_on AS DATE)",
            UnsupportedSyntax,
        ),
        ("occurred_at AT TIME ZONE 'UTC'", UnsupportedSyntax),
        ("CAST(occurred_at AS TEXT)", UnsupportedSyntax),
        ("occurred_at + 1", TypeError),
        ("COALESCE(recorded_on, occurred_at)", TypeError),
    ] {
        let mut input = events()?;
        input.metric_view.definition = input.metric_view.definition.replace(
            "CAST(occurred_at AT TIME ZONE 'America/New_York' AS DATE)",
            expr,
        );
        assert_failure(
            compile(&input),
            code,
            Stage::Definition,
            "/metric_view/definition/dimensions/0/expr",
        );
    }
    for aggregate in ["SUM", "AVG", "MIN", "MAX"] {
        let mut input = events()?;
        input.metric_view.definition = input
            .metric_view
            .definition
            .replace("COUNT(recorded_on)", &format!("{aggregate}(recorded_on)"));
        assert_failure(
            compile(&input),
            TypeError,
            Stage::Definition,
            "/metric_view/definition/measures/1/expr",
        );
    }
    Ok(())
}
