use datafusion::arrow::array::{Decimal128Array, Int64Array, timezone::Tz};
use datafusion::arrow::compute::kernels::cast_utils::string_to_datetime;

use super::*;

pub const REQUEST: &[u8] = include_bytes!("../../metric-doris/src/models/activity_events.json");

pub fn events() -> Result<RecordBatch> {
    let events = [
        ("2023-12-30T12:00:00Z", 1, Some(1000), 1, 2),
        ("2024-01-01T04:59:59.999999Z", 1, Some(2000), 1, 8),
        ("2024-01-01T05:00:00Z", 1, Some(500), 0, 0),
        ("2024-01-15T12:00:00Z", 0, Some(9900), 5, 6),
        ("2024-01-31T12:00:00Z", 1, Some(1500), 2, 4),
        ("2024-02-01T12:00:00Z", 1, None, 1, 1),
        ("2024-02-29T12:00:00Z", 1, Some(1000), 0, 5),
        ("2024-03-01T04:59:59.999999Z", 1, Some(2000), 2, 4),
        ("2024-03-01T05:00:00Z", 1, Some(700), 1, 2),
        ("2024-03-03T12:00:00Z", 1, Some(300), 0, 8),
    ];
    let zone = "UTC".parse::<Tz>()?;
    let mut times = Vec::new();
    for (time, ..) in events {
        times.push(string_to_datetime(&zone, time)?.timestamp_micros());
    }
    let dates = TimestampMicrosecondArray::from(times).with_timezone("UTC");
    let amount =
        Decimal128Array::from_iter(events.map(|row| row.2)).with_precision_and_scale(12, 2)?;
    let integers = |values| Arc::new(Int64Array::from_iter_values(values)) as _;
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("occurred_at", Arc::new(dates) as _, true),
        ("approved", integers(events.map(|row| row.1)), false),
        ("amount", Arc::new(amount) as _, true),
        ("converted", integers(events.map(|row| row.3)), false),
        ("click_count", integers(events.map(|row| row.4)), false),
    ])?)
}

pub async fn cases() -> Result<Vec<Case>> {
    let batch = events()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(REQUEST)?;
    let original = request.query.clone();
    let range = "business_day >= DATE '2024-02-01' AND business_day < DATE '2024-03-04'";
    let mut cases = Vec::new();
    for (name, predicate, expected) in [
        (
            "to_date_partial",
            range,
            "2024-02-01 NULL NULL 20.00 1.0000 0.6000\n\
             2024-02-29 30.00 30.00 50.00 0.3000 0.3571\n\
             2024-03-01 7.00 7.00 57.00 0.5000 0.3750\n\
             2024-03-03 3.00 10.00 60.00 0.1000 0.2500",
        ),
        (
            "to_date_rollover",
            "business_day >= DATE '2023-12-31' AND business_day < DATE '2024-01-02'",
            "2023-12-31 20.00 30.00 30.00 0.2000 0.2000\n\
             2024-01-01 5.00 5.00 5.00 NULL NULL",
        ),
        (
            "to_date_single",
            "business_day = DATE '2024-02-29'",
            "2024-02-29 30.00 30.00 50.00 0.3000 0.3571",
        ),
        ("to_date_empty", "business_day = DATE '2024-01-15'", ""),
    ] {
        request.query = original.replace(range, predicate);
        let case = check_case(name, &request, table.clone(), rows(expected)).await?;
        let schema = [
            ("business_day", "date"),
            ("daily", "decimal(22,2)"),
            ("month_gmv", "decimal(22,2)"),
            ("year_gmv", "decimal(22,2)"),
            ("month_rate", "decimal(23,4)"),
            ("year_rate", "decimal(23,4)"),
        ]
        .map(|(name, kind)| Column {
            name: name.into(),
            data_type: kind.into(),
            nullable: true,
        });
        assert_eq!(case.candidate.output_schema, schema);
        cases.push(case);
    }
    Ok(cases)
}
