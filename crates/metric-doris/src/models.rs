use metric_compiler::contract::{CompileRequest, Table};
use metric_compiler::{CompiledQuery, compile};

use super::Error;

#[derive(Clone, Copy, Default, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    #[default]
    Items,
    OrderLines,
    AdEvents,
    CalendarEvents,
    TemporalEvents,
    PeriodSales,
    ActivityEvents,
    RollingEvents,
    StoreSales,
    StoreLines,
    InventorySnapshots,
}

fn template(bytes: &[u8]) -> Result<CompileRequest, Error> {
    CompileRequest::from_json(bytes).map_err(|_| Error::Configuration)
}

fn plan(request: &CompileRequest) -> Result<CompiledQuery, Error> {
    compile(request).map_err(|_| Error::Configuration)
}

impl Model {
    pub(super) fn approved(self) -> Result<(Table, Vec<CompiledQuery>), Error> {
        let mut request = template(match self {
            Self::Items => include_bytes!("items.json"),
            Self::OrderLines => include_bytes!("models/commerce_metrics.json"),
            Self::AdEvents => include_bytes!("models/advertising_metrics.json"),
            Self::CalendarEvents => include_bytes!("models/temporal_filter.json"),
            Self::TemporalEvents => include_bytes!("models/temporal_types.json"),
            Self::PeriodSales => include_bytes!("models/period_sales.json"),
            Self::ActivityEvents => include_bytes!("models/activity_events.json"),
            Self::RollingEvents => include_bytes!("models/rolling_events.json"),
            Self::StoreSales => include_bytes!("models/store_sales.json"),
            Self::StoreLines => include_bytes!("models/store_lines.json"),
            Self::InventorySnapshots => include_bytes!("models/inventory_snapshots.json"),
        })?;
        let plans = match self {
            Self::Items => {
                let mut plans = vec![plan(&request)?];
                request.query.push_str(" WHERE category > 100");
                plans.push(plan(&request)?);
                request.query = "SELECT category, MEASURE(weighted_price) AS price FROM sales_metrics GROUP BY category ORDER BY category".into();
                plans.push(plan(&request)?);
                plans
            }
            Self::OrderLines => metrics(&mut request, "paid_orders")?,
            Self::AdEvents => metrics(&mut request, "clicks")?,
            Self::CalendarEvents => calendar(&mut request)?,
            Self::TemporalEvents => daylight_saving(&mut request)?,
            Self::PeriodSales => comparisons(&mut request)?,
            Self::ActivityEvents => to_date(&mut request)?,
            Self::RollingEvents => rolling(&mut request)?,
            Self::StoreSales => ranking(&mut request)?,
            Self::StoreLines => fixed_grain(&mut request)?,
            Self::InventorySnapshots => closing_sum(&mut request)?,
        };
        let [table]: [Table; 1] = request
            .catalog
            .tables
            .try_into()
            .map_err(|_| Error::Configuration)?;
        Ok((table, plans))
    }
}

fn closing_sum(request: &mut CompileRequest) -> Result<Vec<CompiledQuery>, Error> {
    let original = request.query.clone();
    let global = original
        .strip_prefix("SELECT region, ")
        .and_then(|query| query.strip_suffix(" GROUP BY region ORDER BY region"))
        .ok_or(Error::Configuration)?;
    let global = format!("SELECT {global}");
    let mut plans = vec![plan(request)?];
    for query in [
        original.replace("2024-03-03", "2024-03-01"),
        original.replace("2024-02-28", "2024-03-02"),
        global.replace("2024-02-28", "2024-03-02"),
        global,
    ] {
        request.query = query;
        plans.push(plan(request)?);
    }
    Ok(plans)
}

fn fixed_grain(request: &mut CompileRequest) -> Result<Vec<CompiledQuery>, Error> {
    let projection = request
        .query
        .strip_suffix(" WHERE store_id < 90 GROUP BY region, store_id ORDER BY region, store_id")
        .ok_or(Error::Configuration)?
        .to_owned();
    let mut plans = vec![plan(request)?];
    request.query.push_str(" LIMIT 1");
    plans.push(plan(request)?);
    for predicate in ["store_id = 11", "store_id < 0"] {
        request.query = format!(
            "{projection} WHERE {predicate} GROUP BY region, store_id ORDER BY region, store_id"
        );
        plans.push(plan(request)?);
    }
    Ok(plans)
}

fn ranking(request: &mut CompileRequest) -> Result<Vec<CompiledQuery>, Error> {
    let original = request.query.clone();
    let mut plans = vec![plan(request)?];
    for query in [
        original.replace(" QUALIFY place <= 2", ""),
        original
            .replace("RANK()", "DENSE_RANK()")
            .replace("QUALIFY", "HAVING MEASURE(gmv) <= 30 QUALIFY"),
        original
            .replace("PARTITION BY region ", "")
            .replace("DESC NULLS LAST", "ASC NULLS FIRST")
            .replace("2 ORDER BY region, place", "3 ORDER BY place LIMIT 3"),
        original.replace("< 90", "< 0"),
    ] {
        request.query = query;
        plans.push(plan(request)?);
    }
    Ok(plans)
}

