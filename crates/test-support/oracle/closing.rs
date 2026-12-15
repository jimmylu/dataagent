use datafusion::arrow::array::{Decimal128Array, Int64Array};

use super::*;

pub const REQUEST: &[u8] = include_bytes!("../../metric-doris/src/models/inventory_snapshots.json");

type Snapshot = (
    Option<i64>,
    i64,
    Option<i32>,
    i64,
    Option<i64>,
    Option<i128>,
);

const DATA: [Snapshot; 12] = [
    (Some(1), 11, Some(19781), 1, Some(100), Some(99900)),
    (Some(1), 11, Some(19782), 1, Some(3), Some(305)),
    (Some(1), 12, Some(19783), 1, Some(5), Some(550)),
    (Some(1), 11, Some(19784), 0, Some(70), Some(7000)),
    (Some(2), 21, Some(19781), 1, Some(9), Some(900)),
    (Some(1), 11, Some(19782), 1, Some(4), Some(405)),
    (Some(1), 12, Some(19782), 1, Some(8), Some(800)),
    (Some(2), 21, Some(19783), 1, None, None),
    (None, 31, Some(19782), 1, Some(2), Some(-125)),
    (Some(3), 41, None, 1, Some(99), Some(9900)),
    (Some(1), 11, Some(19785), 1, Some(1), Some(100)),
    (Some(4), 51, Some(19780), 1, Some(6), Some(600)),
];

pub fn snapshots() -> Result<RecordBatch> {
    let amount =
        Decimal128Array::from_iter(DATA.map(|row| row.5)).with_precision_and_scale(12, 2)?;
    Ok(RecordBatch::try_from_iter_with_nullable([
        (
            "region",
            Arc::new(Int64Array::from_iter(DATA.map(|row| row.0))) as _,
            true,
        ),
        (
            "warehouse",
            Arc::new(Int64Array::from_iter_values(DATA.map(|row| row.1))) as _,
            false,
        ),
        (
            "snapshot_day",
            Arc::new(Date32Array::from_iter(DATA.map(|row| row.2))) as _,
            true,
        ),
        (
            "approved",
            Arc::new(Int64Array::from_iter_values(DATA.map(|row| row.3))) as _,
            false,
        ),
        (
            "quantity",
            Arc::new(Int64Array::from_iter(DATA.map(|row| row.4))) as _,
            true,
        ),
        ("amount", Arc::new(amount) as _, true),
    ])?)
}

pub async fn cases() -> Result<Vec<Case>> {
    let batch = snapshots()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(REQUEST)?;
    let original = request.query.clone();
    let global = original
        .replace("region, ", "")
        .replace(" GROUP BY region ORDER BY region", "");
    let mut cases = Vec::new();
    for (name, query, expected) in [
        (
            "closing_regions",
            original.clone(),
            "1 12 12.60\n2 NULL NULL\nNULL 2 -1.25",
        ),
        ("closing_global", global.clone(), "14 11.35"),
        (
            "closing_leap",
            original.replace("2024-03-03", "2024-03-01"),
            "1 15 15.10\n2 9 9.00\nNULL 2 -1.25",
        ),
        (
            "closing_empty",
            global.replace("2024-02-28", "2024-03-02"),
            "NULL NULL",
        ),
        (
            "closing_no_groups",
            original.replace("2024-02-28", "2024-03-02"),
            "",
        ),
    ] {
        request.query = query;
        cases.push(check_case(name, &request, table.clone(), rows(expected)).await?);
    }
    Ok(cases)
}

#[test]
fn closing_sum_merge_state() {
    use std::collections::BTreeMap;
    type State = (i32, Option<i64>, Option<i128>);
    fn merge(left: State, right: State) -> State {
        match left.0.cmp(&right.0) {
            std::cmp::Ordering::Less => right,
            std::cmp::Ordering::Greater => left,
            std::cmp::Ordering::Equal => (
                left.0,
                left.1.into_iter().chain(right.1).reduce(std::ops::Add::add),
                left.2.into_iter().chain(right.2).reduce(std::ops::Add::add),
            ),
        }
    }
    for size in 1..=DATA.len() {
        let mut combined = BTreeMap::new();
        for chunk in DATA.chunks(size).rev() {
            let mut partial = BTreeMap::new();
            for &(region, warehouse, day, approved, units, cents) in chunk {
                if let Some(day @ 19781..=19784) = day
                    && approved == 1
                {
                    let row = (day, units, cents);
                    partial
                        .entry((region, warehouse))
                        .and_modify(|state| *state = merge(*state, row))
                        .or_insert(row);
                }
            }
            for (key, row) in partial {
                combined
                    .entry(key)
                    .and_modify(|state| *state = merge(*state, row))
                    .or_insert(row);
            }
        }
        assert_eq!(combined.len(), 4);
        assert_eq!(combined[&(Some(2), 21)], (19783, None, None));
        assert_eq!(combined.values().filter_map(|row| row.1).sum::<i64>(), 14);
        assert_eq!(
            combined.values().filter_map(|row| row.2).sum::<i128>(),
            1135
        );
    }
}
