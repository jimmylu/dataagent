//! 语义编译核心矩阵（H101—H107、H109—H111）：验证被测编译器生成的实际计划。
use std::sync::Arc;

use datafusion::arrow::array::{Array, ArrayRef, Int64Array, StringArray};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::catalog::TableProvider;
use datafusion::datasource::{MemTable, source_as_provider};
use datafusion::logical_expr::LogicalPlan;
use datafusion::prelude::SessionContext;
use metric_compiler::contract::{Column, CompileRequest};
use metric_compiler::{
    CompiledQuery, ErrorCode, SchemaOnlySource, Stage, compile, compile_with_source,
};
use serde_json::{Value as Json, json};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn request(query: &str) -> TestResult<CompileRequest> {
    request_with(query, None, false)
}

/// filter为None时使用默认的`amount >= 0`；with_flag追加boolean源列flag。
fn request_with(query: &str, filter: Option<&str>, with_flag: bool) -> TestResult<CompileRequest> {
    let mut model = base_definition();
    if let Some(filter) = filter {
        model["filter"] = json!(filter);
    }
    if with_flag && let Some(columns) = model["source"]["columns"].as_array_mut() {
        columns.push(json!({"name": "flag", "type": "boolean", "nullable": true}));
    }
    request_of(&model, query)
}

/// 编译被拒绝时返回稳定的code/stage/path。
fn rejection(request: &CompileRequest) -> TestResult<(ErrorCode, Stage, String)> {
    let error = compile(request).err().ok_or("请求未被拒绝")?;
    Ok((error.code, error.stage, error.path))
}

/// 规格中的统一oracle数据；schema与请求一致。
fn oracle_source() -> TestResult<Arc<dyn TableProvider>> {
    let schema = Arc::new(Schema::new(vec![
        Field::new("region", DataType::Utf8, true),
        Field::new("amount", DataType::Int64, true),
    ]));
    let batch = RecordBatch::try_new(
        Arc::clone(&schema),
        vec![
            Arc::new(StringArray::from(vec![
                Some("east"),
                Some("east"),
                Some("west"),
                Some("west"),
                None,
                Some("east"),
            ])),
            Arc::new(Int64Array::from(vec![
                Some(10),
                Some(20),
                Some(7),
                None,
                Some(5),
                Some(-1),
            ])),
        ],
    )?;
    Ok(Arc::new(MemTable::try_new(schema, vec![vec![batch]])?))
}

async fn execute(plan: LogicalPlan) -> TestResult<Vec<(Option<String>, Option<i64>)>> {
    let batches = SessionContext::new()
        .execute_logical_plan(plan)
        .await?
        .collect()
        .await?;
    let mut rows = Vec::new();
    for batch in batches {
        let regions = cast(batch.column(0), &DataType::Utf8)?;
        let values = cast(batch.column(1), &DataType::Int64)?;
        let regions = regions
            .as_any()
            .downcast_ref::<StringArray>()
            .ok_or("region输出不是utf8")?;
        let values = values
            .as_any()
            .downcast_ref::<Int64Array>()
            .ok_or("revenue输出不是int64")?;
        for i in 0..batch.num_rows() {
            rows.push((
                (!regions.is_null(i)).then(|| regions.value(i).to_owned()),
                (!values.is_null(i)).then(|| values.value(i)),
            ));
        }
    }
    Ok(rows)
}

fn grouped_rows(
    mut rows: Vec<(Option<String>, Option<i64>)>,
) -> Vec<(Option<String>, Option<i64>)> {
    rows.sort();
    rows
}

#[tokio::test]
async fn compiles_grouped_measure_and_executes_same_plan() -> TestResult {
    let query = "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region";
    let compiled = compile_with_source(&request(query)?, oracle_source()?)?;

    assert_eq!(
        compiled.output_schema().to_vec(),
        vec![
            Column {
                name: "region".to_owned(),
                data_type: "utf8".to_owned(),
                nullable: true
            },
            Column {
                name: "revenue".to_owned(),
                data_type: "int64".to_owned(),
                nullable: true
            }
        ]
    );
    let plan_text = compiled.logical_plan().display_indent().to_string();
    assert!(
        !plan_text.to_lowercase().contains("measure"),
        "计划残留MEASURE节点: {plan_text}"
    );
    let response = compiled.response();
    assert_eq!(
        response.semantic_profile,
        metric_compiler::contract::SEMANTIC_PROFILE
    );
    assert_eq!(response.capability_set, "semantic_compile_v1");
    assert_eq!(response.output_schema, compiled.output_schema());
    assert!(response.diagnostics.is_empty());

    let rows = grouped_rows(execute(compiled.logical_plan().clone()).await?);
    assert_eq!(
        rows,
        vec![
            (None, Some(5)),
            (Some("east".to_owned()), Some(30)),
            (Some("west".to_owned()), Some(7))
        ]
    );
    Ok(())
}

#[tokio::test]
async fn rejects_hidden_fields_and_invalid_measure_shapes() -> TestResult {
    let cases = [
        (
            "SELECT amount, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY amount",
            ErrorCode::UnknownField,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales GROUP BY region",
            ErrorCode::UnknownRelation,
        ),
        (
            "SELECT revenue FROM sales_metrics",
            ErrorCode::InvalidMeasure,
        ),
        (
            "SELECT region, MEASURE(region) AS revenue FROM sales_metrics GROUP BY region",
            ErrorCode::InvalidMeasure,
        ),
        (
            "SELECT region, MEASURE(revenue + 1) AS revenue FROM sales_metrics GROUP BY region",
            ErrorCode::InvalidMeasure,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics WHERE MEASURE(revenue) > 1 GROUP BY region",
            ErrorCode::InvalidMeasure,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY MEASURE(revenue)",
            ErrorCode::InvalidMeasure,
        ),
        (
            "SELECT DISTINCT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region",
            ErrorCode::InvalidMeasure,
        ),
        (
            "SELECT region, MEASURE(revenue) FILTER (WHERE amount > 0) AS revenue FROM sales_metrics GROUP BY region",
            ErrorCode::InvalidMeasure,
        ),
        (
            "SELECT region, MEASURE(revenue) OVER () AS revenue FROM sales_metrics GROUP BY region",
            ErrorCode::InvalidMeasure,
        ),
    ];
    for (query, code) in cases {
        let error = compile(&request(query)?)
            .err()
            .ok_or_else(|| format!("查询未被拒绝: {query}"))?;
        assert_eq!(
            (error.code, error.stage, error.path.as_str()),
            (code, Stage::QueryBind, "/query"),
            "查询: {query}"
        );
    }
    Ok(())
}

fn expected(code: ErrorCode, stage: Stage, path: &str) -> (ErrorCode, Stage, String) {
    (code, stage, path.to_owned())
}

/// 独立审查发现的合同偏差：用户可控输入不得落入内部错误或未列出的语法。
#[tokio::test]
async fn review_regressions_keep_contract_codes() -> TestResult {
    let global = "SELECT MEASURE(revenue) AS revenue FROM sales_metrics";

    assert_eq!(
        rejection(&request(
            "SELECT region, MEASURE(sales_metrics.t.revenue) AS revenue FROM sales_metrics GROUP BY region"
        )?)?,
        expected(ErrorCode::InvalidMeasure, Stage::QueryBind, "/query")
    );

    let chain = |terms: usize| format!("amount >= 0{}", " AND amount >= 0".repeat(terms - 1));
    assert!(compile(&request_with(global, Some(&chain(50)), false)?).is_ok());
    assert_eq!(
        rejection(&request_with(global, Some(&chain(100)), false)?)?,
        expected(
            ErrorCode::ResourceLimit,
            Stage::Request,
            "/metric_view/definition/filter"
        )
    );
    let parens = format!("{}amount >= 0{}", "(".repeat(65), ")".repeat(65));
    assert_eq!(
        rejection(&request_with(global, Some(&parens), false)?)?,
        expected(
            ErrorCode::ResourceLimit,
            Stage::Request,
            "/metric_view/definition/filter"
        )
    );
    let where_chain = format!("{global} WHERE {}", chain(100));
    assert_eq!(
        rejection(&request(&where_chain)?)?,
        expected(ErrorCode::ResourceLimit, Stage::Request, "/query")
    );

    for filter in ["flag", "true", "NOT flag"] {
        assert_eq!(
            rejection(&request_with(global, Some(filter), true)?)?,
            expected(
                ErrorCode::UnsupportedSyntax,
                Stage::Definition,
                "/metric_view/definition/filter"
            ),
            "filter: {filter}"
        );
    }

    assert!(
        compile(&request_with(
            global,
            Some("amount >= -9223372036854775808"),
            false
        )?)
        .is_ok()
    );
    assert_eq!(
        rejection(&request_with(
            global,
            Some("amount >= -9223372036854775809"),
            false
        )?)?,
        expected(
            ErrorCode::TypeError,
            Stage::Definition,
            "/metric_view/definition/filter"
        )
    );

    assert_eq!(
        rejection(&request(
            "SELECT region, (MEASURE(revenue)) AS revenue FROM sales_metrics GROUP BY region"
        )?)?,
        expected(ErrorCode::UnsupportedSyntax, Stage::QueryBind, "/query")
    );

    assert_eq!(
        rejection(&request_with(global, Some("sales.amount >= 0"), false)?)?,
        expected(
            ErrorCode::UnsupportedSyntax,
            Stage::Definition,
            "/metric_view/definition/filter"
        )
    );
    Ok(())
}

