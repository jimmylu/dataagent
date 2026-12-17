//! 语义编译基座：请求合同、定义体与catalog绑定、查询绑定入口和类型化逻辑计划。

pub mod backend;
pub mod contract;
mod definition;
pub mod lineage;
mod metric_view;
mod planner;
mod query;
mod source;
mod sql;
mod sql_source;

pub use query::{catalog_query, query_model};
pub use source::SchemaOnlySource;
pub const MAX_SQL_BYTES: usize = sql::MAX_SQL_BYTES;

use std::collections::BTreeMap;
use std::sync::Arc;

use contract::{Catalog, Column, CompileRequest, CompileResponse, MetricViewInput};
use datafusion::arrow::datatypes::DataType;
use datafusion::catalog::TableProvider;
use datafusion::functions_aggregate::expr_fn::sum;
use datafusion::logical_expr::{Expr, LogicalPlan, expr_fn::cast};

/// 错误码是稳定的机器合同；message不作为精确匹配依据。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    InvalidRequest,
    UnsupportedProfile,
    UnsupportedType,
    InvalidCatalog,
    InvalidDefinition,
    SqlParseError,
    UnsupportedSyntax,
    UnknownRelation,
    UnknownField,
    InvalidMeasure,
    InvalidQuery,
    TypeError,
    ResourceLimit,
    CompilerBusy,
    InputIoError,
    InternalError,
}

/// 产生错误的阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Request,
    Definition,
    Catalog,
    QueryParse,
    QueryBind,
    Plan,
    Internal,
}

impl ErrorCode {
    /// 稳定的机器码文本；与规格错误表一致。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRequest => "INVALID_REQUEST",
            Self::UnsupportedProfile => "UNSUPPORTED_PROFILE",
            Self::UnsupportedType => "UNSUPPORTED_TYPE",
            Self::InvalidCatalog => "INVALID_CATALOG",
            Self::InvalidDefinition => "INVALID_DEFINITION",
            Self::SqlParseError => "SQL_PARSE_ERROR",
            Self::UnsupportedSyntax => "UNSUPPORTED_SYNTAX",
            Self::UnknownRelation => "UNKNOWN_RELATION",
            Self::UnknownField => "UNKNOWN_FIELD",
            Self::InvalidMeasure => "INVALID_MEASURE",
            Self::InvalidQuery => "INVALID_QUERY",
            Self::TypeError => "TYPE_ERROR",
            Self::ResourceLimit => "RESOURCE_LIMIT",
            Self::CompilerBusy => "COMPILER_BUSY",
            Self::InputIoError => "INPUT_IO_ERROR",
            Self::InternalError => "INTERNAL_ERROR",
        }
    }
}

impl Stage {
    /// 稳定的阶段文本；与规格错误表一致。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Request => "request",
            Self::Definition => "definition",
            Self::Catalog => "catalog",
            Self::QueryParse => "query_parse",
            Self::QueryBind => "query_bind",
            Self::Plan => "plan",
            Self::Internal => "internal",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub code: ErrorCode,
    pub stage: Stage,
    /// 指向输入字段的JSON Pointer；根错误为空字符串。
    pub path: String,
    pub message: String,
}

impl CompileError {
    pub fn new(
        code: ErrorCode,
        stage: Stage,
        path: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            stage,
            path: path.into(),
            message: message.into(),
        }
    }

    /// 绑定或规划阶段的非预期失败；不应回显内部细节给调用方。
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InternalError, Stage::Internal, "", message)
    }

    /// DataFusion构建计划失败：类型检查应由绑定器先行保证。
    pub(crate) fn planner(error: datafusion::common::DataFusionError) -> Self {
        Self::internal(error.to_string())
    }
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} at {} ({})",
            self.code.as_str(),
            self.stage.as_str(),
            self.path
        )
    }
}

impl std::error::Error for CompileError {}

/// 已绑定、已类型检查且不含指标占位节点的逻辑计划。
#[derive(Debug, Clone)]
pub struct CompiledQuery {
    plan: LogicalPlan,
    output_schema: Vec<Column>,
    sources: SourceBindings,
    aggregate_results: BTreeMap<String, Option<DataType>>,
}

#[derive(Debug, Clone)]
enum SourceBindings {
    Direct(SourceBinding),
    Sql(Vec<SourceBinding>),
}

impl SourceBindings {
    fn as_slice(&self) -> &[SourceBinding] {
        match self {
            Self::Direct(source) => std::slice::from_ref(source),
            Self::Sql(sources) => sources,
        }
    }
}

#[derive(Clone)]
struct SourceBinding {
    catalog_index: usize,
    logical_name: String,
    source: Arc<dyn datafusion::logical_expr::TableSource>,
}

impl std::fmt::Debug for SourceBinding {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SourceBinding")
            .field("catalog_index", &self.catalog_index)
            .field("logical_name", &self.logical_name)
            .finish_non_exhaustive()
    }
}

