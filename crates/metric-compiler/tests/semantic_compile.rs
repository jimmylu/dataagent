//! H101/H105业务编译测试：执行被测编译器生成的实际计划，不使用手写等价SQL。
use std::sync::Arc;

use datafusion::arrow::array::{Array, Int64Array, StringArray};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, Field, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::catalog::TableProvider;
use datafusion::datasource::MemTable;
use datafusion::logical_expr::LogicalPlan;
use datafusion::prelude::SessionContext;
use metric_compiler::contract::{Column, CompileRequest};
use metric_compiler::{ErrorCode, Stage, compile, compile_with_source};
use serde_json::json;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn request(query: &str) -> TestResult<CompileRequest> {
    request_with(query, None, false)
}

/// filter为None时使用默认的`amount >= 0`；with_flag追加boolean源列flag。
fn request_with(query: &str, filter: Option<&str>, with_flag: bool) -> TestResult<CompileRequest> {
    let mut columns = vec![
        json!({"name": "region", "type": "utf8", "nullable": true}),
        json!({"name": "amount", "type": "int64", "nullable": true}),
    ];
    if with_flag {
        columns.push(json!({"name": "flag", "type": "boolean", "nullable": true}));
    }
    let value = json!({
        "input_dialect": "postgresql",
        "semantic_profile": metric_compiler::contract::SEMANTIC_PROFILE,
        "definition": {
            "name": "sales_metrics",
            "source": {"name": "sales", "columns": columns},
            "filter": filter.unwrap_or("amount >= 0"),
            "dimensions": [{"name": "region", "expr": "region"}],
            "measures": [
                {"name": "revenue", "expr": "SUM(amount)"},
                {"name": "orders", "expr": "COUNT(*)"}
            ]
        },
        "query": query
    });
    Ok(serde_json::from_value(value)?)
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
            "/definition/filter"
        )
    );
    let parens = format!("{}amount >= 0{}", "(".repeat(65), ")".repeat(65));
    assert_eq!(
        rejection(&request_with(global, Some(&parens), false)?)?,
        expected(
            ErrorCode::ResourceLimit,
            Stage::Request,
            "/definition/filter"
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
                "/definition/filter"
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
            "/definition/filter"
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
            "/definition/filter"
        )
    );
    Ok(())
}
