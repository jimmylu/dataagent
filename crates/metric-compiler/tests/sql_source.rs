use std::collections::BTreeMap;
use std::sync::Arc;

use datafusion::arrow::array::{BooleanArray, Int64Array, StringArray};
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::catalog::TableProvider;
use datafusion::common::{JoinType, ScalarValue};
use datafusion::datasource::{MemTable, source_as_provider};
use datafusion::logical_expr::LogicalPlan;
use datafusion::prelude::SessionContext;
use metric_compiler::contract::{Column, CompileRequest, SEMANTIC_PROFILE};
use metric_compiler::{
    CompileError, CompiledQuery, ErrorCode, SchemaOnlySource, Stage, compile, compile_with_source,
    compile_with_sources,
};
use serde_json::{Value as Json, json};

#[path = "sql_source/aggregate_scalars.rs"]
mod aggregate_scalars;
#[path = "sql_source/arithmetic_dimensions.rs"]
mod arithmetic_dimensions;
#[path = "sql_source/average_measures.rs"]
mod average_measures;
#[path = "sql_source/composite_measures.rs"]
mod composite_measures;
#[path = "sql_source/computed_dimensions.rs"]
mod computed_dimensions;
#[path = "sql_source/cte.rs"]
mod cte;
#[path = "sql_source/decimal_arithmetic.rs"]
mod decimal_arithmetic;
#[path = "sql_source/decimal_ratios.rs"]
mod decimal_ratios;
#[path = "sql_source/decimal_semantics.rs"]
mod decimal_semantics;
#[path = "sql_source/derived_measures.rs"]
mod derived_measures;
#[path = "sql_source/derived_tables.rs"]
mod derived_tables;
#[path = "sql_source/dimension_only.rs"]
mod dimension_only;
#[path = "sql_source/measure_filtering.rs"]
mod measure_filtering;
#[path = "sql_source/measure_inputs.rs"]
mod measure_inputs;
#[path = "sql_source/scalar_dimensions.rs"]
mod scalar_dimensions;
#[path = "sql_source/temporal_filter.rs"]
mod temporal_filter;
#[path = "sql_source/temporal_types.rs"]
mod temporal_types;
#[path = "sql_source/time_grain.rs"]
mod time_grain;
#[path = "sql_source/typed_aggregates.rs"]
mod typed_aggregates;
#[path = "sql_source/union.rs"]
mod union;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
type Providers = BTreeMap<usize, Arc<dyn TableProvider>>;

const SQL_SOURCE: &str = "SELECT amount AS net FROM sales WHERE posted = TRUE";
const SQL_CAPABILITY: &str = "semantic_compile_sql_source_v1";
const ASSET_CAPABILITY: &str = "semantic_compile_v1";
const JOIN_SOURCE: &str = "SELECT s.amount AS net FROM sales s JOIN customers c ON s.customer_id = c.customer_id WHERE s.posted = TRUE";
const SOURCE_PATH: &str = "/metric_view/definition/source";
const GROUPED_QUERY: &str = "SELECT region, MEASURE(revenue) AS total, MEASURE(orders) AS orders, MEASURE(priced) AS priced FROM sales_metrics GROUP BY region ORDER BY region ASC NULLS LAST";
const CUSTOMER_ROWS: &[(Option<i64>, &str)] =
    &[(Some(1), "east"), (Some(2), "west"), (None, "ghost")];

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

fn expected_schema(region_nullable: Option<bool>) -> Json {
    let mut fields = Vec::new();
    if let Some(nullable) = region_nullable {
        fields.push(json!({"name":"region","type":"utf8","nullable":nullable}));
    }
    fields.extend([
        json!({"name":"total","type":"int64","nullable":true}),
        json!({"name":"orders","type":"int64","nullable":false}),
        json!({"name":"priced","type":"int64","nullable":false}),
    ]);
    Json::Array(fields)
}

