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

pub async fn temporal_filter() -> Result<Vec<Case>> {
    let batch = calendar_events()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/temporal_filter.json"
    ))?;
    let mut cases = vec![
        check_case(
            "filter_quarter",
            &request,
            table.clone(),
            rows("2024-01-01 2"),
        )
        .await?,
    ];
    request.metric_view.definition = request.metric_view.definition.replace(
        "occurred_at < TIMESTAMP '2024-04-01 04:00:00'",
        "DATE_TRUNC('quarter', CAST(occurred_at AT TIME ZONE 'America/New_York' AS DATE)) = DATE '2024-01-01'",
    );
    cases.push(
        check_case(
            "filter_bucket",
            &request,
            table.clone(),
            rows("2024-01-01 2"),
        )
        .await?,
    );
    request.query = request.query.replace("2024-03-31", "2024-04-01");
    cases.push(check_case("filter_group_empty", &request, table.clone(), rows("")).await?);
    request = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/temporal_types.json"
    ))?;
    request.catalog.tables[0].name = "calendar_events".into();
    request.metric_view.definition = request
        .metric_view
        .definition
        .replace("temporal_events", "calendar_events");
    for (name, predicate, expected) in [
        (
            "filter_negative",
            "instant = TIMESTAMP '1969-12-31 23:59:59.999999'",
            "1",
        ),
        ("filter_leap", "DATE '2024-02-29' = recorded", "1"),
        (
            "filter_empty",
            "instant >= TIMESTAMPTZ '2024-04-01T04:00:00Z' AND instant < TIMESTAMP '2024-04-01 04:00:00'",
            "0",
        ),
    ] {
        request.query =
            format!("SELECT MEASURE(instants) AS total FROM sales_metrics WHERE {predicate}");
        cases.push(check_case(name, &request, table.clone(), rows(expected)).await?);
    }

    let batch = temporal_events()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/temporal_types.json"
    ))?;
    let grouped = request.query.clone();
    for (name, predicate, expected) in [
        (
            "filter_spring",
            "instant >= TIMESTAMPTZ '2024-03-10 00:00:00-05:00' AND instant < TIMESTAMPTZ '2024-03-11 00:00:00-04:00'",
            "2024-03-10 3",
        ),
        (
            "filter_spring_day",
            "business_day = DATE '2024-03-10'",
            "2024-03-10 3",
        ),
        (
            "filter_fall",
            "TIMESTAMPTZ '2024-11-03 00:00:00-04:00' <= instant AND instant < TIMESTAMPTZ '2024-11-04 00:00:00-05:00'",
            "2024-11-03 4",
        ),
        (
            "filter_fall_day",
            "business_day = DATE '2024-11-03'",
            "2024-11-03 4",
        ),
        (
            "filter_repeat",
            "instant = TIMESTAMPTZ '2024-11-03 01:30:00-04:00' OR instant = TIMESTAMPTZ '2024-11-03 01:30:00-05:00' OR instant IS NULL",
            "2024-11-03 2\nNULL 0",
        ),
    ] {
        request.query = grouped.replace("GROUP BY", &format!("WHERE {predicate} GROUP BY"));
        cases.push(check_case(name, &request, table.clone(), rows(expected)).await?);
    }
    Ok(cases)
}
