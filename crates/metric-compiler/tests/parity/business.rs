use std::sync::Arc;

use datafusion::arrow::array::{ArrayRef, Decimal128Array, Int64Array};

use super::{
    Case, Column, CompileRequest, MemTable, Outcome, RecordBatch, Result, check_case, rows,
};

fn integers(values: [i64; 5]) -> ArrayRef {
    Arc::new(Int64Array::from_iter_values(values))
}

fn money(cents: [Option<i128>; 5]) -> Result<ArrayRef> {
    Ok(Arc::new(
        Decimal128Array::from_iter(cents).with_precision_and_scale(12, 2)?,
    ))
}

pub(super) fn order_lines() -> Result<RecordBatch> {
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("region", integers([1, 1, 1, 2, 2]), true),
        ("channel", integers([1, 1, 2, 1, 2]), true),
        ("order_id", integers([101, 101, 102, 103, 104]), false),
        ("user_id", integers([7, 7, 8, 7, 9]), false),
        ("paid", integers([1, 1, 1, 1, 0]), false),
        (
            "unit_price",
            money([1025, 450, 501, 800, 9900].map(Some))?,
            false,
        ),
        ("quantity", integers([2, 1, 1, 2, 1]), false),
        ("discount", money([Some(50), None, None, None, None])?, true),
        (
            "refund",
            money([None, Some(50), None, Some(1600), None])?,
            true,
        ),
        (
            "line_cost",
            money([1200, 300, 400, 1000, 100].map(Some))?,
            false,
        ),
    ])?)
}

pub(super) fn ad_events() -> Result<RecordBatch> {
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("region", integers([1, 1, 1, 2, 2]), true),
        ("channel", integers([1, 1, 2, 1, 2]), true),
        ("views", integers([100, 100, 50, 0, 1000]), false),
        ("clicks", integers([6, 4, 1, 0, 10]), false),
        ("conversions", integers([2, 0, 0, 0, 1]), false),
        (
            "spend",
            money([Some(501), Some(504), Some(100), None, Some(0)])?,
            true,
        ),
        (
            "revenue",
            money([Some(1200), Some(810), Some(0), None, Some(300)])?,
            true,
        ),
    ])?)
}

fn table(batch: RecordBatch) -> Result<Arc<MemTable>> {
    Ok(Arc::new(MemTable::try_new(
        batch.schema(),
        vec![vec![batch]],
    )?))
}

fn commerce() -> Result<Model> {
    Ok(Model {
        request: include_bytes!("../../../metric-cli/tests/fixtures/commerce_metrics.json"),
        table: table(order_lines()?)?,
        measures: &[
            ("gmv", "decimal(38,2)", true),
            ("net_sales", "decimal(38,2)", true),
            ("paid_orders", "int64", false),
            ("paid_users", "int64", false),
            ("order_value", "decimal(38,2)", true),
            ("profit", "decimal(38,2)", true),
            ("margin", "decimal(38,6)", true),
            ("arpu", "decimal(38,2)", true),
            ("weighted_price", "decimal(38,2)", true),
        ],
        overflow: "paid_orders",
    })
}

fn advertising() -> Result<Model> {
    Ok(Model {
        request: include_bytes!("../../../metric-cli/tests/fixtures/advertising_metrics.json"),
        table: table(ad_events()?)?,
        measures: &[
            ("impressions", "int64", true),
            ("clicks", "int64", true),
            ("ctr", "decimal(23,4)", true),
            ("cpc", "decimal(26,2)", true),
            ("cpm", "decimal(38,2)", true),
            ("conversion_rate", "decimal(23,4)", true),
            ("roas", "decimal(38,6)", true),
            ("cpa", "decimal(26,2)", true),
        ],
        overflow: "clicks",
    })
}

struct Model {
    request: &'static [u8],
    table: Arc<MemTable>,
    measures: &'static [(&'static str, &'static str, bool)],
    overflow: &'static str,
}