async fn global_result(request: &CompileRequest, capability: &str) -> TestResult<Vec<i64>> {
    let response = compile(request)?.response();
    assert_eq!(response.capability_set, capability);
    assert_eq!(response.semantic_profile, SEMANTIC_PROFILE);
    assert_eq!(
        serde_json::to_value(&response.output_schema)?,
        expected_schema(None)
    );
    let compiled = compile_with_source(request, sales()?)?;
    assert_eq!(compiled.output_schema(), response.output_schema);
    assert_eq!(compiled.response().capability_set, capability);
    global_row(&compiled).await
}

async fn execute(compiled: &CompiledQuery) -> TestResult<Vec<RecordBatch>> {
    Ok(SessionContext::new()
        .execute_logical_plan(compiled.logical_plan().clone())
        .await?
        .collect()
        .await?)
}

async fn global_row(compiled: &CompiledQuery) -> TestResult<Vec<i64>> {
    let batches = execute(compiled).await?;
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

fn source_error(source: &str, code: ErrorCode) -> TestResult {
    let request = global_request(&serde_json::to_string(source)?, "amount", "amount >= 0")?;
    let error = compile(&request)
        .err()
        .ok_or_else(|| format!("未拒绝来源 {source}"))?;
    assert_eq!(
        (error.code, error.stage, error.path.as_str()),
        (code, Stage::Definition, SOURCE_PATH),
        "{source}"
    );
    Ok(())
}

#[test]
fn rejects_invalid_and_unsupported_source_syntax() -> TestResult {
    source_error("   ", ErrorCode::InvalidDefinition)?;
    for source in [
        "SELECT amount FROM sales WHERE",
        "SELECT amount FROM sales JOIN customers ON",
        "SELECT amount FROM sales; SELECT (",
        "SELECT amount FROM sales END garbage",
    ] {
        source_error(source, ErrorCode::SqlParseError)?;
    }
    for source in [
        "(SELECT amount FROM sales)",
        "SELECT * FROM sales",
        "SELECT sales.* FROM sales",
        "SELECT amount + 1 AS amount FROM sales",
        "SELECT amount, SUM(amount) AS unused FROM sales",
        "SELECT MEASURE(amount) AS amount FROM sales",
        "SELECT DISTINCT amount FROM sales",
        "SELECT amount",
        "SELECT amount FROM sales, customers",
        "SELECT s.amount FROM sales s JOIN sales t ON s.amount = t.amount",
        "SELECT amount FROM sales JOIN customers USING (customer_id)",
        "SELECT amount FROM sales NATURAL JOIN customers",
        "SELECT amount FROM sales CROSS JOIN customers",
        "SELECT amount FROM sales FULL JOIN customers ON sales.customer_id = customers.customer_id",
        "SELECT amount FROM sales s JOIN customers c ON s.customer_id = c.customer_id JOIN customers d ON d.customer_id = c.customer_id",
        "SELECT amount FROM sales s JOIN customers c ON s.customer_id = c.customer_id AND s.posted = TRUE",
        "SELECT amount FROM sales s JOIN customers c ON s.customer_id = 1",
        "SELECT amount FROM sales s JOIN LATERAL (SELECT customer_id FROM customers) c ON s.customer_id = c.customer_id",
        "SELECT amount FROM sales s JOIN customers() c ON s.customer_id = c.customer_id",
        "SELECT amount FROM sales WHERE amount IN (SELECT amount FROM sales)",
        "SELECT amount, (SELECT amount FROM sales) AS unused FROM sales",
        "WITH RECURSIVE recent AS (SELECT amount FROM sales) SELECT amount FROM recent",
        "SELECT amount FROM sales INTERSECT SELECT amount FROM sales",
        "SELECT amount FROM sales INTERSECT SELECT amount FROM sales",
        "SELECT amount FROM sales EXCEPT SELECT amount FROM sales",
        "SELECT amount, ROW_NUMBER() OVER () AS unused FROM sales",
        "SELECT amount FROM sales WINDOW win AS ()",
        "SELECT amount FROM sales GROUP BY amount",
        "SELECT amount FROM sales HAVING COUNT(*) > 0",
        "SELECT amount FROM sales ORDER BY amount",
        "SELECT amount FROM sales LIMIT 1",
        "SELECT amount FROM sales OFFSET 1",
        "SELECT amount FROM sales FETCH FIRST 1 ROW ONLY",
        "SELECT amount FROM sales FOR UPDATE",
        "SELECT amount INTO archive FROM sales",
        "CREATE TABLE archive (amount BIGINT)",
        "DELETE FROM sales",
        "UPDATE sales SET amount = 0",
        "INSERT INTO sales (amount) VALUES (1)",
        "SELECT amount FROM sales; SELECT amount FROM sales",
        "SELECT amount FROM sales()",
        "SELECT amount FROM 'sales'",
        "SELECT amount FROM sales AS s(amount)",
        "SELECT amount FROM sales TABLESAMPLE SYSTEM (10)",
        "SELECT amount FROM (SELECT amount FROM sales)",
    ] {
        source_error(source, ErrorCode::UnsupportedSyntax)?;
    }
    source_error("SELECT amount, missing FROM sales", ErrorCode::UnknownField)?;
    let mut request = join_request(SQL_SOURCE)?;
    request.query = "SELECT MEASURE(revenue) AS total FROM sales_metrics END garbage".into();
    assert_failure(
        compile(&request),
        ErrorCode::SqlParseError,
        Stage::QueryParse,
        "/query",
    );
    request.query = "SELECT MEASURE(revenue) AS total FROM sales_metrics JOIN sales ON true".into();
    assert_failure(
        compile(&request),
        ErrorCode::UnsupportedSyntax,
        Stage::QueryBind,
        "/query",
    );
    Ok(())
}

#[test]
fn source_rejects_syntax_lost_during_parsing() -> TestResult {
    for source in [
        "SELECT amount FROM sales LIMIT ALL",
        "SELECT amount FROM sales LiMiT /* ignored */ aLl;",
        ";SELECT amount FROM sales",
        "SELECT amount FROM sales;;",
        "SELECT s.'amount' FROM sales s",
        "SELECT s.amount FROM sales s WHERE s.'posted' = TRUE",
        "SELECT s.amount FROM sales s JOIN customers c ON s.customer_id = c.'customer_id'",
    ] {
        source_error(source, ErrorCode::UnsupportedSyntax)?;
    }
    for source in [
        "SELECT amount FROM sales /* ; LIMIT ALL */; -- ;",
        "SELECT amount, posted AS \"limit\" FROM sales;",
        "SELECT s.amount FROM sales s JOIN customers c ON s.customer_id = c.customer_id WHERE c.region = 'LIMIT ALL;'",
    ] {
        compile(&global_request(source, "amount", "amount >= 0")?)?;
    }
    Ok(())
}

#[test]
fn validates_source_shape_before_catalog_and_field_binding() -> TestResult {
    for source in [
        "SELECT amount FROM missing WHERE amount IN (1, 2)",
        "SELECT amount FROM missing WHERE posted",
        "SELECT amount FROM missing WHERE amount = customer_id",
        "SELECT amount FROM missing WHERE amount + 1 > 0",
        "SELECT amount FROM missing WHERE sales.extra.amount IS NULL",
        "SELECT amount FROM sales WHERE missing = 1 AND EXISTS (SELECT 1)",
        "SELECT amount FROM missing s JOIN customers c ON s.customer_id = s.amount",
    ] {
        source_error(source, ErrorCode::UnsupportedSyntax)?;
    }
    source_error(
        "SELECT amount FROM missing WHERE NOT (posted = TRUE OR amount IS NULL)",
        ErrorCode::UnknownRelation,
    )?;
    Ok(())
}

fn fill_columns(request: &mut CompileRequest, table: usize, count: usize) {
    let columns = &mut request.catalog.tables[table].columns;
    columns.extend((columns.len()..count).map(|index| Column {
        name: format!("extra_{index}"),
        data_type: "int64".into(),
        nullable: true,
    }));
}

#[test]
fn enforces_source_and_projection_budgets() -> TestResult {
    let limit = |request: &CompileRequest, path: &str| {
        assert_failure(
            compile(request),
            ErrorCode::ResourceLimit,
            Stage::Request,
            path,
        );
    };
    let prefix = format!("{SQL_SOURCE} /*汉字");
    let padding = "x".repeat(16 * 1024 - prefix.len() - 2);
    let exact = format!("{prefix}{padding}*/");
    assert_eq!(exact.len(), 16 * 1024);
    compile(&join_request(&exact)?)?;
    limit(&join_request(&format!("{exact};"))?, SOURCE_PATH);

    let nested = |count| {
        format!(
            "SELECT amount AS net FROM sales WHERE {}amount >= 0{}",
            "(".repeat(count),
            ")".repeat(count)
        )
    };
    let chain = |count| format!("{SQL_SOURCE}{}", " AND amount >= 0".repeat(count));
    let negated = |count, value: &str| {
        format!(
            "SELECT amount AS net FROM sales WHERE {}amount = {value}",
            "NOT ".repeat(count)
        )
    };
    let mixed = |prefix: &str, count| {
        format!(
            "SELECT amount AS net FROM sales WHERE {}amount = 1{}",
            prefix.repeat(count),
            ")".repeat(count)
        )
    };
    for source in [
        nested(62),
        chain(62),
        negated(62, "1"),
        negated(61, "-1"),
        mixed("NOT (", 31),
        mixed("amount IS NOT NULL AND (", 31),
    ] {
        compile(&join_request(&source)?)?.response();
    }
    for source in [
        nested(63),
        chain(63),
        negated(63, "1"),
        negated(62, "-1"),
        negated(63, "-1"),
        mixed("NOT (", 32),
        mixed("NOT amount = 1 AND (", 32),
        nested(4096),
        chain(900),
        negated(4000, "1"),
    ] {
        assert!(source.len() < 16 * 1024);
        limit(&join_request(&source)?, SOURCE_PATH);
    }

    let projection = |count| {
        let extra = (1..count)
            .map(|index| format!(", amount AS value_{index}"))
            .collect::<String>();
        format!("SELECT amount AS net{extra} FROM sales")
    };
    compile(&join_request(&projection(128))?)?;
    limit(&join_request(&projection(129))?, SOURCE_PATH);
    limit(
        &join_request(&projection(129).replace("sales", "missing"))?,
        SOURCE_PATH,
    );
    let mut single = join_request(SQL_SOURCE)?;
    fill_columns(&mut single, 1, 128);
    compile(&single)?;
    fill_columns(&mut single, 1, 129);
    limit(&single, "/catalog/tables/1/columns");
    for index in [0, 1] {
        let mut request = grouped_request("LEFT JOIN")?;
        fill_columns(&mut request, 0, 128);
        fill_columns(&mut request, 1, 128);
        compile(&request)?;
        fill_columns(&mut request, index, 129);
        limit(&request, &format!("/catalog/tables/{index}/columns"));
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
    customer_table(key, CUSTOMER_ROWS)
}

fn customer_table(key: &str, rows: &[(Option<i64>, &str)]) -> TestResult<Arc<dyn TableProvider>> {
    let ids = Int64Array::from_iter(rows.iter().map(|row| row.0));
    let regions = StringArray::from_iter_values(rows.iter().map(|row| row.1));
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

fn grouped_request(join: &str) -> TestResult<CompileRequest> {
    let source = format!(
        "|
  SELECT c.region AS area, s.amount AS net
  FROM sales AS s {join} customers AS c ON s.customer_id = c.customer_id
  WHERE s.posted = TRUE"
    );
    let mut request = join_request(&source)?;
    request
        .metric_view
        .definition
        .push_str("dimensions: [{name: region, expr: area}]\n");
    request.query = GROUPED_QUERY.into();
    Ok(request)
}

fn join_inputs(rows: &[(Option<i64>, &str)]) -> TestResult<Providers> {
    Ok(BTreeMap::from([
        (0, customer_table("customer_id", rows)?),
        (1, sales()?),
    ]))
}

async fn join_rows(
    request: &CompileRequest,
    providers: &Providers,
    region_nullable: Option<bool>,
) -> TestResult<Json> {
    let response = compile(request)?.response();
    assert_eq!(response.capability_set, SQL_CAPABILITY);
    assert_eq!(
        serde_json::to_value(&response.output_schema)?,
        expected_schema(region_nullable)
    );
    let compiled = compile_with_sources(request, providers)?;
    assert_eq!(compiled.output_schema(), response.output_schema);
    result_rows(&compiled).await
}

async fn result_rows(compiled: &CompiledQuery) -> TestResult<Json> {
    let mut rows = Vec::new();
    for batch in execute(compiled).await? {
        for index in 0..batch.num_rows() {
            let mut row = Vec::new();
            for column in batch.columns() {
                row.push(match ScalarValue::try_from_array(column, index)? {
                    ScalarValue::Utf8(value) => json!(value),
                    ScalarValue::Int64(value) => json!(value),
                    ScalarValue::Boolean(value) => json!(value),
                    other => return Err(format!("非预期输出类型 {other:?}").into()),
                });
            }
            rows.push(Json::Array(row));
        }
    }
    Ok(Json::Array(rows))
}

#[tokio::test]
async fn joins_preserve_key_semantics_and_output_nullability() -> TestResult {
    let providers = join_inputs(CUSTOMER_ROWS)?;
    for (join, nullable) in [
        ("LEFT JOIN", true),
        ("LEFT OUTER JOIN", true),
        ("INNER JOIN", false),
        ("JOIN", false),
    ] {
        let mut request = grouped_request(join)?;
        let expected = if nullable {
            json!([["east", 10, 1, 1], ["west", 20, 2, 1], [null, 12, 2, 2]])
        } else {
            json!([["east", 10, 1, 1], ["west", 20, 2, 1]])
        };
        assert_eq!(
            join_rows(&request, &providers, Some(nullable)).await?,
            expected,
            "{join}"
        );
        let reversed = request.metric_view.definition.replace(
            "s.customer_id = c.customer_id",
            "c.customer_id = s.customer_id",
        );
        assert_ne!(reversed, request.metric_view.definition);
        request.metric_view.definition = reversed;
        assert_eq!(
            join_rows(&request, &providers, Some(nullable)).await?,
            expected,
            "{join} 交换连接键"
        );
    }
    Ok(())
}

#[tokio::test]
async fn joins_preserve_duplicate_matches_and_empty_input_semantics() -> TestResult {
    let left = grouped_request("LEFT JOIN")?;
    let inner = grouped_request("INNER JOIN")?;
    let mut duplicates = CUSTOMER_ROWS.to_vec();
    duplicates.push((Some(1), "east"));
    assert_eq!(
        join_rows(&left, &join_inputs(&duplicates)?, Some(true)).await?,
        json!([["east", 20, 2, 2], ["west", 20, 2, 1], [null, 12, 2, 2]])
    );
    let mut empty = join_inputs(&[])?;
    assert_eq!(
        join_rows(&left, &empty, Some(true)).await?,
        json!([[null, 42, 5, 4]])
    );
    assert_eq!(join_rows(&inner, &empty, Some(false)).await?, json!([]));
    let global = join_request(JOIN_SOURCE)?;
    assert_eq!(
        join_rows(&global, &empty, None).await?,
        json!([[null, 0, 0]])
    );
    let schema = empty[&1].schema();
    empty.insert(1, Arc::new(MemTable::try_new(schema, vec![vec![]])?));
    assert_eq!(join_rows(&left, &empty, Some(true)).await?, json!([]));
    assert_eq!(
        join_rows(&global, &empty, None).await?,
        json!([[null, 0, 0]])
    );
    Ok(())
}

#[tokio::test]
async fn source_definition_and_consumer_scopes_are_isolated() -> TestResult {
    let providers = join_inputs(CUSTOMER_ROWS)?;
    let mut consumer = grouped_request("LEFT JOIN")?;
    consumer.query = GROUPED_QUERY.replace("GROUP BY", "WHERE region IS NULL GROUP BY");
    let mut source = grouped_request("LEFT JOIN")?;
    source.metric_view.definition = source
        .metric_view
        .definition
        .replace("s.posted = TRUE", "s.posted = TRUE AND c.region IS NULL");
    for request in [&consumer, &source] {
        assert_eq!(
            join_rows(request, &providers, Some(true)).await?,
            json!([[null, 12, 2, 2]])
        );
    }
    consumer.query = GROUPED_QUERY.replace("GROUP BY", "WHERE region IS NOT NULL GROUP BY");
    assert_eq!(
        join_rows(&consumer, &providers, Some(true)).await?,
        json!([["east", 10, 1, 1], ["west", 20, 2, 1]])
    );
    let mut hidden = grouped_request("LEFT JOIN")?;
    hidden.metric_view.definition = hidden
        .metric_view
        .definition
        .replace("net IS NULL OR net >= 0", "amount >= 0");
    assert_failure(
        compile(&hidden),
        ErrorCode::UnknownField,
        Stage::Definition,
        "/metric_view/definition/filter",
    );
    for (query, code) in [
        ("SELECT net FROM sales_metrics", ErrorCode::UnknownField),
        ("SELECT region FROM sales", ErrorCode::UnknownRelation),
    ] {
        consumer.query = query.into();
        assert_failure(compile(&consumer), code, Stage::QueryBind, "/query");
    }
    Ok(())
}

async fn assert_no_join_scans(compiled: &CompiledQuery) -> TestResult {
    let mut plans = vec![compiled.logical_plan()];
    let mut scans = BTreeMap::new();
    let mut joins = Vec::new();
    while let Some(plan) = plans.pop() {
        match plan {
            LogicalPlan::TableScan(scan) => {
                let provider = source_as_provider(&scan.source)?;
                let previous = scans.insert(scan.table_name.to_string(), provider);
                assert!(previous.is_none());
            }
            LogicalPlan::Join(join) => joins.push((join.join_type, join.on.len())),
            _ => {}
        }
        plans.extend(plan.inputs());
    }
    assert_eq!(joins, [(JoinType::Left, 1)]);
    assert_eq!(scans.len(), 2);
    assert!(!Arc::ptr_eq(&scans["sales"], &scans["customers"]));
    let sales = scans["sales"]
        .downcast_ref::<SchemaOnlySource>()
        .ok_or("sales 未使用 schema-only 源表")?;
    let customers = scans["customers"]
        .downcast_ref::<SchemaOnlySource>()
        .ok_or("customers 未使用 schema-only 源表")?;
    let counts = || [sales.scan_count(), customers.scan_count()];
    assert_eq!(counts(), [0, 0]);
    let response = compiled.response();
    assert_eq!(response.output_schema, compiled.output_schema());
    assert_eq!(response.capability_set, SQL_CAPABILITY);
    assert_eq!(counts(), [0, 0]);
    let state = SessionContext::new().state();
    for (source, expected) in [(sales, [1, 0]), (customers, [1, 1])] {
        let error = source
            .scan(&state, None, &[], None)
            .await
            .err()
            .ok_or("schema-only 源表允许了扫描")?;
        assert!(
            error
                .to_string()
                .contains("schema-only source must not be scanned")
        );
        assert_eq!(counts(), expected);
    }
    Ok(())
}

#[tokio::test]
async fn production_sources_never_scan_and_asset_contract_is_preserved() -> TestResult {
    assert_no_join_scans(&compile(&grouped_request("LEFT JOIN")?)?).await?;
    let asset = global_request(
        "sales",
        "amount",
        "posted = TRUE AND (amount IS NULL OR amount >= 0)",
    )?;
    let sql = global_request(SQL_SOURCE, "net", "net IS NULL OR net >= 0")?;
    assert_eq!(
        compile(&asset)?.output_schema(),
        compile(&sql)?.output_schema()
    );
    assert_eq!(
        global_result(&asset, ASSET_CAPABILITY).await?,
        global_result(&sql, SQL_CAPABILITY).await?
    );
    Ok(())
}
