use std::collections::BTreeMap;
use std::sync::Arc;

use datafusion::arrow::array::{
    Date32Array, Decimal128Array, Int64Array, TimestampMicrosecondArray,
};
use datafusion::arrow::datatypes::{DataType, TimeUnit};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::arrow::util::display::array_value_to_string;
use datafusion::catalog::TableProvider;
use datafusion::datasource::MemTable;
use datafusion::prelude::SessionContext;
use metric_compiler::backend::{BackendTarget, DorisCandidate, Engine, Policy};
use metric_compiler::contract::{Column, CompileRequest};
use metric_compiler::{CompiledQuery, compile_with_source, compile_with_sources};

mod business;
mod calendar;
mod lab;
pub use business::business_cases;
pub use calendar::{temporal_filter, time_grain};
pub use lab::Lab;

pub type Result<Value> = std::result::Result<Value, Box<dyn std::error::Error>>;
type Rows = Vec<Vec<Option<String>>>;
const BUILD: &str = "doris-4.1.3-rc02-7126cf65d96";
const DATA: [[Option<i64>; 6]; 5] = [
    [Some(1), Some(10), Some(1), Some(4), Some(7), Some(1005)],
    [Some(1), Some(20), Some(2), Some(9), Some(7), Some(2006)],
    [Some(2), Some(5), Some(7), Some(10), Some(7), None],
    [None, Some(-5), Some(0), Some(0), Some(8), Some(-1005)],
    [
        Some(2),
        Some(100),
        Some(10),
        Some(-1),
        Some(9),
        Some(100000),
    ],
];

fn items() -> Result<RecordBatch> {
    let integers = |index: usize| Arc::new(Int64Array::from_iter(DATA.map(|row| row[index])));
    let amounts = Decimal128Array::from_iter(DATA.map(|row| row[5].map(i128::from)))
        .with_precision_and_scale(12, 3)?;
    let batch = RecordBatch::try_from_iter_with_nullable([
        ("bucket", integers(0) as _, true),
        ("price", integers(1) as _, true),
        ("quantity", integers(2) as _, true),
        ("cost", integers(3) as _, false),
        ("buyer", integers(4) as _, true),
        ("amount", Arc::new(amounts) as _, true),
    ])?;
    Ok(batch)
}