impl Model {
    async fn check(
        &self,
        name: &'static str,
        dimensions: &[&str],
        empty: bool,
        expected: &str,
    ) -> Result<Case> {
        let mut request = CompileRequest::from_json(self.request)?;
        let mut schema = Vec::new();
        for dimension in dimensions {
            schema.push(Column {
                name: (*dimension).into(),
                data_type: "int64".into(),
                nullable: true,
            });
        }
        for &(measure, data_type, nullable) in self.measures {
            schema.push(Column {
                name: measure.into(),
                data_type: data_type.into(),
                nullable,
            });
        }
        if empty {
            request.query.push_str(" WHERE region > 99");
        }
        if !dimensions.is_empty() {
            let keys = dimensions.join(", ");
            let projection = request.query.strip_prefix("SELECT ").ok_or("projection")?;
            request.query = format!("SELECT {keys}, {projection} GROUP BY {keys} ORDER BY {keys}");
            if dimensions.len() == 2 {
                request.query.push_str(" DESC");
            }
        }
        let case = check_case(name, &request, self.table.clone(), rows(expected)).await?;
        assert_eq!(case.candidate.output_schema, schema, "{name}");
        Ok(case)
    }

    async fn check_overflow(&self, name: &'static str) -> Result<Case> {
        let mut request = CompileRequest::from_json(self.request)?;
        request.metric_view.definition.push_str(&format!(
            "  - name: excess\n    expr: MEASURE({}) + 9223372036854775807\n",
            self.overflow
        ));
        request.query = "SELECT MEASURE(excess) AS excess FROM sales_metrics".into();
        check_case(
            name,
            &request,
            self.table.clone(),
            Outcome::Error("overflow"),
        )
        .await
    }
}

pub async fn business_cases() -> Result<Vec<Case>> {
    let orders = commerce()?;
    let ads = advertising()?;
    let region = &["region"];
    let channels = &["region", "channel"];
    Ok(vec![
        orders
            .check(
                "orders_global",
                &[],
                false,
                "46.01 29.01 3 2 9.67 0.01 0.000345 14.51 7.67",
            )
            .await?,
        orders
            .check(
                "orders_region",
                region,
                false,
                "1 30.01 29.01 2 2 14.51 10.01 0.345053 14.51 7.50\n\
             2 16.00 0.00 1 1 0.00 -10.00 NULL 0.00 8.00",
            )
            .await?,
        orders
            .check(
                "orders_channels",
                channels,
                false,
                "1 2 5.01 5.01 1 1 5.01 1.01 0.201597 5.01 5.01\n\
             1 1 25.00 24.00 1 1 24.00 9.00 0.375000 24.00 8.33\n\
             2 1 16.00 0.00 1 1 0.00 -10.00 NULL 0.00 8.00",
            )
            .await?,
        orders
            .check(
                "orders_empty",
                &[],
                true,
                "NULL NULL 0 0 NULL NULL NULL NULL NULL",
            )
            .await?,
        orders.check("orders_no_groups", region, true, "").await?,
        orders.check_overflow("orders_overflow").await?,
        ads.check(
            "ads_global",
            &[],
            false,
            "1250 21 0.0168 0.53 8.84 0.1429 2.090498 3.68",
        )
        .await?,
        ads.check(
            "ads_region",
            region,
            false,
            "1 250 11 0.0440 1.00 44.20 0.1818 1.819005 5.53\n\
             2 1000 10 0.0100 0.00 0.00 0.1000 NULL 0.00",
        )
        .await?,
        ads.check(
            "ads_channels",
            channels,
            false,
            "1 2 50 1 0.0200 1.00 20.00 0.0000 0.000000 NULL\n\
             1 1 200 10 0.0500 1.01 50.25 0.2000 2.000000 5.03\n\
             2 2 1000 10 0.0100 0.00 0.00 0.1000 NULL 0.00\n\
             2 1 0 0 NULL NULL NULL NULL NULL NULL",
        )
        .await?,
        ads.check(
            "ads_empty",
            &[],
            true,
            "NULL NULL NULL NULL NULL NULL NULL NULL",
        )
        .await?,
        ads.check("ads_no_groups", region, true, "").await?,
        ads.check_overflow("ads_overflow").await?,
    ])
}
