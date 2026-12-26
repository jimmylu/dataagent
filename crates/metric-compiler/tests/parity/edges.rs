use super::*;
use datafusion::arrow::array::{Date32Array, Int64Array};
use datafusion::arrow::record_batch::RecordBatch;

const MOVES: [(i64, i64, i32, i64); 4] = [
    (1, 11, 19781, 10),
    (2, 11, 19782, 1),
    (2, 11, 19781, 50),
    (2, 11, 19782, 3),
];

pub fn moves() -> Result<RecordBatch> {
    let integers = |values| Arc::new(Int64Array::from_iter_values(values)) as _;
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("region", integers(MOVES.map(|row| row.0)), true),
        ("warehouse", integers(MOVES.map(|row| row.1)), false),
        (
            "snapshot_day",
            Arc::new(Date32Array::from_iter_values(MOVES.map(|row| row.2))) as _,
            true,
        ),
        ("quantity", integers(MOVES.map(|row| row.3)), true),
    ])?)
}

#[test]
fn closing_keys_across_partitions() {
    fn combine(left: &mut (i32, i64), right: (i32, i64)) {
        match left.0.cmp(&right.0) {
            std::cmp::Ordering::Less => *left = right,
            std::cmp::Ordering::Equal => left.1 += right.1,
            std::cmp::Ordering::Greater => {}
        }
    }
    for size in 1..=MOVES.len() {
        for grouped in [true, false] {
            for reverse in [true, false] {
                let mut partitions = Vec::new();
                for chunk in MOVES.chunks(size) {
                    let mut partial = BTreeMap::new();
                    for &(region, warehouse, date, units) in chunk {
                        partial
                            .entry((grouped.then_some(region), warehouse))
                            .and_modify(|state| combine(state, (date, units)))
                            .or_insert((date, units));
                    }
                    partitions.push(partial);
                }
                if reverse {
                    partitions.reverse();
                }
                let mut merged = BTreeMap::new();
                for (key, value) in partitions.into_iter().flatten() {
                    merged
                        .entry(key)
                        .and_modify(|state| combine(state, value))
                        .or_insert(value);
                }
                if grouped {
                    assert_eq!(
                        merged,
                        BTreeMap::from([((Some(1), 11), (19781, 10)), ((Some(2), 11), (19782, 4))])
                    );
                } else {
                    assert_eq!(merged, BTreeMap::from([((None, 11), (19782, 4))]));
                }
            }
        }
    }
}

pub async fn cases() -> Result<Vec<Case>> {
    let batch = oracle::fixed::lines()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(oracle::fixed::REQUEST)?;
    request.metric_view.definition.push_str(
        "  - name: items\n    expr: SUM(CASE WHEN store_id = 11 THEN 9223372036854775807 ELSE 1 END)\n",
    );
    request.metric_view.definition = request
        .metric_view
        .definition
        .replace("paid = 1", "paid = 1 AND (buyer_id = 1 OR buyer_id = 3)");
    let projection = |measure: &str| {
        format!(
            "SELECT region, store_id, MEASURE(items) AS units, FIXED({measure}, region) AS total FROM line_metrics \
        WHERE region = 1 AND store_id < 90 GROUP BY region, store_id ORDER BY store_id"
        )
    };
    request.query = projection("gmv");
    let fine = check_case(
        "fine_units",
        &request,
        table.clone(),
        rows("1 11 9223372036854775807 40.00\n1 12 1 40.00"),
    )
    .await?;
    request.query = projection("items");
    let overflow = check_case(
        "fixed_overflow",
        &request,
        table,
        Outcome::Error("overflow"),
    )
    .await?;
    let batch = moves()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(oracle::closing::REQUEST)?;
    request.catalog.tables[0].name = "warehouse_moves".into();
    request.catalog.tables[0]
        .columns
        .retain(|column| !matches!(column.name.as_str(), "amount" | "approved"));
    request.metric_view.definition = "version: 0.1\nsource: warehouse_moves
dimensions:
  - {name: region, expr: region}
  - {name: warehouse, expr: warehouse}
  - name: snapshot_day
    expr: DATE_TRUNC('day', DATE_TRUNC('day', snapshot_day))
measures:
  - {name: stock, expr: SUM(quantity)}"
        .into();
    let projection = "CLOSING_SUM(stock, warehouse, snapshot_day) AS units FROM inventory_metrics";
    request.query = format!("SELECT region, {projection} GROUP BY region ORDER BY region");
    let grouped = check_case("moves_regions", &request, table.clone(), rows("1 10\n2 4")).await?;
    request.query = format!("SELECT {projection}");
    let global = check_case("moves_global", &request, table, rows("4")).await?;
    Ok(vec![fine, overflow, grouped, global])
}