#[derive(Debug)]
pub enum Outcome {
    Rows(Rows),
    Error(&'static str),
}

pub struct Case {
    pub name: &'static str,
    pub candidate: DorisCandidate,
    pub expected: Outcome,
}

impl Case {
    pub fn compare(&self, schema: &[Column], rows: &Rows) -> Result<()> {
        let Outcome::Rows(expected) = &self.expected else {
            return Err("unexpected success".into());
        };
        if self.candidate.output_schema != schema || expected != rows {
            return Err(format!(
                "{} expected {:?} {expected:?}, got {schema:?} {rows:?}",
                self.name, self.candidate.output_schema
            )
            .into());
        }
        Ok(())
    }
}

fn rows(text: &str) -> Outcome {
    Outcome::Rows(
        text.lines()
            .map(|line| {
                line.split_whitespace()
                    .map(|value| (value != "NULL").then(|| value.to_owned()))
                    .collect()
            })
            .collect(),
    )
}

fn batch_schema(batch: &RecordBatch) -> Result<Vec<Column>> {
    batch
        .schema()
        .fields()
        .iter()
        .map(|field| {
            let data_type = match field.data_type() {
                DataType::Int64 => "int64".to_owned(),
                DataType::Date32 => "date".into(),
                DataType::Timestamp(TimeUnit::Microsecond, Some(zone))
                    if zone.as_ref() == "UTC" =>
                {
                    "timestamp".into()
                }
                DataType::Decimal128(precision, scale) => format!("decimal({precision},{scale})"),
                _ => return Err("unexpected Arrow type".into()),
            };
            Ok(Column {
                name: field.name().clone(),
                data_type,
                nullable: field.is_nullable(),
            })
        })
        .collect()
}

pub async fn cases() -> Result<Vec<Case>> {
    let batch = items()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let measures = "MEASURE(weighted_price) AS price, MEASURE(total) AS total, MEASURE(mean) AS mean_amount, MEASURE(buyers) AS buyers";
    let global = format!("SELECT {measures} FROM sales_metrics");
    let derived = "MEASURE(profit) AS profit, MEASURE(profit_pct) AS pct";
    let scalars = "MEASURE(percent_value) AS pct, MEASURE(fallback) AS rounded_total, MEASURE(conditional) AS chosen";
    let enumerate = "SELECT category FROM sales_metrics GROUP BY category ORDER BY category";
    let mut cases = Vec::new();
    for (name, dimension, query, expected) in [
        (
            "grouped",
            "bucket",
            format!(
                "SELECT category, {measures} FROM sales_metrics GROUP BY category ORDER BY category"
            ),
            rows(
                "1 16.6667 3.011 1.5055000 1\n2 5.0000 NULL NULL 1\nNULL NULL -1.005 -1.0050000 1",
            ),
        ),
        (
            "global",
            "bucket",
            global.clone(),
            rows("8.5000 2.006 0.6686667 2"),
        ),
        (
            "empty",
            "bucket",
            format!("{global} WHERE category > 100"),
            rows("NULL NULL NULL 0"),
        ),
        (
            "division",
            "price / 2",
            "SELECT category FROM sales_metrics GROUP BY category ORDER BY category".into(),
            rows("-2\n2\n5\n10"),
        ),
        (
            "zero",
            "price / quantity",
            "SELECT category FROM sales_metrics GROUP BY category".into(),
            Outcome::Error("divide by zero"),
        ),
        (
            "overflow",
            "price + 9223372036854775807",
            "SELECT category FROM sales_metrics GROUP BY category".into(),
            Outcome::Error("overflow"),
        ),
        ("null_zero", "bucket / quantity", enumerate.into(), rows("0\n1\nNULL")),
        ("mod_zero", "price % quantity", enumerate.into(), Outcome::Error("divide by zero")),
        ("intermediate", "(price + 9223372036854775807) - price", enumerate.into(), Outcome::Error("overflow")),
        ("product", "price * 9223372036854775807", enumerate.into(), Outcome::Error("overflow")),
        ("min_div", "(-9223372036854775808 + (price - price)) / -1", enumerate.into(), Outcome::Error("overflow")),
        ("min_rem", "(-9223372036854775808 + (price - price)) % -1", enumerate.into(), rows("0")),
        ("counts", "bucket", "SELECT MEASURE(orders) AS n, MEASURE(priced) AS present_amounts, MEASURE(buyers) AS people FROM sales_metrics".into(), rows("4 3 2")),
        ("decimal_totals", "bucket", "SELECT category, MEASURE(gross) AS gross, MEASURE(discounted) AS discounted FROM sales_metrics GROUP BY category ORDER BY category".into(), rows("1 5.017 4.26445\n2 NULL NULL\nNULL 0.000 0.00000")),
        ("decimal_difference", "amount + 0.01 - quantity", enumerate.into(), rows("-0.995\n0.015\n0.016\nNULL")),
        ("decimal_overflow", "amount * 9223372036854775807 * 9223372036854775807", enumerate.into(), Outcome::Error("overflow")),
        ("ratio_groups", "bucket", "SELECT category, MEASURE(margin) AS margin, MEASURE(units) AS units FROM sales_metrics GROUP BY category ORDER BY category".into(), rows("1 0.399841 0.597967\n2 NULL NULL\nNULL NULL NULL")),
        ("ratio_global", "bucket", "SELECT MEASURE(margin) AS margin, MEASURE(units) AS units, MEASURE(halfway) AS halfway, MEASURE(below_half) AS below_half FROM sales_metrics".into(), rows("0.600159 1.993223 -0.000001 0.000000")),
        ("ratio_overflow", "bucket", "SELECT MEASURE(huge) AS huge FROM sales_metrics".into(), Outcome::Error("overflow")),
        ("scalar_groups", "bucket", format!("SELECT category, {scalars} FROM sales_metrics GROUP BY category ORDER BY category"), rows("1 60.02 3.01 3.011\n2 NULL 0.00 NULL\nNULL NULL -1.01 NULL")),
        ("scalar_empty", "bucket", format!("SELECT {scalars} FROM sales_metrics WHERE category > 100"), rows("NULL 0.00 NULL")),
        ("scalar_overflow", "bucket", "SELECT MEASURE(too_many) AS too_many FROM sales_metrics".into(), Outcome::Error("overflow")),
        ("derived_groups", "bucket", format!("SELECT category, {derived} FROM sales_metrics GROUP BY category ORDER BY category"), rows("1 2.006 39.98\n2 NULL NULL\nNULL 1.005 NULL")),
        ("derived_global", "bucket", format!("SELECT {derived} FROM sales_metrics"), rows("3.011 60.02")),
        ("derived_empty", "bucket", format!("SELECT {derived} FROM sales_metrics WHERE category > 100"), rows("NULL NULL")),
        ("derived_overflow", "bucket", "SELECT MEASURE(overflow_copy) AS excess FROM sales_metrics".into(), Outcome::Error("overflow")),
        ("having_groups", "bucket", "SELECT category, MEASURE(profit) AS profit FROM sales_metrics WHERE category >= 1 GROUP BY category HAVING MEASURE(profit_pct) >= 39.98 ORDER BY category DESC LIMIT 1".into(), rows("1 2.006")),
        ("having_null", "bucket", "SELECT category FROM sales_metrics GROUP BY category HAVING MEASURE(profit_pct) IS NULL ORDER BY category".into(), rows("2\nNULL")),
        ("having_empty", "bucket", "SELECT MEASURE(total) AS total FROM sales_metrics WHERE category > 100 HAVING MEASURE(orders) = 0 AND MEASURE(total) IS NULL".into(), rows("NULL")),
        ("having_unknown", "bucket", "SELECT MEASURE(total) AS total FROM sales_metrics WHERE category > 100 HAVING MEASURE(total) > 0".into(), rows("")),
        ("having_overflow", "bucket", "SELECT MEASURE(total) AS total FROM sales_metrics HAVING MEASURE(too_many) > 0".into(), Outcome::Error("overflow")),
    ] {
        let mut request = CompileRequest::from_json(include_bytes!(
            "../../../metric-cli/tests/fixtures/composite_measures.json"
        ))?;
        request.catalog.tables[0].columns[0].nullable = true;
        for (column, data_type) in [("buyer", "int64"), ("amount", "decimal(12,3)")] {
            request.catalog.tables[0].columns.push(Column {
                name: column.into(),
                data_type: data_type.into(),
                nullable: true,
            });
        }
        request.metric_view.definition = format!(
            "version: 0.1
source: items
filter: cost >= 0
dimensions:
  - name: category
    expr: {dimension}
measures:
  - name: weighted_price
    expr: SUM(price * quantity) / SUM(quantity)
  - name: total
    expr: SUM(amount)
  - name: mean
    expr: AVG(amount)
  - name: buyers
    expr: COUNT(DISTINCT buyer)
  - name: orders
    expr: COUNT(*)
  - name: priced
    expr: COUNT(amount)
  - name: gross
    expr: SUM(amount * quantity)
  - name: discounted
    expr: SUM(quantity * amount * 0.85)
  - name: margin
    expr: (SUM(amount * quantity) - SUM(amount)) / SUM(amount * quantity)
  - name: units
    expr: SUM(quantity) / SUM(amount * quantity)
  - name: halfway
    expr: MIN(amount) / MAX(-amount * 2000000)
  - name: below_half
    expr: MAX(amount) / MAX(amount * 2000001)
  - name: huge
    expr: MAX(amount * 9223372036854775807 * 20000000000000) / MAX(amount)
  - name: percent_value
    expr: ROUND(100 * (SUM(amount) / SUM(amount * quantity)), 2)
  - name: fallback
    expr: COALESCE(ROUND(SUM(amount), 2), 0)
  - name: conditional
    expr: CASE WHEN SUM(amount) > 0 THEN SUM(amount) END
  - name: too_many
    expr: SUM(quantity) + 9223372036854775807
  - name: profit_pct
    expr: ROUND(MEASURE(profit) / MEASURE(gross) * 100, 2)
  - name: profit
    expr: MEASURE(gross) - MEASURE(total)
  - name: overflow_copy
    expr: MEASURE(too_many)
"
        );
        request.query = query;
        cases.push(check_case(name, &request, table.clone(), expected).await?);
    }
    Ok(cases)
}

pub async fn source_cte() -> Result<Vec<Case>> {
    let batch = items()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut cases = Vec::new();
    for (name, join, expected) in [
        (
            "cte_chain",
            "LEFT JOIN peers",
            "1 60 60\n2 5 NULL\nNULL -5 NULL",
        ),
        (
            "cte_repeat",
            "LEFT JOIN eligible",
            "1 60 60\n2 5 5\nNULL -5 NULL",
        ),
        ("cte_inner", "INNER JOIN peers", "1 60 60"),
    ] {
        let mut request = CompileRequest::from_json(include_bytes!(
            "../../../metric-cli/tests/fixtures/source_cte.json"
        ))?;
        request.metric_view.definition = request
            .metric_view
            .definition
            .replace("LEFT JOIN peers", join);
        cases.push(check_case(name, &request, table.clone(), rows(expected)).await?);
    }
    Ok(cases)
}

fn item_and_ad_providers() -> Result<BTreeMap<usize, Arc<dyn TableProvider>>> {
    let mut providers: BTreeMap<usize, Arc<dyn TableProvider>> = BTreeMap::new();
    for (index, batch) in [business::ad_events()?, items()?].into_iter().enumerate() {
        providers.insert(
            index,
            Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?),
        );
    }
    Ok(providers)
}