fn rolling(request: &mut CompileRequest) -> Result<Vec<CompiledQuery>, Error> {
    let original = request.query.clone();
    let mut plans = vec![plan(request)?];
    for day in ["2024-11-03", "2024-06-01", "2024-03-09"] {
        request.query = original.replace(
            "business_day >= DATE '2024-03-09' AND business_day < DATE '2024-03-13'",
            &format!("business_day = DATE '{day}'"),
        );
        plans.push(plan(request)?);
    }
    Ok(plans)
}

fn to_date(request: &mut CompileRequest) -> Result<Vec<CompiledQuery>, Error> {
    let original = request.query.clone();
    let mut plans = vec![plan(request)?];
    for predicate in [
        "business_day >= DATE '2023-12-31' AND business_day < DATE '2024-01-02'",
        "business_day = DATE '2024-02-29'",
        "business_day = DATE '2024-01-15'",
    ] {
        request.query = original.replace(
            "business_day >= DATE '2024-02-01' AND business_day < DATE '2024-03-04'",
            predicate,
        );
        plans.push(plan(request)?);
    }
    Ok(plans)
}

fn comparisons(request: &mut CompileRequest) -> Result<Vec<CompiledQuery>, Error> {
    let daily = request.query.clone();
    let mut plans = vec![plan(request)?];
    request.query = daily
        .replace("business_day", "business_month")
        .replace("2024-02-28", "2024-02-01")
        .replace("2024-03-05", "2024-04-01");
    plans.push(plan(request)?);
    for day in ["2024-03-01", "2024-03-02"] {
        request.query = daily.replace(
            "business_day >= DATE '2024-02-28' AND business_day < DATE '2024-03-05'",
            &format!("business_day = DATE '{day}'"),
        );
        plans.push(plan(request)?);
    }
    Ok(plans)
}

fn metrics(request: &mut CompileRequest, count: &str) -> Result<Vec<CompiledQuery>, Error> {
    let projection = request
        .query
        .strip_prefix("SELECT ")
        .ok_or(Error::Configuration)?
        .to_owned();
    let mut plans = vec![plan(request)?];
    for suffix in ["", " WHERE region > 99"] {
        request.query =
            format!("SELECT region, {projection}{suffix} GROUP BY region ORDER BY region");
        plans.push(plan(request)?);
    }
    request.query = format!(
        "SELECT region, channel, {projection} GROUP BY region, channel ORDER BY region, channel DESC"
    );
    plans.push(plan(request)?);
    request.query = format!("SELECT {projection} WHERE region > 99");
    plans.push(plan(request)?);
    request.metric_view.definition.push_str(&format!(
        "  - name: excess\n    expr: MEASURE({count}) + 9223372036854775807\n"
    ));
    request.query = "SELECT MEASURE(excess) AS excess FROM sales_metrics".into();
    plans.push(plan(request)?);
    Ok(plans)
}

fn calendar(request: &mut CompileRequest) -> Result<Vec<CompiledQuery>, Error> {
    let mut plans = vec![plan(request)?];
    request.metric_view.definition = request.metric_view.definition.replace(
        "occurred_at < TIMESTAMP '2024-04-01 04:00:00'",
        "DATE_TRUNC('quarter', CAST(occurred_at AT TIME ZONE 'America/New_York' AS DATE)) = DATE '2024-01-01'",
    );
    plans.push(plan(request)?);
    request.query = request.query.replace("2024-03-31", "2024-04-01");
    plans.push(plan(request)?);
    let mut instants = template(include_bytes!("models/temporal_types.json"))?;
    let [table] = instants.catalog.tables.as_mut_slice() else {
        return Err(Error::Configuration);
    };
    table.name = "calendar_events".into();
    instants.metric_view.definition = instants
        .metric_view
        .definition
        .replace("temporal_events", "calendar_events");
    for predicate in [
        "instant = TIMESTAMP '1969-12-31 23:59:59.999999'",
        "DATE '2024-02-29' = recorded",
        "instant >= TIMESTAMPTZ '2024-04-01T04:00:00Z' AND instant < TIMESTAMP '2024-04-01 04:00:00'",
    ] {
        instants.query =
            format!("SELECT MEASURE(instants) AS total FROM sales_metrics WHERE {predicate}");
        plans.push(plan(&instants)?);
    }
    Ok(plans)
}

fn daylight_saving(request: &mut CompileRequest) -> Result<Vec<CompiledQuery>, Error> {
    let grouped = request.query.clone();
    let mut plans = Vec::new();
    for predicate in [
        "instant >= TIMESTAMPTZ '2024-03-10 00:00:00-05:00' AND instant < TIMESTAMPTZ '2024-03-11 00:00:00-04:00'",
        "business_day = DATE '2024-03-10'",
        "TIMESTAMPTZ '2024-11-03 00:00:00-04:00' <= instant AND instant < TIMESTAMPTZ '2024-11-04 00:00:00-05:00'",
        "business_day = DATE '2024-11-03'",
        "instant = TIMESTAMPTZ '2024-11-03 01:30:00-04:00' OR instant = TIMESTAMPTZ '2024-11-03 01:30:00-05:00' OR instant IS NULL",
    ] {
        request.query = grouped.replace("GROUP BY", &format!("WHERE {predicate} GROUP BY"));
        plans.push(plan(request)?);
    }
    Ok(plans)
}
