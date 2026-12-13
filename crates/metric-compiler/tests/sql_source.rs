use std::collections::BTreeMap;
use std::sync::Arc;

use datafusion::arrow::array::{BooleanArray, Int64Array, StringArray};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::catalog::TableProvider;
use datafusion::datasource::MemTable;
use datafusion::prelude::SessionContext;
use metric_compiler::contract::{CompileRequest, SEMANTIC_PROFILE};
use metric_compiler::{
    CompileError, CompiledQuery, ErrorCode, SchemaOnlySource, Stage, compile, compile_with_source,
    compile_with_sources,
};
use serde_json::json;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const SQL_SOURCE: &str = "SELECT amount AS net FROM sales WHERE posted = TRUE";
const SQL_CAPABILITY: &str = "semantic_compile_sql_source_v1";
const ASSET_CAPABILITY: &str = "semantic_compile_v1";
const JOIN_SOURCE: &str = "SELECT s.amount AS net FROM sales s JOIN customers c ON s.customer_id = c.customer_id WHERE s.posted = TRUE";
const SOURCE_PATH: &str = "/metric_view/definition/source";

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
    global_row(&compiled).await
}

async fn global_row(compiled: &CompiledQuery) -> TestResult<Vec<i64>> {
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

fn join_request(source: &str) -> TestResult<CompileRequest> {
    global_request(source, "net", "net IS NULL OR net >= 0")
}

fn assert_failure(
    result: Result<CompiledQuery, CompileError>,
    code: ErrorCode,
    stage: Stage,
    path: &str,
) {
    assert!(
        matches!(&result, Err(error) if (error.code, error.stage, error.path.as_str()) == (code, stage, path)),
        "预期 {code:?}/{stage:?} {path}，实际 {result:?}"
    );
}

#[test]
fn binds_source_qualifiers_and_rejects_ambiguous_columns() -> TestResult {
    use ErrorCode::{InvalidDefinition, UnknownField, UnknownRelation, UnsupportedSyntax};

    for source in [
        "SELECT S.amount Net, \"c\".region area FROM Shop.Sales s JOIN main.crm.\"customers\" C ON C.customer_id = s.customer_id WHERE region = 'east'",
        "SELECT amount net, customers.region area FROM shop.sales LEFT OUTER JOIN main.crm.customers ON sales.customer_id = customers.customer_id WHERE posted = TRUE",
    ] {
        let mut request = join_request(source)?;
        request.catalog.tables[0].name = "main.crm.customers".into();
        request.catalog.tables[1].name = "shop.sales".into();
        assert_eq!(compile(&request)?.response().capability_set, SQL_CAPABILITY);
    }
    for (original, replacement, code) in [
        ("s.amount", "customer_id", InvalidDefinition),
        ("s.posted = TRUE", "customer_id IS NULL", InvalidDefinition),
        ("customers c", "customers S", InvalidDefinition),
        ("AS net", "AS net, c.region Net", InvalidDefinition),
        ("s.amount", "sales.amount", UnknownRelation),
        ("s.amount", "\"S\".amount", UnknownRelation),
        ("s.amount", "s.\"Amount\"", UnknownField),
        ("s.posted = TRUE", "net > 0", UnknownField),
        ("AS net", "AS net, c.missing", UnknownField),
        ("c.customer_id", "customers.customer_id", UnknownRelation),
        ("c.customer_id", "c.unknown", UnknownField),
        ("c.customer_id", "s.amount", UnsupportedSyntax),
        ("c.customer_id", "customer_id", UnsupportedSyntax),
        ("= c.customer_id", "< c.customer_id", UnsupportedSyntax),
        ("customers c", "sales c", UnsupportedSyntax),
        ("JOIN", "RIGHT JOIN", UnsupportedSyntax),
        (
            "c.customer_id",
            "c.customer_id AND s.posted = TRUE",
            UnsupportedSyntax,
        ),
    ] {
        let request = join_request(&JOIN_SOURCE.replace(original, replacement))?;
        assert_failure(compile(&request), code, Stage::Definition, SOURCE_PATH);
    }
    Ok(())
}

fn customers(key: &str) -> TestResult<Arc<dyn TableProvider>> {
    let ids = Int64Array::from(vec![Some(1), Some(2), None]);
    let regions = StringArray::from(vec!["east", "west", "ghost"]);
    let batch = RecordBatch::try_from_iter_with_nullable([
        (key, Arc::new(ids) as _, true),
        ("region", Arc::new(regions) as _, false),
    ])?;
    Ok(Arc::new(MemTable::try_new(
        batch.schema(),
        vec![vec![batch]],
    )?))
}

#[tokio::test]
async fn validates_referenced_tables_providers_and_join_key_types() -> TestResult {
    let mut missing = join_request(JOIN_SOURCE)?;
    missing.catalog.tables.remove(0);
    assert_failure(
        compile(&missing),
        ErrorCode::UnknownRelation,
        Stage::Definition,
        SOURCE_PATH,
    );
    let mut duplicate = join_request(JOIN_SOURCE)?;
    let second = serde_json::to_value(&duplicate.catalog.tables[0])?;
    duplicate
        .catalog
        .tables
        .push(serde_json::from_value(second)?);
    assert_failure(
        compile(&duplicate),
        ErrorCode::InvalidCatalog,
        Stage::Catalog,
        "/catalog/tables/2/name",
    );
    let mut invalid = join_request(JOIN_SOURCE)?;
    invalid.catalog.tables.swap(0, 1);
    invalid.catalog.tables[1].columns[1].name = "customer_id".into();
    assert_failure(
        compile(&invalid),
        ErrorCode::InvalidCatalog,
        Stage::Catalog,
        "/catalog/tables/1/columns/1/name",
    );
    let mut invalid = join_request(JOIN_SOURCE)?;
    invalid.catalog.tables[0].columns[1].data_type = "decimal".into();
    assert_failure(
        compile(&invalid),
        ErrorCode::UnsupportedType,
        Stage::Catalog,
        "/catalog/tables/0/columns/1/type",
    );
    let mut mismatch = join_request(JOIN_SOURCE)?;
    mismatch.catalog.tables[0].columns[0].data_type = "utf8".into();
    assert_failure(
        compile(&mismatch),
        ErrorCode::TypeError,
        Stage::Definition,
        SOURCE_PATH,
    );
    let mut request = join_request(JOIN_SOURCE)?;
    request.catalog.tables.push(serde_json::from_value(json!({
        "name": "ignored", "columns": []
    }))?);
    for (left, right) in [(1, 0), (0, 1)] {
        let providers = BTreeMap::from([(left, sales()?), (right, customers("customer_id")?)]);
        let compiled = compile_with_sources(&request, &providers)?;
        assert_eq!(compiled.output_schema(), compile(&request)?.output_schema());
        assert_eq!(global_row(&compiled).await?, [30, 3, 2]);
        assert_failure(
            compile_with_source(&request, sales()?),
            ErrorCode::InvalidRequest,
            Stage::Request,
            &format!("/catalog/tables/{right}"),
        );
        for (index, wrong) in [(left, customers("customer_id")?), (right, sales()?)] {
            let mut partial = providers.clone();
            partial.remove(&index);
            assert_failure(
                compile_with_sources(&request, &partial),
                ErrorCode::InvalidRequest,
                Stage::Request,
                &format!("/catalog/tables/{index}"),
            );
            partial.insert(index, wrong);
            assert_failure(
                compile_with_sources(&request, &partial),
                ErrorCode::InvalidRequest,
                Stage::Request,
                &format!("/catalog/tables/{index}/columns"),
            );
        }
        request.catalog.tables.swap(0, 1);
    }
    let mut reversed = join_request(
        "SELECT s.amount net FROM sales s INNER JOIN customers c ON c.id = s.customer_id WHERE c.region = 'west'",
    )?;
    reversed.catalog.tables[0].columns[0].name = "id".into();
    let providers = BTreeMap::from([(0, customers("id")?), (1, sales()?)]);
    let compiled = compile_with_sources(&reversed, &providers)?;
    assert_eq!(global_row(&compiled).await?, [20, 2, 1]);
    Ok(())
}
