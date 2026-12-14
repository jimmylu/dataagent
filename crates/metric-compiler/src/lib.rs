//! 语义编译基座：请求合同、定义体与catalog绑定、查询绑定入口和类型化逻辑计划。

pub mod backend;
pub mod contract;
mod definition;
mod metric_view;
mod period;
mod query;
mod rolling;
mod source;
mod sql;
mod sql_source;
mod to_date;

pub use source::SchemaOnlySource;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use contract::{Column, CompileRequest, CompileResponse};
use datafusion::arrow::datatypes::{DataType, SchemaRef};
use datafusion::catalog::TableProvider;
use datafusion::common::Column as DfColumn;
use datafusion::common::tree_node::{Transformed, TreeNode};
use datafusion::datasource::provider_as_source;
use datafusion::functions_aggregate::expr_fn::sum;
use datafusion::logical_expr::{Expr, LogicalPlan, LogicalPlanBuilder, expr_fn::cast};
use datafusion::prelude::{DataFrame, SessionConfig, SessionContext};
use sql::ScalarType;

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
    capability_set: &'static str,
    tables: Vec<usize>,
    table_names: Vec<String>,
    aggregate_results: Vec<Option<DataType>>,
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
            capability_set: self.capability_set.to_owned(),
            output_schema: self.output_schema.clone(),
            logical_plan: contract::LogicalPlanDescription {
                format: "datafusion_logical_plan_text".to_owned(),
                text: self.plan.display_indent().to_string(),
            },
            diagnostics: Vec::new(),
        }
    }
}

/// 生产编译入口：只规划schema，不扫描数据。
pub fn compile(request: &CompileRequest) -> Result<CompiledQuery, CompileError> {
    build(request, |_, schema| {
        Some(Arc::new(SchemaOnlySource::new(Arc::clone(schema))))
    })
}

/// 使用调用方提供的源表提供器进行同一绑定与规划流程。
///
/// 测试可注入内存表执行计划；生产路径不得借此读取数据。
pub fn compile_with_source(
    request: &CompileRequest,
    source: Arc<dyn TableProvider>,
) -> Result<CompiledQuery, CompileError> {
    let mut first = None;
    build(request, |index, _| {
        (*first.get_or_insert(index) == index).then(|| Arc::clone(&source))
    })
}

pub fn compile_with_sources(
    request: &CompileRequest,
    sources: &BTreeMap<usize, Arc<dyn TableProvider>>,
) -> Result<CompiledQuery, CompileError> {
    build(request, |index, _| sources.get(&index).cloned())
}

/// 内部列名使用大写前缀，避免与只允许小写的源列名冲突。
/// 用不折叠的列引用，否则col()会把名称按未加引号标识符转成小写。
fn exact_column(name: impl Into<String>) -> Expr {
    Expr::Column(DfColumn::new_unqualified(name))
}

fn group_name(dimension: usize) -> String {
    format!("METRIC_DIM_{dimension}")
}

fn aggregate_name(position: usize) -> String {
    format!("METRIC_AGG_{position}")
}

#[derive(Default)]
struct Aggregates {
    positions: HashMap<Expr, usize>,
    expressions: Vec<Expr>,
    results: Vec<Option<DataType>>,
}

impl Aggregates {
    fn register(&mut self, node: Expr, result: Option<DataType>) -> Expr {
        let position = self.positions.entry(node.clone()).or_insert_with(|| {
            let index = self.expressions.len();
            self.expressions.push(node.alias(aggregate_name(index)));
            self.results.push(result);
            index
        });
        exact_column(aggregate_name(*position))
    }

    fn project(&mut self, expr: Expr) -> Result<Expr, CompileError> {
        let result = expr
            .transform_down(|node| {
                Ok(match node {
                    Expr::Cast(mut cast)
                        if matches!(*cast.expr, Expr::AggregateFunction(_))
                            && !matches!(cast.field.data_type(), DataType::Decimal256(..)) =>
                    {
                        *cast.expr =
                            self.register(*cast.expr, Some(cast.field.data_type().clone()));
                        Transformed::yes(Expr::Cast(cast))
                    }
                    Expr::AggregateFunction(_) => Transformed::yes(self.register(node, None)),
                    _ => Transformed::no(node),
                })
            })
            .map_err(CompileError::planner)?;
        Ok(result.data)
    }
}

