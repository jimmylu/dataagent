use datafusion::arrow::compute::kernels::cast_utils::Parser;
use datafusion::arrow::datatypes::Date32Type;
use datafusion::common::{JoinType, ScalarValue};
use datafusion::logical_expr::{Expr, expr_fn::when, lit};
use datafusion::prelude::DataFrame;

use crate::definition::BoundDefinition;
use crate::query::{BoundQuery, MeasureMode, Output};
use crate::sql::grain::TimeGrain;
use crate::{
    Aggregates, CompileError, ErrorCode, ScalarType, Stage, exact_column, period, sql_source,
};

pub(crate) fn longest(query: &BoundQuery) -> Option<i32> {
    query
        .outputs
        .iter()
        .filter_map(|output| match output {
            Output::Measure {
                mode: MeasureMode::Rolling(days),
                ..
            } => Some(*days),
            _ => None,
        })
        .max()
}

fn invalid() -> CompileError {
    CompileError::new(
        ErrorCode::InvalidQuery,
        Stage::QueryBind,
        "/query",
        "滚动窗口需要单表、一个业务日、有效日期范围及 SUM 或 COUNT DISTINCT 度量",
    )
}

fn start(day: &Expr, days: i32) -> Expr {
    day.clone() - lit(ScalarValue::new_interval_dt(days - 1, 0))
}

fn conditional(mut expr: Expr, predicate: Option<Expr>) -> Result<Expr, CompileError> {
    let input = match &mut expr {
        Expr::Cast(result) => {
            let Expr::AggregateFunction(sum) = result.expr.as_mut() else {
                return Err(invalid());
            };
            if sum.func.name() != "sum" {
                return Err(invalid());
            }
            let [Expr::Cast(wide)] = sum.params.args.as_mut_slice() else {
                return Err(invalid());
            };
            wide.expr.as_mut()
        }
        Expr::AggregateFunction(count) if count.func.name() == "count" && count.params.distinct => {
            count.params.args.first_mut().ok_or_else(invalid)?
        }
        _ => return Err(invalid()),
    };
    if let Some(condition) = predicate {
        *input = when(condition, input.clone())
            .end()
            .map_err(CompileError::planner)?;
    }
    Ok(expr)
}

pub(crate) fn build(
    frame: DataFrame,
    definition: &BoundDefinition,
    query: &BoundQuery,
    longest: i32,
    tables: &mut Vec<usize>,
    aggregates: &mut Aggregates,
) -> Result<DataFrame, CompileError> {
    let [dimension] = query.group.as_slice() else {
        return Err(invalid());
    };
    let sql_source::SourcePlan::Table(table) = definition.input.plan else {
        return Err(invalid());
    };
    let date = &definition.dimensions[*dimension].value;
    let key = &date.expr;
    if date.data_type != ScalarType::Date
        || period::grain(key).ok() != Some(TimeGrain::Day)
        || query.having.is_some()
    {
        return Err(invalid());
    }
    let filter = query.filter.as_ref().ok_or_else(invalid)?;
    let (first, last) = period::bounds(filter, key, TimeGrain::Day).map_err(|_| invalid())?;
    let lower = first.checked_sub(longest - 1).ok_or_else(invalid)?;
    if lower < Date32Type::parse("0001-01-01").ok_or_else(invalid)? {
        return Err(invalid());
    }
    let day = exact_column("METRIC_DAY");
    let mut outputs = Vec::new();
    for output in &query.outputs {
        match output {
            Output::Dimension { name, .. } => outputs.push(day.clone().alias(name)),
            Output::Measure {
                measure,
                mode,
                name,
            } => {
                let predicate = match mode {
                    MeasureMode::Plain => Some(key.clone().eq(day.clone())),
                    MeasureMode::Rolling(days) if *days == longest => None,
                    MeasureMode::Rolling(days) => Some(key.clone().gt_eq(start(&day, *days))),
                    _ => return Err(invalid()),
                };
                let value = definition.measures[*measure].value.expr.clone();
                outputs.push(
                    aggregates
                        .project(conditional(value, predicate)?)?
                        .alias(name),
                );
            }
        }
    }
    let days = frame
        .clone()
        .filter(filter.clone())
        .and_then(|frame| frame.aggregate(vec![key.clone().alias("METRIC_DAY")], vec![]))
        .map_err(CompileError::planner)?;
    let bound = |day| lit(ScalarValue::Date32(Some(day)));
    let range = key
        .clone()
        .gt_eq(bound(lower))
        .and(key.clone().lt_eq(bound(last)));
    let history = frame.filter(range).map_err(CompileError::planner)?;
    tables.push(table);
    let window = key
        .clone()
        .gt_eq(start(&day, longest))
        .and(key.clone().lt_eq(day.clone()));
    days.join_on(history, JoinType::Inner, [window])
        .and_then(|frame| frame.aggregate(vec![day], std::mem::take(&mut aggregates.expressions)))
        .and_then(|frame| frame.select(outputs))
        .map_err(CompileError::planner)
}
