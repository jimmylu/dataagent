//! 手写SQL的依赖前提测试，不是H101—H110语义编译验收。
use std::sync::Arc;

use datafusion::arrow::array::{Array, Int64Array, StringArray};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::datasource::empty::EmptyTable;
use datafusion::prelude::{SessionConfig, SessionContext};
use datafusion::sql::sqlparser::{dialect::PostgreSqlDialect, parser::Parser};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn context() -> SessionContext {
    SessionContext::new_with_config(
        SessionConfig::new().set_str("datafusion.sql_parser.dialect", "PostgreSQL"),
    )
}

#[tokio::test]
async fn schema_only_planning_and_pg_identifier_rules() -> TestResult {
    let ctx = context();
    let schema = Arc::new(Schema::new(vec![Field::new(
        "amount",
        DataType::Int64,
        true,
    )]));
    ctx.register_table("sales", Arc::new(EmptyTable::new(schema)))?;
    let plan = ctx
        .state()
        .create_logical_plan("SELECT SUM(AMOUNT) AS total, COUNT(*) AS n FROM SALES")
        .await?;
    assert_eq!(plan.schema().field(0).data_type(), &DataType::Int64);
    assert!(plan.schema().field(0).is_nullable());
    assert_eq!(plan.schema().field(1).data_type(), &DataType::Int64);
    assert!(!plan.schema().field(1).is_nullable());
    assert!(
        ctx.state()
            .create_logical_plan("SELECT \"AMOUNT\" FROM sales")
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn grouped_sum_executes_the_planned_query() -> TestResult {
    let ctx = context();
    let batch = RecordBatch::try_from_iter(vec![
        (
            "region",
            Arc::new(StringArray::from(vec![
                Some("east"),
                Some("east"),
                Some("west"),
                Some("west"),
                None,
                Some("east"),
            ])) as _,
        ),
        (
            "amount",
            Arc::new(Int64Array::from(vec![
                Some(10),
                Some(20),
                Some(7),
                None,
                Some(5),
                Some(-1),
            ])) as _,
        ),
    ])?;
    ctx.register_batch("sales", batch)?;
    let plan = ctx.state().create_logical_plan("SELECT region, SUM(amount) AS revenue FROM sales WHERE amount >= 0 GROUP BY region ORDER BY region NULLS LAST").await?;
    let batches = ctx.execute_logical_plan(plan).await?.collect().await?;
    let mut rows = Vec::new();
    for batch in batches {
        let regions = batch
            .column(0)
            .as_any()
            .downcast_ref::<StringArray>()
            .ok_or("region类型错误")?;
        let values = batch
            .column(1)
            .as_any()
            .downcast_ref::<Int64Array>()
            .ok_or("revenue类型错误")?;
        for i in 0..batch.num_rows() {
            rows.push((
                if regions.is_null(i) {
                    None
                } else {
                    Some(regions.value(i).to_owned())
                },
                (!values.is_null(i)).then(|| values.value(i)),
            ));
        }
    }
    assert_eq!(
        rows,
        vec![
            (Some("east".into()), Some(30)),
            (Some("west".into()), Some(7)),
            (None, Some(5))
        ]
    );
    Ok(())
}

#[test]
fn parser_recursion_is_bounded_before_planning() {
    let sql = format!("SELECT {}1{}", "(".repeat(128), ")".repeat(128));
    let result = Parser::new(&PostgreSqlDialect {})
        .with_recursion_limit(64)
        .try_with_sql(&sql)
        .and_then(|mut parser| parser.parse_statements());
    assert!(matches!(
        result,
        Err(datafusion::sql::sqlparser::parser::ParserError::RecursionLimitExceeded)
    ));
    assert!(
        Parser::new(&PostgreSqlDialect {})
            .with_recursion_limit(2048)
            .try_with_sql(&sql)
            .and_then(|mut parser| parser.parse_statements())
            .is_ok()
    );
}

#[tokio::test]
async fn native_planner_does_not_implement_measure_or_hide_source_columns() -> TestResult {
    let ctx = context();
    let schema = Arc::new(Schema::new(vec![Field::new(
        "amount",
        DataType::Int64,
        true,
    )]));
    ctx.register_table("sales_metrics", Arc::new(EmptyTable::new(schema)))?;
    let error = ctx
        .state()
        .create_logical_plan("SELECT MEASURE(amount) AS revenue FROM sales_metrics")
        .await
        .err()
        .ok_or("原生planner意外支持MEASURE")?;
    assert!(
        error.to_string().contains("Invalid function 'measure'"),
        "错误原因不符: {error}"
    );
    // 原生表schema会直接公开amount；后续产品绑定器必须拒绝该访问。
    assert!(
        ctx.state()
            .create_logical_plan("SELECT amount FROM sales_metrics")
            .await
            .is_ok()
    );
    Ok(())
}

#[tokio::test]
async fn integer_sum_must_report_overflow() -> TestResult {
    let ctx = context();
    ctx.register_batch(
        "numbers",
        RecordBatch::try_from_iter(vec![(
            "amount",
            Arc::new(Int64Array::from(vec![i64::MAX, 1])) as _,
        )])?,
    )?;
    let result = ctx
        .table("numbers")
        .await?
        .aggregate(
            vec![],
            vec![
                metric_compiler::checked_int64_sum(datafusion::prelude::col("amount"))
                    .alias("total"),
            ],
        )?
        .collect()
        .await;
    let error = result.err().ok_or("SUM溢出必须报错")?;
    let message = error.to_string().to_lowercase();
    assert!(
        message.contains("cast")
            && (message.contains("overflow") || message.contains("out of range")),
        "错误原因不符: {error}"
    );
    Ok(())
}
