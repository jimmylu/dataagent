use std::collections::BTreeMap;
use std::sync::Arc;

use datafusion::arrow::util::display::array_value_to_string;
use datafusion::catalog::TableProvider;
use datafusion::datasource::MemTable;
use metric_compiler::compile_with_sources;
use metric_compiler::contract::{Column, CompileRequest};

#[path = "../../../test-support/doris.rs"]
mod cluster;
pub mod edges;
mod lab;
#[path = "../../../test-support/oracle.rs"]
pub(super) mod oracle;
use cluster::items;
pub use lab::Lab;
use oracle::calendar::calendar_events;
pub use oracle::period;
use oracle::{BUILD, Rows, business, check_case, check_compiled, rows, temporal_events};
pub use oracle::{Case, Outcome, Result, business::business_cases, calendar::temporal_filter};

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
        cases.push(check_compiled(name, &request, compiled, rows(expected)).await?);
    }
    request.metric_view.definition = definition.replace("SUM(net)", "COUNT(*)");
    request.query = "SELECT MEASURE(total) AS total FROM sales_metrics".into();
    let compiled = compile_with_sources(&request, &providers)?;
    cases.push(check_compiled("union_count", &request, compiled, rows("7")).await?);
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
        cases.push(check_compiled(name, &request, compiled, rows(expected)).await?);
    }
    Ok(cases)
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