fn source_frame(
    request: &CompileRequest,
    definition: &definition::BoundDefinition,
    mut provider: impl FnMut(usize, &SchemaRef) -> Option<Arc<dyn TableProvider>>,
) -> Result<(DataFrame, Vec<usize>), CompileError> {
    let context = SessionContext::new_with_config(
        SessionConfig::new()
            .set_str("datafusion.sql_parser.dialect", "PostgreSQL")
            .set_str("datafusion.execution.time_zone", "UTC"),
    );
    let mut tables = Vec::new();
    let frame = definition.input.frame(&mut |index, schema| {
        let source = provider(index, schema).ok_or_else(|| {
            CompileError::new(
                ErrorCode::InvalidRequest,
                Stage::Request,
                format!("/catalog/tables/{index}"),
                "缺少源表提供器",
            )
        })?;
        if source.schema() != *schema {
            return Err(CompileError::new(
                ErrorCode::InvalidRequest,
                Stage::Request,
                format!("/catalog/tables/{index}/columns"),
                "源表提供器的schema与catalog声明不一致",
            ));
        }
        tables.push(index);
        if matches!(definition.input.plan, sql_source::SourcePlan::Table(_)) {
            return context.read_table(source).map_err(CompileError::planner);
        }
        let name = &request.catalog.tables[index].name;
        let plan = LogicalPlanBuilder::scan(name.as_str(), provider_as_source(source), None)
            .and_then(|builder| builder.build())
            .map_err(CompileError::planner)?;
        Ok(DataFrame::new(context.state(), plan))
    })?;
    Ok((frame, tables))
}

fn build(
    request: &CompileRequest,
    provider: impl FnMut(usize, &SchemaRef) -> Option<Arc<dyn TableProvider>>,
) -> Result<CompiledQuery, CompileError> {
    let definition = definition::bind(request)?;
    let (mut frame, mut tables) = source_frame(request, &definition, provider)?;
    let table_names = tables
        .iter()
        .map(|index| request.catalog.tables[*index].name.clone())
        .collect();
    let capability_set = if matches!(definition.input.plan, sql_source::SourcePlan::Table(_)) {
        contract::CAPABILITY_SET
    } else {
        contract::SQL_SOURCE_CAPABILITY_SET
    };
    let mut query = query::bind(&definition, &request.query)?;
    if let Some(predicate) = &definition.filter {
        frame = frame
            .filter(predicate.clone())
            .map_err(CompileError::planner)?;
    }
    let mut aggregates = Aggregates::default();
    if let Some(days) = rolling::longest(&query) {
        frame = rolling::build(
            frame,
            &definition,
            &query,
            days,
            &mut tables,
            &mut aggregates,
        )?;
    } else if let Some(start) = to_date::requested(&query) {
        frame = to_date::build(frame, &definition, &query, start, &mut aggregates)?;
    } else if let Some(measure) = period::compared_measure(&query) {
        frame = period::build(
            frame,
            &definition,
            &query,
            measure,
            &mut tables,
            &mut aggregates,
        )?;
    } else {
        frame = project(frame, &definition, &mut query, &mut aggregates)?;
    }
    if !query.order_by.is_empty() {
        let sorts = query
            .order_by
            .iter()
            .map(|order| exact_column(order.name.clone()).sort(order.ascending, order.nulls_first))
            .collect();
        frame = frame.sort(sorts).map_err(CompileError::planner)?;
    }
    if let Some(limit) = query.limit {
        frame = frame.limit(0, Some(limit)).map_err(CompileError::planner)?;
    }
    let plan = frame.into_unoptimized_plan();
    let output_schema = output_columns(&plan, &definition, &query)?;
    Ok(CompiledQuery {
        table_names,
        plan,
        output_schema,
        capability_set,
        tables,
        aggregate_results: aggregates.results,
    })
}

