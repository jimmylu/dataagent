use datafusion::arrow::array::{Decimal128Array, Int64Array};

use super::*;

pub const REQUEST: &[u8] = include_bytes!("../../metric-doris/src/models/store_lines.json");

pub fn lines() -> Result<RecordBatch> {
    let data = [
        (Some(1), 11, 1, Some(1000), 1, Some(1)),
        (Some(1), 11, 1, Some(2000), 1, Some(2)),
        (Some(1), 12, 1, Some(3000), 3, Some(2)),
        (Some(1), 12, 1, Some(3000), 3, Some(3)),
        (Some(1), 11, 0, Some(8000), 4, Some(4)),
        (Some(1), 91, 1, Some(9000), 5, Some(5)),
        (Some(2), 21, 1, Some(500), 1, Some(6)),
        (Some(2), 22, 1, Some(-500), 1, Some(6)),
        (Some(3), 31, 1, None, 1, None),
        (None, 41, 1, Some(400), 0, Some(7)),
        (None, 42, 1, Some(600), 0, Some(8)),
    ];
    let integers = |values| Arc::new(Int64Array::from_iter_values(values)) as _;
    let optional = |values| Arc::new(Int64Array::from_iter(values)) as _;
    let amount =
        Decimal128Array::from_iter(data.map(|row| row.3)).with_precision_and_scale(12, 2)?;
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("region", optional(data.map(|row| row.0)), true),
        ("store_id", integers(data.map(|row| row.1)), false),
        ("paid", integers(data.map(|row| row.2)), false),
        ("amount", Arc::new(amount) as _, true),
        ("units", integers(data.map(|row| row.4)), false),
        ("buyer_id", optional(data.map(|row| row.5)), true),
    ])?)
}

pub async fn cases() -> Result<Vec<Case>> {
    let batch = lines()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(REQUEST)?;
    let original = request.query.clone();
    let first = "1 11 30.00 90.00 0.333333 11.250000 3";
    let all = format!(
        "{first}\n1 12 60.00 90.00 0.666667 11.250000 3\n\
         2 21 5.00 0.00 NULL 0.000000 1\n2 22 -5.00 0.00 NULL 0.000000 1\n\
         3 31 NULL NULL NULL NULL 0\nNULL 41 4.00 10.00 0.400000 NULL 2\n\
         NULL 42 6.00 10.00 0.600000 NULL 2"
    );
    let mut cases = Vec::new();
    for (name, query, expected) in [
        ("fixed_all", original.clone(), all.as_str()),
        ("fixed_limit", format!("{original} LIMIT 1"), first),
        (
            "fixed_filtered",
            original.replace("< 90", "= 11"),
            "1 11 30.00 30.00 1.000000 15.000000 2",
        ),
        ("fixed_empty", original.replace("< 90", "< 0"), ""),
    ] {
        request.query = query;
        cases.push(check_case(name, &request, table.clone(), rows(expected)).await?);
    }
    Ok(cases)
}