fn temporal_events() -> Result<RecordBatch> {
    let dates = Date32Array::from(vec![
        Some(19792),
        Some(19792),
        Some(19792),
        Some(19792),
        Some(19793),
        Some(20030),
        Some(20030),
        Some(20030),
        Some(20031),
        None,
    ]);
    let instants = TimestampMicrosecondArray::from(vec![
        Some(1710046799999999),
        Some(1710046800000000),
        Some(1710053999999999),
        Some(1710054000000000),
        Some(1710131400000000),
        Some(1730608200000000),
        Some(1730611800000000),
        Some(1730615400000000),
        Some(1730694600000000),
        None,
    ])
    .with_timezone("UTC");
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("recorded_on", Arc::new(dates) as _, true),
        ("occurred_at", Arc::new(instants) as _, true),
    ])?)
}

pub async fn temporal_types() -> Result<Vec<Case>> {
    let batch = temporal_events()?;
    let table = Arc::new(MemTable::try_new(batch.schema(), vec![vec![batch]])?);
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/temporal_types.json"
    ))?;
    let ny_query = request.query.clone();
    let mut cases = Vec::new();
    for (name, query, expected) in [
        (
            "temporal_ny",
            ny_query.as_str(),
            "2024-03-09 1\n2024-03-10 3\n2024-03-11 1\n2024-11-03 4\nNULL 0",
        ),
        (
            "temporal_utc",
            "SELECT utc_day, MEASURE(dates) AS dates FROM sales_metrics GROUP BY utc_day ORDER BY utc_day",
            "2024-03-10 4\n2024-03-11 1\n2024-11-03 3\n2024-11-04 1\nNULL 0",
        ),
        (
            "temporal_raw",
            "SELECT instant, recorded FROM sales_metrics GROUP BY instant, recorded ORDER BY instant",
            "2024-03-10T04:59:59.999999Z 2024-03-10
             2024-03-10T05:00:00.000000Z 2024-03-10
             2024-03-10T06:59:59.999999Z 2024-03-10
             2024-03-10T07:00:00.000000Z 2024-03-10
             2024-03-11T04:30:00.000000Z 2024-03-11
             2024-11-03T04:30:00.000000Z 2024-11-03
             2024-11-03T05:30:00.000000Z 2024-11-03
             2024-11-03T06:30:00.000000Z 2024-11-03
             2024-11-04T04:30:00.000000Z 2024-11-04
             NULL NULL",
        ),
        (
            "temporal_null",
            "SELECT instant, MEASURE(dates) AS dates FROM sales_metrics WHERE business_day IS NULL GROUP BY instant",
            "NULL 0",
        ),
        (
            "temporal_empty",
            "SELECT MEASURE(instants) AS instants FROM sales_metrics WHERE recorded IS NULL AND recorded IS NOT NULL",
            "0",
        ),
    ] {
        request.query = query.into();
        cases.push(check_case(name, &request, table.clone(), rows(expected)).await?);
    }
    request.metric_view.definition = request.metric_view.definition.replace(
        "COUNT(recorded_on)",
        "\"COUNT(DISTINCT COALESCE(CAST(occurred_at AT TIME ZONE 'America/New_York' AS DATE), recorded_on))\"",
    );
    request.query =
        "SELECT MEASURE(dates) AS dates, MEASURE(instants) AS instants FROM sales_metrics".into();
    cases.push(check_case("temporal_distinct", &request, table, rows("4 9")).await?);
    Ok(cases)
}

