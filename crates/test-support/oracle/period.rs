use datafusion::arrow::array::{Decimal128Array, Int64Array, timezone::Tz};
use datafusion::arrow::compute::kernels::cast_utils::string_to_datetime;

use super::*;

pub const REQUEST: &[u8] = include_bytes!("../../metric-doris/src/models/period_sales.json");

pub fn sales() -> Result<RecordBatch> {
    let rows = [
        ("2023-02-28T12:00:00Z", 1, Some(1000)),
        ("2023-03-01T12:00:00Z", 1, Some(2500)),
        ("2023-03-03T12:00:00Z", 1, Some(800)),
        ("2024-02-01T04:59:59.999999Z", 1, Some(1200)),
        ("2024-02-28T12:00:00Z", 1, Some(0)),
        ("2024-02-29T05:00:00Z", 1, Some(1000)),
        ("2024-03-01T04:59:59.999999Z", 1, Some(500)),
        ("2024-03-01T05:00:00Z", 1, Some(2000)),
        ("2024-03-02T12:00:00Z", 0, Some(9900)),
        ("2024-03-03T12:00:00Z", 1, Some(900)),
        ("2024-03-04T12:00:00Z", 1, None),
    ];
    let zone = "UTC".parse::<Tz>()?;
    let mut times = Vec::new();
    for (time, _, _) in rows {
        times.push(string_to_datetime(&zone, time)?.timestamp_micros());
    }
    let dates = TimestampMicrosecondArray::from(times).with_timezone("UTC");
    let paid = Int64Array::from_iter_values(rows.map(|row| row.1));
    let amount =
        Decimal128Array::from_iter(rows.map(|row| row.2)).with_precision_and_scale(12, 2)?;
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("ordered_at", Arc::new(dates) as _, true),
        ("paid", Arc::new(paid) as _, false),
        ("amount", Arc::new(amount) as _, true),
    ])?)
}

pub async fn comparisons() -> Result<Vec<Case>> {
    let batch = sales()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(REQUEST)?;
    let daily = request.query.clone();
    let range = "business_day >= DATE '2024-02-28' AND business_day < DATE '2024-03-05'";
    let mut cases = Vec::new();
    for (name, query, expected) in [
        (
            "period_daily",
            daily.clone(),
            "2024-02-28 0.00 NULL 10.00 NULL -1.000000\n\
             2024-02-29 15.00 0.00 10.00 NULL 0.500000\n\
             2024-03-01 20.00 15.00 25.00 0.333333 -0.200000\n\
             2024-03-03 9.00 NULL 8.00 NULL 0.125000\n\
             2024-03-04 NULL 9.00 NULL NULL NULL",
        ),
        (
            "period_monthly",
            daily
                .replace("business_day", "business_month")
                .replace("2024-02-28", "2024-02-01")
                .replace("2024-03-05", "2024-04-01"),
            "2024-02-01 15.00 12.00 10.00 0.250000 0.500000\n\
             2024-03-01 29.00 15.00 33.00 0.933333 -0.121212",
        ),
        (
            "period_single",
            daily.replace(range, "business_day = DATE '2024-03-01'"),
            "2024-03-01 20.00 15.00 25.00 0.333333 -0.200000",
        ),
        (
            "period_empty",
            daily.replace(range, "business_day = DATE '2024-03-02'"),
            "",
        ),
    ] {
        request.query = query;
        let case = check_case(name, &request, table.clone(), rows(expected)).await?;
        let key = if name == "period_monthly" {
            "business_month"
        } else {
            "business_day"
        };
        let schema = [
            (key, "date"),
            ("gmv", "decimal(22,2)"),
            ("prior", "decimal(22,2)"),
            ("last_year", "decimal(22,2)"),
            ("pop", "decimal(38,6)"),
            ("yoy", "decimal(38,6)"),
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