// ---- T4核心矩阵：H102—H104、H106、H107及H110的编译器核心部分 ----

const GROUPED: &str =
    "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region";
const GLOBAL: &str =
    "SELECT MEASURE(revenue) AS revenue, MEASURE(orders) AS orders FROM sales_metrics";

#[tokio::test]
async fn production_compile_describes_plan_without_scanning() -> TestResult {
    let compiled = compile(&request(GROUPED)?)?;
    let mut plan = compiled.logical_plan();
    let scan = loop {
        if let LogicalPlan::TableScan(scan) = plan {
            break scan;
        }
        let inputs = plan.inputs();
        assert_eq!(inputs.len(), 1, "预期计划仅有一个源表");
        plan = inputs[0];
    };
    let provider = source_as_provider(&scan.source)?;
    let source = provider
        .downcast_ref::<SchemaOnlySource>()
        .ok_or("生产计划未使用schema-only源表")?;
    assert_eq!(source.scan_count(), 0);
    let response = compiled.response();
    assert_eq!(response.output_schema, compiled.output_schema());
    assert_eq!(source.scan_count(), 0);

    let state = SessionContext::new().state();
    let error = source
        .scan(&state, None, &[], None)
        .await
        .err()
        .ok_or("schema-only源表允许了扫描")?;
    assert!(
        error
            .to_string()
            .contains("schema-only source must not be scanned")
    );
    assert_eq!(source.scan_count(), 1);
    Ok(())
}

/// 测试模型：规格示例的视图名、源表、filter、维度和度量；测试按需修改其中字段。
/// request_of把它渲染成YAML定义体和只含该源表的catalog。
fn base_definition() -> Json {
    json!({
        "name": "sales_metrics",
        "source": {"name": "sales", "columns": [
            {"name": "region", "type": "utf8", "nullable": true},
            {"name": "amount", "type": "int64", "nullable": true}
        ]},
        "filter": "amount >= 0",
        "dimensions": [{"name": "region", "expr": "region"}],
        "measures": [
            {"name": "revenue", "expr": "SUM(amount)"},
            {"name": "orders", "expr": "COUNT(*)"}
        ]
    })
}

/// 把测试模型渲染为块风格的YAML 0.1定义体。
/// 标量统一写成双引号形式：JSON字符串转义是YAML双引号转义的子集。
fn definition_yaml(model: &Json) -> TestResult<String> {
    let quoted = |value: &Json| -> TestResult<String> {
        Ok(serde_json::to_string(
            value.as_str().ok_or("测试模型字段不是字符串")?,
        )?)
    };
    let mut yaml = format!(
        "version: \"0.1\"\nsource: {}\n",
        quoted(&model["source"]["name"])?
    );
    if let Some(filter) = model.get("filter").filter(|value| !value.is_null()) {
        yaml.push_str(&format!("filter: {}\n", quoted(filter)?));
    }
    for key in ["dimensions", "measures"] {
        let items = model[key].as_array().ok_or("测试模型缺少列表字段")?;
        if items.is_empty() {
            yaml.push_str(&format!("{key}: []\n"));
            continue;
        }
        yaml.push_str(&format!("{key}:\n"));
        for item in items {
            yaml.push_str(&format!(
                "  - name: {}\n    expr: {}\n",
                quoted(&item["name"])?,
                quoted(&item["expr"])?
            ));
        }
    }
    Ok(yaml)
}

fn request_of(model: &Json, query: &str) -> TestResult<CompileRequest> {
    Ok(serde_json::from_value(json!({
        "input_dialect": "postgresql",
        "semantic_profile": metric_compiler::contract::SEMANTIC_PROFILE,
        "metric_view": {"name": model["name"], "definition": definition_yaml(model)?},
        "catalog": {"tables": [model["source"]]},
        "query": query
    }))?)
}

fn rejected(definition: &Json, query: &str) -> TestResult<(ErrorCode, Stage, String)> {
    rejection(&request_of(definition, query)?)
}

fn texts(values: &[Option<&str>]) -> ArrayRef {
    Arc::new(StringArray::from(values.to_vec()))
}

fn ints(values: &[Option<i64>]) -> ArrayRef {
    Arc::new(Int64Array::from(values.to_vec()))
}