pub async fn source_union() -> Result<Vec<Case>> {
    let providers = item_and_ad_providers()?;
    let mut cases = Vec::new();
    let mut request = CompileRequest::from_json(include_bytes!(
        "../../../metric-cli/tests/fixtures/source_union.json"
    ))?;
    let definition = request.metric_view.definition.clone();
    for (name, source, expected) in [
        ("union_all", definition.clone(), "1 230\n2 5\nNULL -5"),
        (
            "union_distinct",
            definition.replace("UNION ALL", "UNION"),
            "1 130\n2 5\nNULL -5",
        ),
        (
            "union_full_row",
            definition
                .replace("UNION ALL", "UNION DISTINCT")
                .replace("AS net FROM", "AS net, quantity FROM")
                .replace("views FROM", "views, clicks FROM"),
            "1 230\n2 5\nNULL -5",
        ),
        (
            "union_empty",
            definition
                .replace("cost >= 0", "cost > 100")
                .replace("channel = 1", "channel = 99"),
            "",
        ),
        (
            "union_decimal",
            definition
                .replace("price AS net", "amount AS net")
                .replace("UNION ALL", "UNION")
                .replace(
                    "region, views FROM ad_events WHERE channel = 1",
                    "bucket, amount FROM items WHERE cost >= 0",
                ),
            "1 3.011\n2 NULL\nNULL -1.005",
        ),
    ] {
        request.metric_view.definition = source;
        let compiled = compile_with_sources(&request, &providers)?;
        cases.push(check_compiled(name, compiled, rows(expected)).await?);
    }
    request.metric_view.definition = definition.replace("SUM(net)", "COUNT(*)");
    request.query = "SELECT MEASURE(total) AS total FROM sales_metrics".into();
    let compiled = compile_with_sources(&request, &providers)?;
    cases.push(check_compiled("union_count", compiled, rows("7")).await?);
    Ok(cases)
}

