use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use datafusion::arrow::datatypes::{DataType, SchemaRef};
use datafusion::catalog::TableProvider;
use datafusion::common::Column as DfColumn;
use datafusion::common::tree_node::{Transformed, TreeNode};
use datafusion::datasource::provider_as_source;
use datafusion::functions_window::rank::{dense_rank_udwf, rank_udwf};
use datafusion::logical_expr::{
    Expr, LogicalPlan, LogicalPlanBuilder, WindowFrame, expr::WindowFunction, expr_fn::cast,
};
use datafusion::prelude::{DataFrame, SessionConfig, SessionContext};

use crate::contract::{Catalog, Column};
use crate::query::Analysis;
use crate::sql::ScalarType;
use crate::{
    CompileError, CompiledQuery, ErrorCode, SourceBinding, Stage, definition, query, sql_source,
};

mod calendar;
mod closing;
mod fixed;
mod period;
mod rolling;
mod to_date;

/// 内部列名使用大写前缀，避免与只允许小写的源列名冲突。
/// 用不折叠的列引用，否则col()会把名称按未加引号标识符转成小写。
fn exact_column(name: impl Into<String>) -> Expr {
    Expr::Column(DfColumn::new_unqualified(name))
}

fn group_name(dimension: usize) -> String {
    format!("METRIC_DIM_{dimension}")
}

struct Aggregates {
    prefix: &'static str,
    names: HashMap<Expr, String>,
    expressions: Vec<Expr>,
    results: BTreeMap<String, Option<DataType>>,
}

impl Aggregates {
    fn new(prefix: &'static str) -> Self {
        Self {
            prefix,
            names: HashMap::new(),
            expressions: Vec::new(),
            results: BTreeMap::new(),
        }
    }

    fn register(&mut self, node: Expr, result: Option<DataType>) -> Expr {
        let name = self.names.entry(node.clone()).or_insert_with(|| {
            let name = format!("{}_{}", self.prefix, self.expressions.len());
            self.expressions.push(node.alias(&name));
            self.results.insert(name.clone(), result);
            name
        });
        exact_column(name.clone())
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

fn direct_sum(expr: &Expr) -> Option<&Expr> {
    let Expr::Cast(result) = expr else {
        return None;
    };
    match result.expr.as_ref() {
        Expr::AggregateFunction(function) if function.func.name() == "sum" => Some(&result.expr),
        _ => None,
    }
}

fn source_frame(
    catalog: &Catalog,
    definition: &definition::BoundDefinition,
    mut provider: impl FnMut(usize, &SchemaRef) -> Option<Arc<dyn TableProvider>>,
) -> Result<(DataFrame, crate::SourceBindings), CompileError> {
    let context = SessionContext::new_with_config(
        SessionConfig::new()
            .set_str("datafusion.sql_parser.dialect", "PostgreSQL")
            .set_str("datafusion.execution.time_zone", "UTC"),
    );
    let direct = matches!(definition.input.plan, sql_source::SourcePlan::Table(_));
    let mut sources = Vec::new();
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
        let name = &catalog.tables[index].name;
        let frame = if direct {
            context.read_table(source).map_err(CompileError::planner)?
        } else {
            let plan = LogicalPlanBuilder::scan(name.as_str(), provider_as_source(source), None)
                .and_then(|builder| builder.build())
                .map_err(CompileError::planner)?;
            DataFrame::new(context.state(), plan)
        };
        let LogicalPlan::TableScan(scan) = frame.logical_plan() else {
            return Err(CompileError::internal("来源未生成表扫描"));
        };
        sources.push(SourceBinding {
            catalog_index: index,
            logical_name: name.clone(),
            source: Arc::clone(&scan.source),
        });
        Ok(frame)
    })?;
    let bindings = if direct {
        let [source] = sources
            .try_into()
            .map_err(|_| CompileError::internal("单表来源绑定数量错误"))?;
        crate::SourceBindings::Direct(source)
    } else {
        crate::SourceBindings::Sql(sources)
    };
    Ok((frame, bindings))
}

pub(super) fn build(
    model: &crate::ValidatedModel<'_>,
    text: &str,
    provider: impl FnMut(usize, &SchemaRef) -> Option<Arc<dyn TableProvider>>,
) -> Result<CompiledQuery, CompileError> {
    let definition = &model.definition;
    let (mut frame, sources) = source_frame(model.catalog, definition, provider)?;
    let mut query = query::bind(definition, text)?;
    if let Some(predicate) = &definition.filter {
        frame = frame
            .filter(predicate.clone())
            .map_err(CompileError::planner)?;
    }
    if matches!(
        query.analysis,
        Analysis::Aggregate | Analysis::Ranked { .. } | Analysis::Closing(_) | Analysis::Fixed(_)
    ) && let Some(predicate) = &query.filter
    {
        frame = frame
            .filter(predicate.clone())
            .map_err(CompileError::planner)?;
    }
    let mut aggregates = Aggregates::new("METRIC_AGG");
    frame = match query.analysis {
        Analysis::Closing(key) => {
            let latest = closing::select(frame, definition, &query, key)?;
            project(latest, definition, &mut query, &mut aggregates)?
        }
        Analysis::Fixed(key) => fixed::build(frame, definition, &query, key, &mut aggregates)?,
        Analysis::Rolling(width) => {
            rolling::build(frame, definition, &query, width, &mut aggregates)?
        }
        Analysis::ToDate(start) => {
            to_date::build(frame, definition, &query, start, &mut aggregates)?
        }
        Analysis::Compare(periods) => {
            period::build(frame, definition, &query, periods, &mut aggregates)?
        }
        Analysis::Aggregate | Analysis::Ranked { .. } => {
            project(frame, definition, &mut query, &mut aggregates)?
        }
    };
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
    let output_schema = output_columns(&plan, definition, &query)?;
    Ok(CompiledQuery {
        sources,
        plan,
        output_schema,
        aggregate_results: aggregates.results,
    })
}

impl query::Ranking {
    fn window(self, value: Expr) -> Expr {
        let function = if self.dense {
            dense_rank_udwf()
        } else {
            rank_udwf()
        };
        let mut window = WindowFunction::new(function, vec![]);
        if let Some(index) = self.partition {
            window.params.partition_by = vec![exact_column(group_name(index))];
        }
        window.params.order_by = vec![value.sort(self.ascending, self.nulls_first)];
        window.params.window_frame = WindowFrame::new(Some(false));
        Expr::WindowFunction(Box::new(window))
    }
}

fn groups(definition: &definition::BoundDefinition, query: &query::BoundQuery) -> Vec<Expr> {
    query
        .group
        .iter()
        .map(|dimension| {
            definition.dimensions[*dimension]
                .value
                .expr
                .clone()
                .alias(group_name(*dimension))
        })
        .collect()
}

fn project(
    mut frame: DataFrame,
    definition: &definition::BoundDefinition,
    query: &mut query::BoundQuery,
    aggregates: &mut Aggregates,
) -> Result<DataFrame, CompileError> {
    let groups = groups(definition, query);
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
        if let Analysis::Ranked { top_n: Some(limit) } = query.analysis {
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
                    } else if matches!(mode, query::MeasureMode::Compare(kind) if kind.growth())
                        || matches!(
                            mode,
                            query::MeasureMode::Fixed {
                                kind: query::FixedKind::Share,
                                ..
                            }
                        )
                    {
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