/// 全部列nullable的内存源，与请求声明的schema一致。
fn memory(columns: Vec<(&str, ArrayRef)>) -> TestResult<Arc<dyn TableProvider>> {
    let fields: Vec<Field> = columns
        .iter()
        .map(|(name, values)| Field::new(*name, values.data_type().clone(), true))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let arrays = columns.into_iter().map(|(_, values)| values).collect();
    let batch = RecordBatch::try_new(Arc::clone(&schema), arrays)?;
    Ok(Arc::new(MemTable::try_new(schema, vec![vec![batch]])?))
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Cell {
    Text(Option<String>),
    Int(Option<i64>),
}

fn text(value: &str) -> Cell {
    Cell::Text(Some(value.to_owned()))
}

fn int(value: i64) -> Cell {
    Cell::Int(Some(value))
}

/// 不做类型转换：执行结果的物理类型必须就是合同类型。
fn cell(column: &ArrayRef, row: usize) -> TestResult<Cell> {
    if let Some(values) = column.as_any().downcast_ref::<StringArray>() {
        return Ok(Cell::Text(
            (!values.is_null(row)).then(|| values.value(row).to_owned()),
        ));
    }
    if let Some(values) = column.as_any().downcast_ref::<Int64Array>() {
        return Ok(Cell::Int((!values.is_null(row)).then(|| values.value(row))));
    }
    Err(format!("输出列类型不在合同内: {:?}", column.data_type()).into())
}

/// 执行编译器生成的实际计划，按输出顺序返回各行。
async fn rows(compiled: &CompiledQuery) -> TestResult<Vec<Vec<Cell>>> {
    let batches = SessionContext::new()
        .execute_logical_plan(compiled.logical_plan().clone())
        .await?
        .collect()
        .await?;
    let mut rows = Vec::new();
    for batch in batches {
        for row in 0..batch.num_rows() {
            let mut cells = Vec::new();
            for column in batch.columns() {
                cells.push(cell(column, row)?);
            }
            rows.push(cells);
        }
    }
    Ok(rows)
}

/// 无ORDER BY时按多重集合比较。
fn multiset(mut rows: Vec<Vec<Cell>>) -> Vec<Vec<Cell>> {
    rows.sort();
    rows
}

fn schema(compiled: &CompiledQuery) -> Vec<(&str, &str, bool)> {
    compiled
        .output_schema()
        .iter()
        .map(|column| {
            (
                column.name.as_str(),
                column.data_type.as_str(),
                column.nullable,
            )
        })
        .collect()
}

/// 基础定义在统一oracle数据上的执行结果。
async fn oracle(query: &str) -> TestResult<Vec<Vec<Cell>>> {
    rows(&compile_with_source(&request(query)?, oracle_source()?)?).await
}

#[tokio::test]
async fn global_grain_and_filters_preserve_semantics() -> TestResult {
    let compiled = compile_with_source(&request(GLOBAL)?, oracle_source()?)?;
    assert_eq!(
        schema(&compiled),
        [("revenue", "int64", true), ("orders", "int64", false)]
    );
    assert_eq!(rows(&compiled).await?, [[int(42), int(4)]]);

    // 两层filter都在聚合之前：缺定义filter时east为29/3，缺WHERE时为42/4。
    let cases = [
        ("region = 'east'", [int(30), int(2)]),
        ("'east' = region", [int(30), int(2)]),
        ("region <> 'east'", [int(7), int(1)]),
        ("region IS NULL", [int(5), int(1)]),
        ("region IS NOT NULL", [int(37), int(3)]),
        ("NOT (region = 'east') OR region IS NULL", [int(12), int(2)]),
        ("region >= 'east' AND region < 'west'", [int(30), int(2)]),
        ("region = 'north'", [Cell::Int(None), int(0)]),
    ];
    for (predicate, expected) in cases {
        assert_eq!(
            oracle(&format!("{GLOBAL} WHERE {predicate}")).await?,
            [expected],
            "WHERE {predicate}"
        );
    }

    // filter为null或省略时不过滤：负数与NULL金额行都进入聚合。
    let mut unfiltered = base_definition();
    unfiltered["filter"] = Json::Null;
    let compiled = compile_with_source(&request_of(&unfiltered, GLOBAL)?, oracle_source()?)?;
    assert_eq!(rows(&compiled).await?, [[int(41), int(6)]]);

    // 消费WHERE只能看到公开维度。
    for (predicate, code) in [
        ("amount > 5", ErrorCode::UnknownField),
        ("revenue > 5", ErrorCode::InvalidMeasure),
    ] {
        assert_eq!(
            rejection(&request(&format!("{GLOBAL} WHERE {predicate}"))?)?,
            expected(code, Stage::QueryBind, "/query"),
            "WHERE {predicate}"
        );
    }
    Ok(())
}

/// 追加nullable utf8源列channel及同名维度。
fn channel_definition() -> Json {
    let mut definition = base_definition();
    if let Some(columns) = definition["source"]["columns"].as_array_mut() {
        columns.push(json!({"name": "channel", "type": "utf8", "nullable": true}));
    }
    if let Some(dimensions) = definition["dimensions"].as_array_mut() {
        dimensions.push(json!({"name": "channel", "expr": "channel"}));
    }
    definition
}

fn channel_source() -> TestResult<Arc<dyn TableProvider>> {
    memory(vec![
        (
            "region",
            texts(&[
                Some("east"),
                Some("east"),
                Some("west"),
                Some("west"),
                None,
                Some("east"),
            ]),
        ),
        (
            "amount",
            ints(&[Some(10), Some(20), Some(7), None, Some(5), Some(-1)]),
        ),
        (
            "channel",
            texts(&[
                Some("web"),
                Some("store"),
                Some("web"),
                Some("store"),
                Some("web"),
                Some("web"),
            ]),
        ),
    ])
}

#[tokio::test]
async fn multiple_dimensions_and_identifier_scopes() -> TestResult {
    let by_region = [
        vec![Cell::Text(None), int(5)],
        vec![text("east"), int(30)],
        vec![text("west"), int(7)],
    ];

    // 两维粒度由消费查询决定。
    let channels = channel_definition();
    let compiled = compile_with_source(
        &request_of(
            &channels,
            "SELECT region, channel, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region, channel",
        )?,
        channel_source()?,
    )?;
    assert_eq!(
        schema(&compiled),
        [
            ("region", "utf8", true),
            ("channel", "utf8", true),
            ("revenue", "int64", true)
        ]
    );
    assert_eq!(
        multiset(rows(&compiled).await?),
        [
            vec![Cell::Text(None), text("web"), int(5)],
            vec![text("east"), text("store"), int(20)],
            vec![text("east"), text("web"), int(10)],
            vec![text("west"), text("web"), int(7)],
        ]
    );
    let compiled = compile_with_source(
        &request_of(
            &channels,
            "SELECT channel, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY channel",
        )?,
        channel_source()?,
    )?;
    assert_eq!(
        multiset(rows(&compiled).await?),
        [vec![text("store"), int(20)], vec![text("web"), int(22)]]
    );

    // 公开维度改名后仍按源region分组；源列名不再公开。
    let mut renamed = base_definition();
    renamed["dimensions"] = json!([{"name": "area", "expr": "region"}]);
    let compiled = compile_with_source(
        &request_of(
            &renamed,
            "SELECT area, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY area",
        )?,
        oracle_source()?,
    )?;
    assert_eq!(
        schema(&compiled),
        [("area", "utf8", true), ("revenue", "int64", true)]
    );
    assert_eq!(multiset(rows(&compiled).await?), by_region);
    assert_eq!(
        rejected(&renamed, GROUPED)?,
        expected(ErrorCode::UnknownField, Stage::QueryBind, "/query")
    );

    // 限定名、表别名、大小写折叠和精确双引号。
    let accepted = [
        (
            "SELECT sales_metrics.region, MEASURE(sales_metrics.revenue) AS revenue FROM sales_metrics GROUP BY sales_metrics.region",
            ["region", "revenue"],
        ),
        (
            "SELECT m.region, MEASURE(m.revenue) AS revenue FROM sales_metrics AS m GROUP BY region",
            ["region", "revenue"],
        ),
        (
            "SELECT REGION, MEASURE(Revenue) AS Total FROM SALES_METRICS GROUP BY Region ORDER BY TOTAL",
            ["region", "total"],
        ),
        (
            "SELECT \"region\", MEASURE(\"revenue\") AS \"Total\" FROM \"sales_metrics\" GROUP BY \"region\" ORDER BY \"Total\"",
            ["region", "Total"],
        ),
    ];
    for (query, names) in accepted {
        let compiled = compile_with_source(&request(query)?, oracle_source()?)?;
        let actual: Vec<&str> = schema(&compiled).iter().map(|column| column.0).collect();
        assert_eq!(actual, names, "查询: {query}");
        assert_eq!(multiset(rows(&compiled).await?), by_region, "查询: {query}");
    }
    let refused = [
        (
            "SELECT sales_metrics.region, MEASURE(revenue) AS revenue FROM sales_metrics AS m GROUP BY region",
            ErrorCode::UnknownRelation,
        ),
        (
            "SELECT sales.region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region",
            ErrorCode::UnknownRelation,
        ),
        (
            "SELECT region, MEASURE(sales_metrics.revenue) AS revenue FROM sales_metrics AS m GROUP BY region",
            ErrorCode::InvalidMeasure,
        ),
        (
            "SELECT \"Region\", MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY \"Region\"",
            ErrorCode::UnknownField,
        ),
        (
            "SELECT region, MEASURE(\"Revenue\") AS revenue FROM sales_metrics GROUP BY region",
            ErrorCode::InvalidMeasure,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM \"Sales_Metrics\" GROUP BY region",
            ErrorCode::UnknownRelation,
        ),
        (
            "SELECT region, MEASURE(revenue) AS \"Total\" FROM sales_metrics GROUP BY region ORDER BY total",
            ErrorCode::InvalidQuery,
        ),
    ];
    for (query, code) in refused {
        assert_eq!(
            rejection(&request(query)?)?,
            expected(code, Stage::QueryBind, "/query"),
            "查询: {query}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn null_empty_distinct_and_overflow_contracts() -> TestResult {
    let mut definition = base_definition();
    if let Some(fields) = definition.as_object_mut() {
        fields.remove("filter");
    }
    definition["measures"] = json!([
        {"name": "total", "expr": "SUM(amount)"},
        {"name": "row_count", "expr": "COUNT(*)"},
        {"name": "amount_count", "expr": "COUNT(amount)"},
        {"name": "regions", "expr": "COUNT(DISTINCT region)"}
    ]);
    let global = "SELECT MEASURE(total) AS total, MEASURE(row_count) AS row_count, MEASURE(amount_count) AS amount_count, MEASURE(regions) AS regions FROM sales_metrics";
    let grouped = "SELECT region, MEASURE(total) AS total, MEASURE(row_count) AS row_count FROM sales_metrics GROUP BY region";
    let source = |regions: &[Option<&str>], amounts: &[Option<i64>]| {
        memory(vec![("region", texts(regions)), ("amount", ints(amounts))])
    };

    let compiled = compile_with_source(&request_of(&definition, global)?, oracle_source()?)?;
    assert_eq!(
        schema(&compiled),
        [
            ("total", "int64", true),
            ("row_count", "int64", false),
            ("amount_count", "int64", false),
            ("regions", "int64", false)
        ]
    );
    assert_eq!(rows(&compiled).await?, [[int(41), int(6), int(5), int(2)]]);

    // 空输入：全局SUM为NULL、COUNT为0；分组无行。
    let compiled = compile_with_source(&request_of(&definition, global)?, source(&[], &[])?)?;
    assert_eq!(
        rows(&compiled).await?,
        [[Cell::Int(None), int(0), int(0), int(0)]]
    );
    let compiled = compile_with_source(&request_of(&definition, grouped)?, source(&[], &[])?)?;
    assert_eq!(rows(&compiled).await?, Vec::<Vec<Cell>>::new());

    // 全NULL：SUM为NULL，COUNT(*)计行，COUNT(列)与COUNT(DISTINCT 列)排除NULL。
    let compiled = compile_with_source(
        &request_of(&definition, global)?,
        source(&[None, None], &[None, None])?,
    )?;
    assert_eq!(
        rows(&compiled).await?,
        [[Cell::Int(None), int(2), int(0), int(0)]]
    );
    let compiled = compile_with_source(
        &request_of(&definition, grouped)?,
        source(&[None, None], &[None, None])?,
    )?;
    assert_eq!(
        rows(&compiled).await?,
        [[Cell::Text(None), Cell::Int(None), int(2)]]
    );

    // 中间值超出int64但最终结果在范围内时不误报。
    let compiled = compile_with_source(
        &request_of(&definition, global)?,
        source(
            &[Some("a"), Some("a"), Some("a")],
            &[Some(i64::MAX), Some(1), Some(-1)],
        )?,
    )?;
    assert_eq!(
        rows(&compiled).await?,
        [[int(i64::MAX), int(3), int(3), int(1)]]
    );

    // 溢出不得绕回：编译成功，执行报错。
    for amounts in [[Some(i64::MAX), Some(1)], [Some(i64::MIN), Some(-1)]] {
        for query in [global, grouped] {
            let compiled = compile_with_source(
                &request_of(&definition, query)?,
                source(&[Some("a"), Some("a")], &amounts)?,
            )?;
            let error = rows(&compiled)
                .await
                .err()
                .ok_or_else(|| format!("溢出未报错: {amounts:?} {query}"))?;
            let message = error.to_string().to_lowercase();
            assert!(
                message.contains("cast")
                    && (message.contains("overflow") || message.contains("out of range")),
                "错误原因不符: {error}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn distinguishes_parse_errors_from_unsupported_syntax() -> TestResult {
    let parse_errors = [
        "SELEC region FROM sales_metrics",
        "SELECT (region FROM sales_metrics",
        "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY",
        "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics WHERE region = 'east GROUP BY region",
    ];
    for query in parse_errors {
        assert_eq!(
            rejection(&request(query)?)?,
            expected(ErrorCode::SqlParseError, Stage::QueryParse, "/query"),
            "查询: {query}"
        );
    }

    // 定义内的解析错误定位到具体字段。
    let located = [
        ("/metric_view/definition/filter", "amount >="),
        (
            "/metric_view/definition/filter",
            "amount >= 0; DROP TABLE sales",
        ),
        ("/metric_view/definition/dimensions/0/expr", "region +"),
        ("/metric_view/definition/measures/0/expr", "SUM(amount"),
        ("/metric_view/definition/measures/1/expr", "COUNT("),
    ];
    for (path, text) in located {
        let mut definition = base_definition();
        *definition
            .pointer_mut(path.trim_start_matches("/metric_view/definition"))
            .ok_or("定义路径不存在")? = json!(text);
        assert_eq!(
            rejected(&definition, GROUPED)?,
            expected(ErrorCode::SqlParseError, Stage::Definition, path),
            "{path}: {text}"
        );
    }

    // 合法PG语法但超出子集：不得报成解析错误。
    let unsupported = [
        "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics JOIN sales_metrics AS other ON true GROUP BY region",
        "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics, sales_metrics AS other GROUP BY region",
        "SELECT region, MEASURE(revenue) AS revenue FROM (SELECT region FROM sales_metrics) AS inner_query GROUP BY region",
        "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics WHERE region IN (SELECT region FROM sales_metrics) GROUP BY region",
        "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region HAVING region = 'east'",
        "SELECT * FROM sales_metrics",
        "SELECT sales_metrics.*, MEASURE(revenue) AS revenue FROM sales_metrics",
        "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region UNION ALL SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region",
        "WITH other AS (SELECT 1) SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region",
        "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region LIMIT 1 OFFSET 1",
        "SELECT region, SUM(amount) AS revenue FROM sales_metrics GROUP BY region",
        "SELECT region, COUNT(*) AS orders FROM sales_metrics GROUP BY region",
        "SELECT upper(region), MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region",
        "SELECT DISTINCT region FROM sales_metrics",
        "DELETE FROM sales_metrics",
        "VALUES (1)",
        // 多条语句：不能只编译第一条。
        "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region; SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region",
        "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region; DROP TABLE sales",
    ];
    for query in unsupported {
        assert_eq!(
            rejection(&request(query)?)?,
            expected(ErrorCode::UnsupportedSyntax, Stage::QueryBind, "/query"),
            "查询: {query}"
        );
    }

    // 单条语句可带末尾分号。
    assert_eq!(
        multiset(oracle(&format!("{GROUPED};")).await?),
        [
            vec![Cell::Text(None), int(5)],
            vec![text("east"), int(30)],
            vec![text("west"), int(7)],
        ]
    );
    Ok(())
}

#[tokio::test]
async fn validates_all_definitions_and_types() -> TestResult {
    type Mutation = fn(&mut Json);
    fn push(definition: &mut Json, pointer: &str, value: Json) {
        if let Some(items) = definition.pointer_mut(pointer).and_then(Json::as_array_mut) {
            items.push(value);
        }
    }
    let definition_stage = |code, path: &str| {
        let stage = if path.starts_with("/catalog") {
            Stage::Catalog
        } else {
            Stage::Definition
        };
        expected(code, stage, path)
    };
    let cases: [(&str, Mutation, ErrorCode, &str); 30] = [
        (
            "源列重名",
            |d| {
                push(
                    d,
                    "/source/columns",
                    json!({"name": "region", "type": "utf8", "nullable": true}),
                )
            },
            ErrorCode::InvalidCatalog,
            "/catalog/tables/0/columns/2/name",
        ),
        (
            "维度重名",
            |d| {
                push(
                    d,
                    "/dimensions",
                    json!({"name": "region", "expr": "amount"}),
                )
            },
            ErrorCode::InvalidDefinition,
            "/metric_view/definition/dimensions/1/name",
        ),
        (
            "度量与维度重名",
            |d| d["measures"][1]["name"] = json!("region"),
            ErrorCode::InvalidDefinition,
            "/metric_view/definition/measures/1/name",
        ),
        (
            "度量重名",
            |d| d["measures"][1]["name"] = json!("revenue"),
            ErrorCode::InvalidDefinition,
            "/metric_view/definition/measures/1/name",
        ),
        (
            "视图与源表同名",
            |d| d["name"] = json!("sales"),
            ErrorCode::InvalidDefinition,
            "/metric_view/name",
        ),
        (
            "源列名称非法",
            |d| d["source"]["columns"][0]["name"] = json!("Region"),
            ErrorCode::InvalidCatalog,
            "/catalog/tables/0/columns/0/name",
        ),
        (
            "没有度量",
            |d| d["measures"] = json!([]),
            ErrorCode::InvalidDefinition,
            "/metric_view/definition/measures",
        ),
        (
            "源表没有列",
            |d| d["source"]["columns"] = json!([]),
            ErrorCode::InvalidCatalog,
            "/catalog/tables/0/columns",
        ),
        (
            "维度引用未知源列",
            |d| d["dimensions"][0]["expr"] = json!("missing"),
            ErrorCode::UnknownField,
            "/metric_view/definition/dimensions/0/expr",
        ),
        (
            "度量引用未知源列",
            |d| d["measures"][0]["expr"] = json!("SUM(missing)"),
            ErrorCode::UnknownField,
            "/metric_view/definition/measures/0/expr",
        ),
        (
            "filter引用未知源列",
            |d| d["filter"] = json!("missing >= 0"),
            ErrorCode::UnknownField,
            "/metric_view/definition/filter",
        ),
        (
            "SUM(utf8)",
            |d| d["measures"][0]["expr"] = json!("SUM(region)"),
            ErrorCode::TypeError,
            "/metric_view/definition/measures/0/expr",
        ),
        (
            "filter字面量类型不符",
            |d| d["filter"] = json!("amount = 'x'"),
            ErrorCode::TypeError,
            "/metric_view/definition/filter",
        ),
        (
            "filter对utf8列用数字",
            |d| d["filter"] = json!("region > 1"),
            ErrorCode::TypeError,
            "/metric_view/definition/filter",
        ),
        (
            "filter非整数数字",
            |d| d["filter"] = json!("amount >= 0.5"),
            ErrorCode::TypeError,
            "/metric_view/definition/filter",
        ),
        (
            "filter不是布尔谓词",
            |d| d["filter"] = json!("amount"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/filter",
        ),
        (
            "filter算术表达式",
            |d| d["filter"] = json!("amount + 1"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/filter",
        ),
        (
            "filter与NULL比较",
            |d| d["filter"] = json!("amount = NULL"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/filter",
        ),
        (
            "filter列与列比较",
            |d| d["filter"] = json!("amount >= amount"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/filter",
        ),
        (
            "度量引用其他度量",
            |d| d["measures"][1]["expr"] = json!("SUM(revenue)"),
            ErrorCode::UnknownField,
            "/metric_view/definition/measures/1/expr",
        ),
        (
            "聚合内使用MEASURE",
            |d| d["measures"][1]["expr"] = json!("SUM(MEASURE(revenue))"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/measures/1/expr",
        ),
        (
            "嵌套聚合",
            |d| d["measures"][1]["expr"] = json!("SUM(COUNT(amount))"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/measures/1/expr",
        ),
        (
            "聚合外裸列",
            |d| d["measures"][0]["expr"] = json!("SUM(amount) + amount"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/measures/0/expr",
        ),
        (
            "未列出的聚合",
            |d| d["measures"][0]["expr"] = json!("MEDIAN(amount)"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/measures/0/expr",
        ),
        (
            "SUM(DISTINCT)",
            |d| d["measures"][0]["expr"] = json!("SUM(DISTINCT amount)"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/measures/0/expr",
        ),
        (
            "带FILTER的聚合",
            |d| d["measures"][1]["expr"] = json!("COUNT(amount) FILTER (WHERE amount > 0)"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/measures/1/expr",
        ),
        (
            "维度使用聚合",
            |d| d["dimensions"][0]["expr"] = json!("SUM(amount)"),
            ErrorCode::UnsupportedSyntax,
            "/metric_view/definition/dimensions/0/expr",
        ),
        (
            "维度引用其他维度",
            |d| {
                d["dimensions"] =
                    json!([{"name": "area", "expr": "region"}, {"name": "zone", "expr": "area"}])
            },
            ErrorCode::UnknownField,
            "/metric_view/definition/dimensions/1/expr",
        ),
        (
            "filter引用公开维度名",
            |d| {
                d["dimensions"] = json!([{"name": "area", "expr": "region"}]);
                d["filter"] = json!("area = 'east'");
            },
            ErrorCode::UnknownField,
            "/metric_view/definition/filter",
        ),
        (
            "未被查询使用的坏度量",
            |d| {
                push(
                    d,
                    "/measures",
                    json!({"name": "broken", "expr": "SUM(region)"}),
                )
            },
            ErrorCode::TypeError,
            "/metric_view/definition/measures/2/expr",
        ),
    ];
    for (label, mutate, code, path) in cases {
        let mut definition = base_definition();
        mutate(&mut definition);
        // 维度被改名的用例也不依赖查询：定义错误先于查询绑定。
        assert_eq!(
            rejected(&definition, GROUPED)?,
            definition_stage(code, path),
            "{label}"
        );
    }

    // 校验顺序：定义先于查询；定义内按filter→维度→度量。
    let mut definition = base_definition();
    definition["measures"][1]["expr"] = json!("SUM(region)");
    assert_eq!(
        rejected(&definition, "SELECT amount FROM sales")?,
        definition_stage(
            ErrorCode::TypeError,
            "/metric_view/definition/measures/1/expr"
        )
    );
    definition["filter"] = json!("region > 1");
    definition["dimensions"][0]["expr"] = json!("missing");
    assert_eq!(
        rejected(&definition, GROUPED)?,
        definition_stage(ErrorCode::TypeError, "/metric_view/definition/filter")
    );

    // 消费WHERE的类型不匹配归plan阶段；boolean维度只支持=和<>。
    let mut flags = base_definition();
    push(
        &mut flags,
        "/source/columns",
        json!({"name": "flag", "type": "boolean", "nullable": true}),
    );
    push(
        &mut flags,
        "/dimensions",
        json!({"name": "flag", "expr": "flag"}),
    );
    assert!(
        compile(&request_of(
            &flags,
            &format!("{GLOBAL} WHERE flag = true AND flag <> false")
        )?)
        .is_ok()
    );
    for predicate in ["region = 1", "region = true", "flag = 'yes'", "flag > true"] {
        assert_eq!(
            rejected(&flags, &format!("{GLOBAL} WHERE {predicate}"))?,
            expected(ErrorCode::TypeError, Stage::Plan, "/query"),
            "WHERE {predicate}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn dimension_only_groups_visible_values() -> TestResult {
    let query = "SELECT region FROM sales_metrics GROUP BY region";
    let compiled = compile_with_source(&request(query)?, oracle_source()?)?;
    assert_eq!(compiled.response().capability_set, "semantic_compile_v1");
    assert_eq!(schema(&compiled), [("region", "utf8", true)]);
    assert_eq!(
        multiset(rows(&compiled).await?),
        multiset(vec![
            vec![text("east")],
            vec![text("west")],
            vec![Cell::Text(None)]
        ])
    );
    Ok(())
}

/// H110的编译器核心部分；ready能力标记由API测试覆盖。
#[tokio::test]
async fn grouping_and_ordering_core_contract() -> TestResult {
    let east = || vec![text("east"), int(30)];
    let west = || vec![text("west"), int(7)];
    let null = || vec![Cell::Text(None), int(5)];
    let ordered = [
        (
            "ORDER BY region ASC NULLS LAST LIMIT 2",
            vec![east(), west()],
        ),
        ("ORDER BY region", vec![east(), west(), null()]),
        ("ORDER BY region DESC", vec![null(), west(), east()]),
        (
            "ORDER BY region DESC NULLS LAST",
            vec![west(), east(), null()],
        ),
        ("ORDER BY region NULLS FIRST", vec![null(), east(), west()]),
        ("ORDER BY revenue DESC LIMIT 1", vec![east()]),
        ("ORDER BY revenue, region", vec![null(), west(), east()]),
        ("ORDER BY region LIMIT 10000", vec![east(), west(), null()]),
        ("LIMIT 0", vec![]),
    ];
    for (suffix, rows) in ordered {
        assert_eq!(
            oracle(&format!("{GROUPED} {suffix}")).await?,
            rows,
            "{suffix}"
        );
    }
    let compiled = compile_with_source(
        &request(
            "SELECT region AS area, MEASURE(revenue) AS total FROM sales_metrics GROUP BY region ORDER BY area DESC NULLS LAST, total",
        )?,
        oracle_source()?,
    )?;
    assert_eq!(
        schema(&compiled),
        [("area", "utf8", true), ("total", "int64", true)]
    );
    assert_eq!(rows(&compiled).await?, [west(), east(), null()]);

    let refused = [
        // 分组缺失或与SELECT不一致。
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics",
            ErrorCode::InvalidQuery,
        ),
        (
            "SELECT MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region",
            ErrorCode::InvalidQuery,
        ),
        ("SELECT region FROM sales_metrics", ErrorCode::InvalidQuery),
        // 输出名称。
        (
            "SELECT region, MEASURE(revenue) AS region FROM sales_metrics GROUP BY region",
            ErrorCode::InvalidQuery,
        ),
        (
            "SELECT MEASURE(revenue) AS total, MEASURE(orders) AS Total FROM sales_metrics",
            ErrorCode::InvalidQuery,
        ),
        (
            "SELECT region, region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region",
            ErrorCode::InvalidQuery,
        ),
        (
            "SELECT region, MEASURE(revenue) FROM sales_metrics GROUP BY region",
            ErrorCode::InvalidQuery,
        ),
        // 非法GROUP BY：序号、ALL、分组集、输出别名、度量。
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY 1",
            ErrorCode::UnsupportedSyntax,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY ALL",
            ErrorCode::UnsupportedSyntax,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY ROLLUP (region)",
            ErrorCode::UnsupportedSyntax,
        ),
        (
            "SELECT region AS area, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY area",
            ErrorCode::UnknownField,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region, revenue",
            ErrorCode::InvalidMeasure,
        ),
        // ORDER BY只能引用输出名称。
        (
            "SELECT region AS area, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region ORDER BY region",
            ErrorCode::InvalidQuery,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region ORDER BY orders",
            ErrorCode::InvalidQuery,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region ORDER BY 1",
            ErrorCode::UnsupportedSyntax,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region ORDER BY sales_metrics.region",
            ErrorCode::UnsupportedSyntax,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region ORDER BY MEASURE(revenue)",
            ErrorCode::InvalidMeasure,
        ),
        // LIMIT只接受整数字面量。
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region LIMIT -1",
            ErrorCode::UnsupportedSyntax,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region LIMIT 1 + 1",
            ErrorCode::UnsupportedSyntax,
        ),
        (
            "SELECT region, MEASURE(revenue) AS revenue FROM sales_metrics GROUP BY region FETCH FIRST 1 ROW ONLY",
            ErrorCode::UnsupportedSyntax,
        ),
    ];
    for (query, code) in refused {
        assert_eq!(
            rejection(&request(query)?)?,
            expected(code, Stage::QueryBind, "/query"),
            "查询: {query}"
        );
    }
    assert_eq!(
        rejection(&request(&format!("{GROUPED} LIMIT 10001"))?)?,
        expected(ErrorCode::ResourceLimit, Stage::Request, "/query")
    );
    Ok(())
}

// ---- T4a/T4b：定义体YAML与catalog合同（H111） ----

/// 规格中的定义体示例原文。
const SPEC_YAML: &str = r#"version: "0.1"
source: sales
filter: amount >= 0
dimensions:
  - name: region
    expr: region
measures:
  - name: revenue
    expr: SUM(amount)
  - name: orders
    expr: COUNT(*)
"#;

const DEFINITION: &str = "/metric_view/definition";

fn sales_table(name: &str) -> Json {
    json!({"name": name, "columns": [
        {"name": "region", "type": "utf8", "nullable": true},
        {"name": "amount", "type": "int64", "nullable": true}
    ]})
}

fn yaml_request(definition: &str, tables: Json, query: &str) -> TestResult<CompileRequest> {
    Ok(serde_json::from_value(json!({
        "input_dialect": "postgresql",
        "semantic_profile": metric_compiler::contract::SEMANTIC_PROFILE,
        "metric_view": {"name": "sales_metrics", "definition": definition},
        "catalog": {"tables": tables},
        "query": query
    }))?)
}

/// 定义体在统一oracle数据上的执行结果；catalog只有sales表。
async fn yaml_rows(definition: &str, query: &str) -> TestResult<Vec<Vec<Cell>>> {
    let request = yaml_request(definition, json!([sales_table("sales")]), query)?;
    rows(&compile_with_source(&request, oracle_source()?)?).await
}

fn yaml_rejected(definition: &str, tables: Json) -> TestResult<(ErrorCode, Stage, String)> {
    rejection(&yaml_request(definition, tables, GROUPED)?)
}

#[tokio::test]
async fn metric_view_yaml_and_catalog_contract() -> TestResult {
    let by_region = [
        vec![Cell::Text(None), int(5)],
        vec![text("east"), int(30)],
        vec![text("west"), int(7)],
    ];
    let revenue = "SELECT MEASURE(revenue) AS revenue FROM sales_metrics";

    // 规格示例原文及等价写法：未加引号的version、注释、文档标记、块标量、flow/JSON风格。
    let equivalent = [
        SPEC_YAML.to_owned(),
        SPEC_YAML.replace("source: sales", "source: SELECT region, amount FROM sales"),
        SPEC_YAML.replace(
            "source: sales",
            "source: |\n  SELECT region, amount\n  FROM sales",
        ),
        SPEC_YAML.replace("version: \"0.1\"", "version: 0.1"),
        format!("# 销售指标\n---\n{SPEC_YAML}...\n"),
        SPEC_YAML
            .replace("filter: amount >= 0", "filter: >-\n  amount\n  >= 0")
            .replace("expr: SUM(amount)", "expr: |\n      SUM(amount)"),
        r#"{"version": "0.1", "source": "sales", "filter": "amount >= 0",
            "dimensions": [{"name": "region", "expr": "region"}],
            "measures": [{"name": "revenue", "expr": "SUM(amount)"}]}"#
            .to_owned(),
    ];
    for definition in &equivalent {
        assert_eq!(
            multiset(yaml_rows(definition, GROUPED).await?),
            by_region,
            "定义体:\n{definition}"
        );
    }

    // filter省略或为null时不过滤；dimensions省略或为空值时只有全局粒度。
    let minimal =
        "version: 0.1\nsource: sales\nmeasures:\n  - name: revenue\n    expr: SUM(amount)\n";
    for definition in [
        minimal.to_owned(),
        format!("{minimal}filter: null\n"),
        format!("{minimal}filter: ~\n"),
        format!("{minimal}filter:\ndimensions:\n"),
        format!("{minimal}dimensions: []\n"),
    ] {
        assert_eq!(
            yaml_rows(&definition, revenue).await?,
            [[int(41)]],
            "定义体:\n{definition}"
        );
    }

    // 多段source按catalog全名解析；未被引用的表不校验。
    let catalog = json!([
        {"name": "main.shop.events", "columns": [
            {"name": "Payload", "type": "decimal(38,9)", "nullable": true}
        ]},
        {"name": "Legacy Table", "columns": []},
        sales_table("main.shop.sales"),
    ]);
    for source in [
        "main.shop.sales",
        "MAIN.Shop.\"sales\"",
        "SELECT sales.region, amount FROM MAIN.Shop.\"sales\"",
        "SELECT S.region, s.amount FROM main.shop.sales AS s",
    ] {
        let definition = SPEC_YAML.replace("source: sales", &format!("source: {source}"));
        let request = yaml_request(&definition, catalog.clone(), GROUPED)?;
        let compiled = compile_with_source(&request, oracle_source()?)?;
        assert_eq!(
            multiset(rows(&compiled).await?),
            by_region,
            "source: {source}"
        );
    }

    let sales = || json!([sales_table("sales")]);
    let with = |old: &str, new: &str| SPEC_YAML.replace(old, new);
    let invalid = |path: &str| expected(ErrorCode::InvalidDefinition, Stage::Definition, path);

    // YAML语法与结构。
    let structure = [
        (String::new(), DEFINITION.to_owned()),
        ("# 只有注释\n".to_owned(), DEFINITION.to_owned()),
        (with("source: sales", "source: ["), DEFINITION.to_owned()),
        ("- version: 0.1\n".to_owned(), DEFINITION.to_owned()),
        ("just text".to_owned(), DEFINITION.to_owned()),
        (with("version: \"0.1\"\n", ""), DEFINITION.to_owned()),
        (with("source: sales\n", ""), DEFINITION.to_owned()),
        (
            format!("{SPEC_YAML}---\n{SPEC_YAML}"),
            DEFINITION.to_owned(),
        ),
        (
            format!("{SPEC_YAML}joins: []\n"),
            format!("{DEFINITION}/joins"),
        ),
        (
            format!("{SPEC_YAML}a/b~c: 1\n"),
            format!("{DEFINITION}/a~1b~0c"),
        ),
        (
            format!("{SPEC_YAML}source: sales\n"),
            format!("{DEFINITION}/source"),
        ),
        (
            with("version: \"0.1\"", "version: \"0.2\""),
            format!("{DEFINITION}/version"),
        ),
        (
            with("version: \"0.1\"", "version: 1"),
            format!("{DEFINITION}/version"),
        ),
        (
            with("version: \"0.1\"", "version:"),
            format!("{DEFINITION}/version"),
        ),
        (
            with("version: \"0.1\"", "version: !!str 0.1"),
            format!("{DEFINITION}/version"),
        ),
        (
            with("version: \"0.1\"", "version: [0.1]"),
            format!("{DEFINITION}/version"),
        ),
        (
            with("source: sales", "source:"),
            format!("{DEFINITION}/source"),
        ),
        (
            with("source: sales", "source: \"\""),
            format!("{DEFINITION}/source"),
        ),
        (
            with("source: sales", "source: {name: sales}"),
            format!("{DEFINITION}/source"),
        ),
        (
            with("filter: amount >= 0", "filter: &f amount >= 0"),
            format!("{DEFINITION}/filter"),
        ),
        (
            with("filter: amount >= 0", "filter: &f amount >= 0")
                .replace("expr: COUNT(*)", "expr: *f"),
            format!("{DEFINITION}/filter"),
        ),
        (
            with("expr: COUNT(*)", "expr: *missing"),
            DEFINITION.to_owned(),
        ),
        (
            with("filter: amount >= 0", "filter: [amount]"),
            format!("{DEFINITION}/filter"),
        ),
        (
            with(
                "dimensions:\n  - name: region\n    expr: region",
                "dimensions: region",
            ),
            format!("{DEFINITION}/dimensions"),
        ),
        (
            with("  - name: region\n    expr: region", "  - region"),
            format!("{DEFINITION}/dimensions/0"),
        ),
        (
            with("  - name: region\n    expr: region", "  - name: region"),
            format!("{DEFINITION}/dimensions/0"),
        ),
        (
            with(
                "    expr: COUNT(*)",
                "    expr: COUNT(*)\n    comment: 订单数",
            ),
            format!("{DEFINITION}/measures/1/comment"),
        ),
        (
            with("    expr: COUNT(*)", "    expr: COUNT(*)\n    name: again"),
            format!("{DEFINITION}/measures/1/name"),
        ),
        (
            with("  - name: orders", "  - name: ~"),
            format!("{DEFINITION}/measures/1/name"),
        ),
        (
            with("  - name: orders", "  - name: Orders"),
            format!("{DEFINITION}/measures/1/name"),
        ),
        (
            with("    expr: SUM(amount)", "    expr:\n      - SUM(amount)"),
            format!("{DEFINITION}/measures/0/expr"),
        ),
        (
            "version: 0.1\nsource: sales\n".to_owned(),
            format!("{DEFINITION}/measures"),
        ),
        (
            "version: 0.1\nsource: sales\nmeasures: []\n".to_owned(),
            format!("{DEFINITION}/measures"),
        ),
    ];
    for (definition, path) in &structure {
        assert_eq!(
            yaml_rejected(definition, sales())?,
            invalid(path),
            "定义体:\n{definition}"
        );
    }

    // 深层嵌套不随深度递归：flow嵌套超过YAML读取器上限按语法错误拒绝，
    // 块嵌套读到source的值不是标量即拒绝。
    let flow = format!(
        "version: 0.1\nsource: {}{}\n",
        "[".repeat(20_000),
        "]".repeat(20_000)
    );
    assert_eq!(yaml_rejected(&flow, sales())?, invalid(DEFINITION));
    let block = format!("version: 0.1\nsource:\n{}sales\n", "- ".repeat(20_000));
    assert_eq!(
        yaml_rejected(&block, sales())?,
        invalid(&format!("{DEFINITION}/source"))
    );

    let source_path = format!("{DEFINITION}/source");
    let sources = [
        (
            "(SELECT region, amount FROM sales)",
            ErrorCode::UnsupportedSyntax,
        ),
        ("sales AS s", ErrorCode::SqlParseError),
        ("SELECT FROM WHERE (", ErrorCode::SqlParseError),
        ("missing", ErrorCode::UnknownRelation),
        ("shop.sales", ErrorCode::UnknownRelation),
        ("'\"Sales\"'", ErrorCode::UnknownRelation),
    ];
    for (source, code) in sources {
        assert_eq!(
            yaml_rejected(
                &with("source: sales", &format!("source: {source}")),
                sales()
            )?,
            expected(code, Stage::Definition, &source_path),
            "source: {source}"
        );
    }
    // 没有默认schema；带点的引号标识符是单段，不等于两段表名。
    for source in ["sales", "'\"main.sales\"'"] {
        assert_eq!(
            yaml_rejected(
                &with("source: sales", &format!("source: {source}")),
                json!([sales_table("main.sales")])
            )?,
            expected(ErrorCode::UnknownRelation, Stage::Definition, &source_path),
            "source: {source}"
        );
    }

    // 被引用的catalog表。
    let mut duplicate_column = sales_table("sales");
    duplicate_column["columns"][1]["name"] = json!("region");
    let mut illegal_column = sales_table("sales");
    illegal_column["columns"][1]["name"] = json!("Amount");
    let mut decimal = sales_table("sales");
    decimal["columns"][1]["type"] = json!("decimal(39,9)");
    let mut wide = sales_table("sales");
    if let Some(columns) = wide["columns"].as_array_mut() {
        for index in 0..127 {
            columns.push(json!({"name": format!("c{index}"), "type": "int64", "nullable": true}));
        }
    }
    let catalogs = [
        (
            json!([duplicate_column]),
            ErrorCode::InvalidCatalog,
            Stage::Catalog,
            "/catalog/tables/0/columns/1/name",
        ),
        (
            json!([illegal_column]),
            ErrorCode::InvalidCatalog,
            Stage::Catalog,
            "/catalog/tables/0/columns/1/name",
        ),
        (
            json!([{"name": "sales", "columns": []}]),
            ErrorCode::InvalidCatalog,
            Stage::Catalog,
            "/catalog/tables/0/columns",
        ),
        (
            json!([
                sales_table("sales"),
                sales_table("other"),
                sales_table("sales")
            ]),
            ErrorCode::InvalidCatalog,
            Stage::Catalog,
            "/catalog/tables/2/name",
        ),
        (
            json!([sales_table("other"), decimal]),
            ErrorCode::UnsupportedType,
            Stage::Catalog,
            "/catalog/tables/1/columns/1/type",
        ),
        (
            json!([wide]),
            ErrorCode::ResourceLimit,
            Stage::Request,
            "/catalog/tables/0/columns",
        ),
    ];
    for (tables, code, stage, path) in catalogs {
        assert_eq!(
            yaml_rejected(SPEC_YAML, tables.clone())?,
            expected(code, stage, path),
            "catalog: {tables}"
        );
    }
    assert_eq!(
        yaml_rejected(
            &with("source: sales", "source: a.b.c.d"),
            json!([sales_table("a.b.c.d")])
        )?,
        expected(
            ErrorCode::InvalidCatalog,
            Stage::Catalog,
            "/catalog/tables/0/name"
        )
    );

    // 引号能精确匹配到的表，其各段名称仍须是小写标识符。
    assert_eq!(
        yaml_rejected(
            &with("source: sales", "source: 'main.\"Sales\"'"),
            json!([sales_table("main.Sales")])
        )?,
        expected(
            ErrorCode::InvalidCatalog,
            Stage::Catalog,
            "/catalog/tables/0/name"
        )
    );

    // 视图名称：合法性，以及不得与任何单段表名相同（即使该表未被引用）。
    let named = |name: &str, tables: Json| -> TestResult<(ErrorCode, Stage, String)> {
        let mut request = serde_json::to_value(json!({
            "input_dialect": "postgresql",
            "semantic_profile": metric_compiler::contract::SEMANTIC_PROFILE,
            "metric_view": {"name": name, "definition": SPEC_YAML},
            "catalog": {"tables": tables},
            "query": GROUPED
        }))?;
        request["query"] = json!(GROUPED.replace("sales_metrics", name));
        rejection(&serde_json::from_value(request)?)
    };
    assert_eq!(
        named("Sales_Metrics", sales())?,
        invalid("/metric_view/name")
    );
    assert_eq!(
        named(
            "events",
            json!([sales_table("sales"), {"name": "events", "columns": []}])
        )?,
        invalid("/metric_view/name")
    );

    // 预算：定义体64 KiB、source 16 KiB、32个维度与度量。
    let padded =
        |bytes: usize| format!("{SPEC_YAML}#{}\n", "x".repeat(bytes - SPEC_YAML.len() - 2));
    assert_eq!(
        multiset(yaml_rows(&padded(64 * 1024), GROUPED).await?),
        by_region
    );
    let limit = |path: &str| expected(ErrorCode::ResourceLimit, Stage::Request, path);
    assert_eq!(
        yaml_rejected(&padded(64 * 1024 + 1), sales())?,
        limit(DEFINITION)
    );
    assert_eq!(
        yaml_rejected(
            &with(
                "source: sales",
                &format!("source: {}", "a".repeat(16 * 1024 + 1))
            ),
            sales()
        )?,
        limit(&source_path)
    );
    let many = |key: &str, count: usize, expr: &str| {
        let items: String = (0..count)
            .map(|index| format!("  - name: item_{index}\n    expr: {expr}\n"))
            .collect();
        format!("version: 0.1\nsource: sales\n{key}:\n{items}")
    };
    let measures = "measures:\n  - name: revenue\n    expr: SUM(amount)\n";
    assert!(
        compile(&yaml_request(
            &format!("{}{measures}", many("dimensions", 32, "region")),
            sales(),
            revenue
        )?)
        .is_ok()
    );
    assert_eq!(
        yaml_rejected(
            &format!("{}{measures}", many("dimensions", 33, "region")),
            sales()
        )?,
        limit(&format!("{DEFINITION}/dimensions"))
    );
    assert!(
        compile(&yaml_request(
            &many("measures", 32, "COUNT(*)"),
            sales(),
            "SELECT MEASURE(item_0) AS item_0 FROM sales_metrics"
        )?)
        .is_ok()
    );
    assert_eq!(
        yaml_rejected(&many("measures", 33, "COUNT(*)"), sales())?,
        limit(&format!("{DEFINITION}/measures"))
    );

    // 校验顺序：定义体结构先于catalog；source及其表先于filter。
    assert_eq!(
        yaml_rejected(&format!("{SPEC_YAML}joins: []\n"), json!([]))?,
        invalid(&format!("{DEFINITION}/joins"))
    );
    assert_eq!(
        yaml_rejected(
            &with("filter: amount >= 0", "filter: missing >= 0"),
            json!([])
        )?,
        expected(ErrorCode::UnknownRelation, Stage::Definition, &source_path)
    );
    Ok(())
}

/// T4a/T4b独立审查的回归用例；不单独映射H编号。
#[tokio::test]
async fn metric_view_review_regressions_keep_contract() -> TestResult {
    let sales = || json!([sales_table("sales")]);
    let with = |old: &str, new: &str| SPEC_YAML.replace(old, new);
    let invalid = |path: &str| expected(ErrorCode::InvalidDefinition, Stage::Definition, path);
    let source_path = format!("{DEFINITION}/source");

    // NUL是YAML读取器的流结束哨兵：不能让其后的内容被静默丢弃。
    for definition in [
        format!("{SPEC_YAML}\u{0}filter: [unterminated"),
        with("source: sales", "source: sales\u{0}junk"),
    ] {
        assert_eq!(
            yaml_rejected(&definition, sales())?,
            invalid(DEFINITION),
            "定义体: {definition:?}"
        );
    }

    // 单引号文本是字符串字面量，不是标识符。
    for (source, table) in [
        ("\"'sales'\"", "sales"),
        ("\"main.'shop'.sales\"", "main.shop.sales"),
    ] {
        assert_eq!(
            yaml_rejected(
                &with("source: sales", &format!("source: {source}")),
                json!([sales_table(table)])
            )?,
            expected(ErrorCode::SqlParseError, Stage::Definition, &source_path),
            "source: {source}"
        );
    }

    // 流首BOM不属于内容。
    assert_eq!(
        multiset(yaml_rows(&format!("\u{feff}{SPEC_YAML}"), GROUPED).await?),
        [
            vec![Cell::Text(None), int(5)],
            vec![text("east"), int(30)],
            vec![text("west"), int(7)],
        ]
    );

    // 定义体尺寸属于请求预算，先于视图名称；缺少度量属于定义体结构，先于source和catalog。
    let oversized = format!("{SPEC_YAML}#{}\n", "x".repeat(64 * 1024));
    let request: CompileRequest = serde_json::from_value(json!({
        "input_dialect": "postgresql",
        "semantic_profile": metric_compiler::contract::SEMANTIC_PROFILE,
        "metric_view": {"name": "Bad", "definition": oversized},
        "catalog": {"tables": sales()},
        "query": GROUPED
    }))?;
    assert_eq!(
        rejection(&request)?,
        expected(ErrorCode::ResourceLimit, Stage::Request, DEFINITION)
    );
    for definition in [
        "version: 0.1\nsource: nowhere\n",
        "version: 0.1\nsource: nowhere\nmeasures: []\n",
        "version: 0.1\nsource: SELECT 1\nmeasures:\n",
    ] {
        assert_eq!(
            yaml_rejected(definition, json!([]))?,
            invalid(&format!("{DEFINITION}/measures")),
            "定义体: {definition}"
        );
    }

    // 预算边界的允许一侧：恰好128列、source恰好16 KiB。
    let mut wide = sales_table("sales");
    if let Some(columns) = wide["columns"].as_array_mut() {
        for index in 0..126 {
            columns.push(json!({"name": format!("c{index}"), "type": "int64", "nullable": true}));
        }
    }
    assert!(compile(&yaml_request(SPEC_YAML, json!([wide]), GROUPED)?).is_ok());
    assert_eq!(
        yaml_rejected(
            &with(
                "source: sales",
                &format!("source: {}", "a".repeat(16 * 1024))
            ),
            sales()
        )?,
        expected(ErrorCode::UnknownRelation, Stage::Definition, &source_path)
    );

    // 键必须是普通标量；不同引号写法的同名键仍是重复键；容器上的锚点和tag同样拒绝。
    let keys = [
        (
            format!("? [version]\n: 0.1\n{SPEC_YAML}"),
            DEFINITION.to_owned(),
        ),
        (
            with("version: \"0.1\"", "!!str version: \"0.1\""),
            DEFINITION.to_owned(),
        ),
        (
            with("version: \"0.1\"", "&v version: \"0.1\""),
            DEFINITION.to_owned(),
        ),
        (
            format!("{SPEC_YAML}\"source\": sales\n"),
            source_path.clone(),
        ),
        (
            format!("{SPEC_YAML}<<: {{a: 1}}\n"),
            format!("{DEFINITION}/<<"),
        ),
        (
            with("dimensions:", "dimensions: !!seq"),
            format!("{DEFINITION}/dimensions"),
        ),
        (
            with("measures:", "measures: &m"),
            format!("{DEFINITION}/measures"),
        ),
        (
            with("  - name: orders", "  - &item\n    name: orders"),
            format!("{DEFINITION}/measures/1"),
        ),
    ];
    for (definition, path) in &keys {
        assert_eq!(
            yaml_rejected(definition, sales())?,
            invalid(path),
            "定义体:\n{definition}"
        );
    }

    // plain的null写法对必填字段即为空；带引号的同名文本仍按文本读取。
    assert_eq!(
        yaml_rejected(&with("expr: COUNT(*)", "expr: null"), sales())?,
        invalid(&format!("{DEFINITION}/measures/1/expr"))
    );
    assert_eq!(
        yaml_rejected(&with("expr: COUNT(*)", "expr: \"null\""), sales())?,
        expected(
            ErrorCode::UnsupportedSyntax,
            Stage::Definition,
            &format!("{DEFINITION}/measures/1/expr")
        )
    );

    // 视图名只与单段表名冲突；与多段表名的末段相同是允许的。
    let request: CompileRequest = serde_json::from_value(json!({
        "input_dialect": "postgresql",
        "semantic_profile": metric_compiler::contract::SEMANTIC_PROFILE,
        "metric_view": {"name": "sales", "definition": with("source: sales", "source: main.sales")},
        "catalog": {"tables": [sales_table("main.sales")]},
        "query": "SELECT MEASURE(revenue) AS revenue FROM sales"
    }))?;
    let compiled = compile_with_source(&request, oracle_source()?)?;
    assert_eq!(rows(&compiled).await?, [[int(42)]]);
    Ok(())
}
