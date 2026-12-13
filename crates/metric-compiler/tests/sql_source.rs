use std::sync::Arc;

use datafusion::arrow::array::{BooleanArray, Int64Array};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::catalog::TableProvider;
use datafusion::datasource::MemTable;
use datafusion::prelude::SessionContext;
use metric_compiler::contract::{CompileRequest, SEMANTIC_PROFILE};
use metric_compiler::{ErrorCode, SchemaOnlySource, Stage, compile, compile_with_source};
use serde_json::json;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const SQL_SOURCE: &str = "SELECT amount AS net FROM sales WHERE posted = TRUE";
const SQL_CAPABILITY: &str = "semantic_compile_sql_source_v1";
const ASSET_CAPABILITY: &str = "semantic_compile_v1";

fn global_request(source: &str, value: &str, filter: &str) -> TestResult<CompileRequest> {
    let definition = format!(
        "version: 0.1
source: {source}
filter: {filter}
measures:
  - name: revenue
    expr: SUM({value})
  - name: orders
    expr: COUNT(*)
  - name: priced
    expr: COUNT({value})
"
    );
    Ok(serde_json::from_value(json!({
        "input_dialect": "postgresql",
        "semantic_profile": SEMANTIC_PROFILE,
        "metric_view": {"name": "sales_metrics", "definition": definition},
        "catalog": {"tables": [
            {"name": "customers", "columns": [
                {"name": "customer_id", "type": "int64", "nullable": true},
                {"name": "region", "type": "utf8", "nullable": false}
            ]},
            {"name": "sales", "columns": [
                {"name": "customer_id", "type": "int64", "nullable": true},
                {"name": "amount", "type": "int64", "nullable": true},
                {"name": "posted", "type": "boolean", "nullable": false}
            ]}
        ]},
        "query": "SELECT MEASURE(revenue) AS total, MEASURE(orders) AS orders, MEASURE(priced) AS priced FROM sales_metrics"
    }))?)
}

fn sales() -> TestResult<Arc<dyn TableProvider>> {
    let ids = vec![Some(1), Some(1), Some(2), Some(3), None, Some(1), Some(2)];
    let amounts = vec![
        Some(10),
        Some(-2),
        Some(20),
        Some(7),
        Some(5),
        Some(100),
        None,
    ];
    let posted = BooleanArray::from(vec![true, true, true, true, true, false, true]);
    let batch = RecordBatch::try_from_iter_with_nullable([
        ("customer_id", Arc::new(Int64Array::from(ids)) as _, true),
        ("amount", Arc::new(Int64Array::from(amounts)) as _, true),
        ("posted", Arc::new(posted) as _, false),
    ])?;
    Ok(Arc::new(MemTable::try_new(
        batch.schema(),
        vec![vec![batch]],
    )?))
}

async fn global_result(request: &CompileRequest, capability: &str) -> TestResult<Vec<i64>> {
    let response = compile(request)?.response();
    assert_eq!(response.capability_set, capability);
    assert_eq!(response.semantic_profile, SEMANTIC_PROFILE);
    assert_eq!(
        serde_json::to_value(&response.output_schema)?,
        json!([
            {"name":"total","type":"int64","nullable":true},
            {"name":"orders","type":"int64","nullable":false},
            {"name":"priced","type":"int64","nullable":false}
        ])
    );
    let compiled = compile_with_source(request, sales()?)?;
    assert_eq!(compiled.output_schema(), response.output_schema);
    assert_eq!(compiled.response().capability_set, capability);
    let batches = SessionContext::new()
        .execute_logical_plan(compiled.logical_plan().clone())
        .await?
        .collect()
        .await?;
    let mut nonempty = batches.iter().filter(|batch| batch.num_rows() > 0);
    let batch = nonempty.next().ok_or("全局聚合缺少输出")?;
    assert_eq!(batch.num_rows(), 1);
    assert!(nonempty.next().is_none());
    let mut row = Vec::new();
    for column in batch.columns() {
        assert_eq!(column.null_count(), 0);
        let values = column
            .as_any()
            .downcast_ref::<Int64Array>()
            .ok_or("度量结果应为 int64")?;
        row.push(values.value(0));
    }
    Ok(row)
}

#[tokio::test]
async fn asset_source_filters_the_same_sales_rows() -> TestResult {
    let request = global_request(
        "sales",
        "amount",
        "posted = TRUE AND (amount IS NULL OR amount >= 0)",
    )?;
    assert_eq!(global_result(&request, ASSET_CAPABILITY).await?, [42, 5, 4]);
    Ok(())
}