pub async fn derived_tables() -> Result<Vec<Case>> {
    let providers = item_and_ad_providers()?;
    let mut cases = Vec::new();
    for (name, join, predicate, expected) in [
        (
            "nested_left",
            "LEFT JOIN",
            "",
            "1 30 NULL\n2 5 1000\nNULL -5 NULL",
        ),
        ("nested_inner", "INNER JOIN", "", "2 5 1000"),
        (
            "nested_unmatched",
            "LEFT JOIN",
            " WHERE matched.shown IS NULL",
            "1 30 NULL\nNULL -5 NULL",
        ),
    ] {
        let mut request = CompileRequest::from_json(include_bytes!(
            "../../../metric-cli/tests/fixtures/derived_tables.json"
        ))?;
        request.metric_view.definition = request
            .metric_view
            .definition
            .replace("LEFT JOIN", join)
            .replace(") AS matched", &format!(") AS matched{predicate}"));
        let compiled = compile_with_sources(&request, &providers)?;
        cases.push(check_compiled(name, compiled, rows(expected)).await?);
    }
    Ok(cases)
}

async fn check_case(
    name: &'static str,
    request: &CompileRequest,
    table: Arc<MemTable>,
    expected: Outcome,
) -> Result<Case> {
    check_compiled(name, compile_with_source(request, table)?, expected).await
}

async fn check_compiled(
    name: &'static str,
    compiled: CompiledQuery,
    expected: Outcome,
) -> Result<Case> {
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some(BUILD.into());
    target.time_zone = Some("+00:00".into());
    let candidate = compiled.emit_doris(&target)?;
    let execution = SessionContext::new()
        .execute_logical_plan(compiled.logical_plan().clone())
        .await?
        .collect()
        .await;
    let case = Case {
        name,
        candidate,
        expected,
    };
    match (&case.expected, execution) {
        (Outcome::Rows(_), Ok(batches)) => {
            let mut actual = Vec::new();
            for batch in batches {
                assert_eq!(batch_schema(&batch)?, compiled.output_schema());
                for index in 0..batch.num_rows() {
                    let mut values = Vec::new();
                    for column in batch.columns() {
                        values.push(if column.is_null(index) {
                            None
                        } else if let Some(times) =
                            column.as_any().downcast_ref::<TimestampMicrosecondArray>()
                        {
                            Some(
                                times
                                    .value_as_datetime(index)
                                    .ok_or("timestamp range")?
                                    .format("%Y-%m-%dT%H:%M:%S%.6fZ")
                                    .to_string(),
                            )
                        } else {
                            Some(array_value_to_string(column, index)?)
                        });
                    }
                    actual.push(values);
                }
            }
            case.compare(compiled.output_schema(), &actual)?;
        }
        (Outcome::Error(kind), Err(error)) if error.to_string().to_lowercase().contains(kind) => {
            println!("{name} DataFusion {error}");
        }
        (_, other) => {
            return Err(format!("{name}: unexpected DataFusion outcome {other:?}").into());
        }
    }
    println!(
        "{name} local={:?} sql={} params={:?}",
        case.expected, case.candidate.sql, case.candidate.params
    );
    Ok(case)
}

pub struct Budget {
    rows: usize,
    bytes: usize,
}

impl Budget {
    pub fn new(rows: usize, bytes: usize) -> Self {
        Self { rows, bytes }
    }

    pub fn charge(&mut self, bytes: usize) -> Result<()> {
        self.rows = self.rows.checked_sub(1).ok_or("row budget exceeded")?;
        self.bytes = self
            .bytes
            .checked_sub(bytes)
            .ok_or("byte budget exceeded")?;
        Ok(())
    }
}