impl CompiledQuery {
    /// 供测试oracle或后续后端适配器使用的实际计划。
    pub fn logical_plan(&self) -> &LogicalPlan {
        &self.plan
    }

    /// 与SELECT顺序一致的稳定输出合同。
    pub fn output_schema(&self) -> &[Column] {
        &self.output_schema
    }

    /// 面向API/CLI的响应描述；计划文本仅用于调试。
    pub fn response(&self) -> CompileResponse {
        CompileResponse {
            semantic_profile: contract::SEMANTIC_PROFILE.to_owned(),
            capability_set: match self.sources {
                SourceBindings::Direct(_) => contract::CAPABILITY_SET,
                SourceBindings::Sql(_) => contract::SQL_SOURCE_CAPABILITY_SET,
            }
            .to_owned(),
            output_schema: self.output_schema.clone(),
            logical_plan: contract::LogicalPlanDescription {
                format: "datafusion_logical_plan_text".to_owned(),
                text: self.plan.display_indent().to_string(),
            },
            diagnostics: Vec::new(),
        }
    }
}

pub struct ModelInput<'model> {
    pub input_dialect: &'model str,
    pub semantic_profile: &'model str,
    pub metric_view: &'model MetricViewInput,
    pub catalog: &'model Catalog,
}

impl<'model> From<&'model CompileRequest> for ModelInput<'model> {
    fn from(request: &'model CompileRequest) -> Self {
        Self {
            input_dialect: &request.input_dialect,
            semantic_profile: &request.semantic_profile,
            metric_view: &request.metric_view,
            catalog: &request.catalog,
        }
    }
}

pub struct ValidatedModel<'model> {
    definition: definition::BoundDefinition,
    text: &'model str,
    catalog: &'model Catalog,
}

pub fn validate_table(table: &contract::Table) -> Result<(), CompileError> {
    let parts = table.name.split('.').map(str::to_owned).collect::<Vec<_>>();
    let catalog = Catalog {
        tables: vec![table.clone()],
    };
    definition::bind_table(&parts, &catalog).map(|_| ())
}

pub fn validate_model(input: ModelInput<'_>) -> Result<ValidatedModel<'_>, CompileError> {
    Ok(ValidatedModel {
        definition: definition::bind(&input)?,
        text: &input.metric_view.definition,
        catalog: input.catalog,
    })
}

impl ValidatedModel<'_> {
    pub fn dimension_names(&self) -> Vec<&str> {
        self.definition
            .dimensions
            .iter()
            .map(|field| field.name.as_str())
            .collect()
    }

    pub fn measure_names(&self) -> Vec<&str> {
        self.definition
            .measures
            .iter()
            .map(|field| field.name.as_str())
            .collect()
    }

    pub fn referenced_tables(&self) -> std::collections::BTreeSet<usize> {
        let mut indices = std::collections::BTreeSet::new();
        self.definition.input.collect_tables(&mut indices);
        indices
    }

    pub fn compile(&self, query: &str) -> Result<CompiledQuery, CompileError> {
        planner::build(self, query, |_, schema| {
            Some(Arc::new(SchemaOnlySource::new(Arc::clone(schema))))
        })
    }
}

/// 生产编译入口：只规划schema，不扫描数据。
pub fn compile(request: &CompileRequest) -> Result<CompiledQuery, CompileError> {
    validate_model(request.into())?.compile(&request.query)
}

/// 使用调用方提供的源表提供器进行同一绑定与规划流程。
///
/// 测试可注入内存表执行计划；生产路径不得借此读取数据。
pub fn compile_with_source(
    request: &CompileRequest,
    source: Arc<dyn TableProvider>,
) -> Result<CompiledQuery, CompileError> {
    let mut first = None;
    planner::build(
        &validate_model(request.into())?,
        &request.query,
        |index, _| (*first.get_or_insert(index) == index).then(|| Arc::clone(&source)),
    )
}

pub fn compile_with_sources(
    request: &CompileRequest,
    sources: &BTreeMap<usize, Arc<dyn TableProvider>>,
) -> Result<CompiledQuery, CompileError> {
    planner::build(
        &validate_model(request.into())?,
        &request.query,
        |index, _| sources.get(&index).cloned(),
    )
}

/// 为已绑定的int64列构造精确SUM，最终转换超出int64范围时返回执行错误。
///
/// 使用Decimal256的宽累加器避免原生int64 SUM绕回；调用方负责验证输入列类型。
pub fn checked_int64_sum(column: Expr) -> Expr {
    checked_sum(column, 0, DataType::Int64)
}

fn checked_sum(column: Expr, scale: i8, result: DataType) -> Expr {
    cast(sum(cast(column, DataType::Decimal256(76, scale))), result)
}