#[tokio::test]
async fn single_table_source_projects_and_filters_before_aggregation() -> TestResult {
    for source in [
        SQL_SOURCE,
        "|\n  SELECT amount AS net\n  FROM sales\n  WHERE posted = TRUE",
        "SELECT amount AS net FROM sales WHERE posted = TRUE;",
        "SELECT S.amount Net FROM sales s WHERE \"s\".posted = TRUE",
    ] {
        let request = global_request(source, "net", "net IS NULL OR net >= 0")?;
        assert_eq!(
            global_result(&request, SQL_CAPABILITY).await?,
            [42, 5, 4],
            "{source}"
        );
    }
    Ok(())
}

#[test]
fn source_names_are_bound_before_definition_fields() -> TestResult {
    for (source, code) in [
        (
            "SELECT sales.amount FROM sales s",
            ErrorCode::UnknownRelation,
        ),
        ("SELECT amount, missing FROM sales", ErrorCode::UnknownField),
        (
            "SELECT amount AS net FROM sales WHERE net > 0",
            ErrorCode::UnknownField,
        ),
        (
            "SELECT amount, amount AS Amount FROM sales",
            ErrorCode::InvalidDefinition,
        ),
        (
            "SELECT amount FROM sales AS \"Bad\"",
            ErrorCode::InvalidDefinition,
        ),
        (
            "SELECT amount FROM sales WHERE posted = 1",
            ErrorCode::TypeError,
        ),
        ("SELECT amount FROM missing", ErrorCode::UnknownRelation),
    ] {
        let request = global_request(source, "amount", "amount >= 0")?;
        let error = compile(&request).err().ok_or("错误来源未被拒绝")?;
        assert_eq!(
            (error.code, error.stage, error.path.as_str()),
            (code, Stage::Definition, "/metric_view/definition/source"),
            "{source}"
        );
    }
    let request = global_request(SQL_SOURCE, "net", "amount >= 0")?;
    let error = compile(&request).err().ok_or("定义访问了未投影的列")?;
    assert_eq!(
        (error.code, error.stage, error.path.as_str()),
        (
            ErrorCode::UnknownField,
            Stage::Definition,
            "/metric_view/definition/filter"
        )
    );
    Ok(())
}

#[test]
fn single_table_source_rejects_unsupported_clauses() -> TestResult {
    for source in [
        "SELECT * FROM sales",
        "SELECT amount + 1 AS amount FROM sales",
        "SELECT DISTINCT amount FROM sales",
        "SELECT amount FROM sales GROUP BY amount",
        "SELECT amount FROM sales ORDER BY amount",
        "SELECT amount FROM sales LIMIT 1",
        "SELECT amount FROM sales; SELECT amount FROM sales",
        "SELECT amount FROM sales()",
        "SELECT amount FROM 'sales'",
        "SELECT amount FROM sales AS s(amount)",
        "SELECT amount FROM (SELECT amount FROM sales) s",
    ] {
        let request = global_request(source, "amount", "amount >= 0")?;
        let error = compile(&request).err().ok_or("超出范围的来源未被拒绝")?;
        assert_eq!(
            (error.code, error.stage, error.path.as_str()),
            (
                ErrorCode::UnsupportedSyntax,
                Stage::Definition,
                "/metric_view/definition/source"
            ),
            "{source}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn asset_and_sql_sources_have_equivalent_global_results() -> TestResult {
    let asset = global_request("sales", "amount", "amount IS NULL OR amount >= 0")?;
    let expected = global_result(&asset, ASSET_CAPABILITY).await?;
    assert_eq!(expected, [142, 6, 5]);
    let sql = global_request(
        "SELECT amount AS net FROM sales",
        "net",
        "net IS NULL OR net >= 0",
    )?;
    assert_eq!(global_result(&sql, SQL_CAPABILITY).await?, expected);
    Ok(())
}

#[test]
fn single_table_provider_requires_the_physical_schema() -> TestResult {
    let request = global_request(SQL_SOURCE, "net", "net IS NULL OR net >= 0")?;
    let projection = Schema::new(vec![Field::new("net", DataType::Int64, true)]);
    let provider = Arc::new(SchemaOnlySource::new(Arc::new(projection)));
    let error = compile_with_source(&request, provider)
        .err()
        .ok_or("不能用投影后的列替代 sales 的物理输入")?;
    assert_eq!(
        (error.code, error.stage, error.path.as_str()),
        (
            ErrorCode::InvalidRequest,
            Stage::Request,
            "/catalog/tables/1/columns"
        )
    );
    Ok(())
}
