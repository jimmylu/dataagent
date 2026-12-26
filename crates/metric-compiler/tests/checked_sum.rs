//! 聚合表达式适配回归；不代表完整语义编译验收。
use datafusion::arrow::{
    array::{Array, Int64Array},
    datatypes::DataType,
    record_batch::RecordBatch,
};
use datafusion::prelude::{SessionContext, col};
use metric_compiler::checked_int64_sum;
use std::sync::Arc;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[tokio::test]
async fn checked_sum_preserves_null_empty_boundaries_and_cancellation() -> TestResult {
    for (values, expected) in [
        (vec![], None),
        (vec![None], None),
        (vec![Some(10), None, Some(20)], Some(30)),
        (vec![Some(i64::MAX)], Some(i64::MAX)),
        (vec![Some(i64::MIN)], Some(i64::MIN)),
        (vec![Some(i64::MAX), Some(1), Some(-1)], Some(i64::MAX)),
    ] {
        let ctx = SessionContext::new();
        ctx.register_batch(
            "numbers",
            RecordBatch::try_from_iter(vec![("amount", Arc::new(Int64Array::from(values)) as _)])?,
        )?;
        let query = ctx.table("numbers").await?.aggregate(
            vec![],
            vec![checked_int64_sum(col("amount")).alias("total")],
        )?;
        assert_eq!(query.schema().field(0).data_type(), &DataType::Int64);
        assert!(query.schema().field(0).is_nullable());
        let batches = query.collect().await?;
        let mut actual = Vec::new();
        for batch in batches {
            let values = batch
                .column(0)
                .as_any()
                .downcast_ref::<Int64Array>()
                .ok_or("SUM结果类型错误")?;
            for i in 0..values.len() {
                actual.push((!values.is_null(i)).then(|| values.value(i)));
            }
        }
        assert_eq!(actual, vec![expected]);
    }
    Ok(())
}

#[tokio::test]
async fn checked_sum_rejects_negative_overflow_in_grouped_plan() -> TestResult {
    let ctx = SessionContext::new();
    ctx.register_batch(
        "numbers",
        RecordBatch::try_from_iter(vec![
            ("group_id", Arc::new(Int64Array::from(vec![1, 1])) as _),
            (
                "amount",
                Arc::new(Int64Array::from(vec![i64::MIN, -1])) as _,
            ),
        ])?,
    )?;
    let result = ctx
        .table("numbers")
        .await?
        .aggregate(
            vec![col("group_id")],
            vec![checked_int64_sum(col("amount"))],
        )?
        .collect()
        .await;
    let error = result.err().ok_or("负溢出必须报错")?;
    let message = error.to_string().to_lowercase();
    assert!(
        message.contains("cast")
            && (message.contains("overflow") || message.contains("out of range")),
        "错误原因不符: {error}"
    );
    Ok(())
}
