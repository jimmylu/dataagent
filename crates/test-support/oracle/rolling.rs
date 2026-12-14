use datafusion::arrow::array::{Decimal128Array, Int64Array, timezone::Tz};
use datafusion::arrow::compute::kernels::cast_utils::string_to_datetime;

use super::*;

pub const REQUEST: &[u8] = include_bytes!("../../metric-doris/src/models/rolling_events.json");

pub fn events() -> Result<RecordBatch> {
    let events = [
        ("2024-02-10T04:59:59.999999Z", 1, Some(10000), Some(9)),
        ("2024-02-10T05:00:00Z", 1, Some(1000), Some(4)),
        ("2024-03-04T04:59:59.999999Z", 1, Some(300), Some(3)),
        ("2024-03-04T05:00:00Z", 1, Some(400), Some(1)),
        ("2024-03-09T12:00:00Z", 0, Some(9900), Some(8)),
        ("2024-03-10T06:59:59Z", 1, Some(500), Some(1)),
        ("2024-03-11T03:59:59.999999Z", 1, Some(600), Some(2)),
        ("2024-03-11T04:00:00Z", 1, Some(700), None),
        ("2024-06-01T12:00:00Z", 1, None, None),
        ("2024-10-28T04:00:00Z", 1, Some(100), Some(5)),
        ("2024-11-03T05:30:00Z", 1, Some(200), Some(6)),
        ("2024-11-03T06:30:00Z", 1, Some(300), Some(6)),
    ];
    let zone = "UTC".parse::<Tz>()?;
    let mut times = Vec::new();
    for (time, ..) in events {
        times.push(string_to_datetime(&zone, time)?.timestamp_micros());
    }
    let dates = TimestampMicrosecondArray::from(times).with_timezone("UTC");
    let approved = Int64Array::from_iter_values(events.map(|row| row.1));
    let amount =
        Decimal128Array::from_iter(events.map(|row| row.2)).with_precision_and_scale(12, 2)?;
    let users = Int64Array::from_iter(events.map(|row| row.3));
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("occurred_at", Arc::new(dates) as _, true),
        ("approved", Arc::new(approved) as _, false),
        ("amount", Arc::new(amount) as _, true),
        ("user_id", Arc::new(users) as _, true),
    ])?)
}

pub async fn cases() -> Result<Vec<Case>> {
    let batch = events()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(REQUEST)?;
    let original = request.query.clone();
    let range = "business_day >= DATE '2024-03-09' AND business_day < DATE '2024-03-13'";
    let mut cases = Vec::new();
    for (name, predicate, expected) in [
        (
            "rolling_spring",
            range,
            "2024-03-10 11.00 15.00 28.00 2 4\n2024-03-11 7.00 18.00 25.00 2 3",
        ),
        (
            "rolling_fall",
            "business_day = DATE '2024-11-03'",
            "2024-11-03 5.00 6.00 6.00 2 2",
        ),
        (
            "rolling_null",
            "business_day = DATE '2024-06-01'",
            "2024-06-01 NULL NULL NULL 0 0",
        ),
        ("rolling_empty", "business_day = DATE '2024-03-09'", ""),
    ] {
        request.query = original.replace(range, predicate);
        let case = check_case(name, &request, table.clone(), rows(expected)).await?;
        let schema = [
            ("business_day", "date", true),
            ("daily", "decimal(22,2)", true),
            ("sales_7d", "decimal(22,2)", true),
            ("sales_30d", "decimal(22,2)", true),
            ("users_7d", "int64", false),
            ("users_30d", "int64", false),
        ]
        .map(|(name, kind, nullable)| Column {
            name: name.into(),
            data_type: kind.into(),
            nullable,
        });
        assert_eq!(case.candidate.output_schema, schema);
        cases.push(case);
    }
    Ok(cases)
}