fn project(
    mut frame: DataFrame,
    definition: &definition::BoundDefinition,
    query: &mut query::BoundQuery,
    aggregates: &mut Aggregates,
) -> Result<DataFrame, CompileError> {
    if let Some(predicate) = &query.filter {
        frame = frame
            .filter(predicate.clone())
            .map_err(CompileError::planner)?;
    }
    let groups = query
        .group
        .iter()
        .map(|dimension| {
            definition.dimensions[*dimension]
                .value
                .expr
                .clone()
                .alias(group_name(*dimension))
        })
        .collect();
    let mut outputs = Vec::with_capacity(query.outputs.len());
    let mut ranking = None;
    for output in &query.outputs {
        let (expr, name) = match output {
            query::Output::Dimension { dimension, name } => {
                (exact_column(group_name(*dimension)), name)
            }
            query::Output::Measure {
                measure,
                name,
                mode,
            } => {
                let expr = definition.measures[*measure].value.expr.clone();
                let value = aggregates.project(expr)?;
                if let query::MeasureMode::Rank(spec) = mode {
                    ranking = Some(spec.window(value).alias("METRIC_RANK"));
                    (cast(exact_column("METRIC_RANK"), DataType::Int64), name)
                } else {
                    (value, name)
                }
            }
        };
        outputs.push(expr.alias(name));
    }
    let having = query
        .having
        .take()
        .map(|predicate| aggregates.project(predicate))
        .transpose()?;
    frame = frame
        .aggregate(groups, std::mem::take(&mut aggregates.expressions))
        .map_err(CompileError::planner)?;
    if let Some(predicate) = having {
        frame = frame.filter(predicate).map_err(CompileError::planner)?;
    }
    if let Some(window) = ranking {
        frame = frame.window(vec![window]).map_err(CompileError::planner)?;
        if let Some(limit) = query.top_n {
            let rank = cast(exact_column("METRIC_RANK"), DataType::Int64);
            frame = frame
                .filter(rank.lt_eq(datafusion::logical_expr::lit(limit)))
                .map_err(CompileError::planner)?;
        }
    }
    frame.select(outputs).map_err(CompileError::planner)
}

/// 从实际计划提取输出合同，并核对名称顺序与SELECT一致。
fn output_columns(
    plan: &LogicalPlan,
    definition: &definition::BoundDefinition,
    query: &query::BoundQuery,
) -> Result<Vec<Column>, CompileError> {
    let fields = plan.schema().fields();
    if fields.len() != query.outputs.len() {
        return Err(CompileError::internal("计划输出列数与SELECT不一致"));
    }
    fields
        .iter()
        .zip(&query.outputs)
        .map(|(field, output)| {
            let (expected, kind, nullable) = match output {
                query::Output::Dimension { dimension, name } => {
                    let bound = &definition.dimensions[*dimension].value;
                    (name, bound.data_type, bound.nullable)
                }
                query::Output::Measure {
                    measure,
                    name,
                    mode,
                } => {
                    let bound = &definition.measures[*measure].value;
                    if matches!(mode, query::MeasureMode::Rank(_)) {
                        (name, ScalarType::Int64, false)
                    } else if matches!(mode, query::MeasureMode::Compare(kind) if kind.growth()) {
                        (name, ScalarType::Decimal(38, 6), true)
                    } else {
                        (name, bound.data_type, bound.nullable)
                    }
                }
            };
            let data_type = ScalarType::from_data_type(field.data_type()).ok_or_else(|| {
                CompileError::internal(format!("计划输出类型不受支持: {:?}", field.data_type()))
            })?;
            if field.name() != expected || data_type != kind || field.is_nullable() != nullable {
                return Err(CompileError::internal("计划输出与合同不一致"));
            }
            Ok(Column {
                name: field.name().clone(),
                data_type: data_type.tag(),
                nullable: field.is_nullable(),
            })
        })
        .collect()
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
