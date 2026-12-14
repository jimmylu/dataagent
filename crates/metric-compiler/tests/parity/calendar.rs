use super::*;

pub(super) fn calendar_events() -> Result<RecordBatch> {
    let dates = Date32Array::from(vec![
        Some(-1),
        Some(18627),
        Some(18628),
        Some(18630),
        Some(18631),
        Some(19782),
        Some(19813),
        Some(19814),
        Some(19814),
        None,
    ]);
    let instants = TimestampMicrosecondArray::from(vec![
        Some(-1),
        Some(1609459199999999),
        Some(1609466400000000),
        Some(1609675200000000),
        Some(1609722000000000),
        Some(1709208000000000),
        Some(1711929599999999),
        Some(1711943999999999),
        Some(1711944000000000),
        None,
    ])
    .with_timezone("UTC");
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("recorded_on", Arc::new(dates) as _, true),
        ("occurred_at", Arc::new(instants) as _, true),
    ])?)
}

pub async fn time_grain() -> Result<Vec<Case>> {
    let batch = calendar_events()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/time_grain.json"
    ))?;
    let mut cases = Vec::new();
    let grouped = request.query.clone();
    for (name, dimension, expected) in [
        (
            "grain_day",
            "day_start",
            "1969-12-31T00:00:00.000000Z 1
            2020-12-31T00:00:00.000000Z 1
            2021-01-01T00:00:00.000000Z 1
            2021-01-03T00:00:00.000000Z 1
            2021-01-04T00:00:00.000000Z 1
            2024-02-29T00:00:00.000000Z 1
            2024-03-31T00:00:00.000000Z 1
            2024-04-01T00:00:00.000000Z 2
            NULL 0",
        ),
        (
            "grain_week",
            "week_start",
            "1969-12-29 1\n2020-12-28 3\n2021-01-04 1\n2024-02-26 1\n2024-03-25 1\n2024-04-01 2\nNULL 0",
        ),
        (
            "grain_month",
            "month_start",
            "1969-12-01 1\n2020-12-01 1\n2021-01-01 3\n2024-02-01 1\n2024-03-01 1\n2024-04-01 2\nNULL 0",
        ),
        (
            "grain_quarter",
            "quarter_start",
            "1969-10-01 1\n2020-10-01 1\n2021-01-01 3\n2024-01-01 2\n2024-04-01 2\nNULL 0",
        ),
        (
            "grain_year",
            "year_start",
            "1969-01-01T00:00:00.000000Z 1
            2020-01-01T00:00:00.000000Z 1
            2021-01-01T00:00:00.000000Z 3
            2024-01-01T00:00:00.000000Z 4
            NULL 0",
        ),
        (
            "grain_ny_week",
            "local_week",
            "1969-12-29 1\n2020-12-28 4\n2024-02-26 1\n2024-03-25 2\n2024-04-01 1\nNULL 0",
        ),
        (
            "grain_ny_quarter",
            "local_quarter",
            "1969-10-01 1\n2020-10-01 2\n2021-01-01 2\n2024-01-01 3\n2024-04-01 1\nNULL 0",
        ),
    ] {
        request.query = grouped.replace("week_start", dimension);
        cases.push(check_case(name, &request, table.clone(), rows(expected)).await?);
    }
    request.query = "SELECT MEASURE(active_weeks) AS weeks FROM sales_metrics".into();
    cases.push(check_case("grain_distinct", &request, table.clone(), rows("6")).await?);
    request
        .query
        .push_str(" WHERE week_start IS NULL AND week_start IS NOT NULL");
    cases.push(check_case("grain_empty", &request, table, rows("0")).await?);
    Ok(cases)
}
