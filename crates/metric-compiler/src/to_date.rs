use std::collections::BTreeMap;

use datafusion::arrow::array::Date32Array;
use datafusion::arrow::datatypes::DataType;
use datafusion::common::ScalarValue;
use datafusion::common::tree_node::{Transformed, TreeNode};
use datafusion::functions_aggregate::sum::sum_udaf;
use datafusion::logical_expr::{Expr, WindowFrame, expr::WindowFunction, lit};
use datafusion::prelude::DataFrame;

use crate::definition::BoundDefinition;
use crate::query::{BoundQuery, MeasureMode, Output};
use crate::sql::grain::TimeGrain;
use crate::{
    Aggregates, CompileError, ErrorCode, ScalarType, Stage, exact_column, period, sql_source,
};

pub(crate) fn requested(query: &BoundQuery) -> Option<TimeGrain> {
    let mut start = None;
    for output in &query.outputs {
        if let Output::Measure {
            mode: MeasureMode::ToDate(unit),
            ..
        } = output
        {
            if *unit == TimeGrain::Year {
                return Some(*unit);
            }
            start = Some(*unit);
        }
    }
    start
}

fn invalid() -> CompileError {
    CompileError::new(
        ErrorCode::InvalidQuery,
        Stage::QueryBind,
        "/query",
        "MTD/YTD 需要单表、单个日期日分组、有效日期范围和基于 SUM 的度量",
    )
}

fn running_sum(day: &Expr, input: Expr, unit: TimeGrain) -> Expr {
    let mut window = WindowFunction::new(sum_udaf(), vec![input]);
    window.params.partition_by = vec![unit.call(day.clone(), DataType::Date32)];
    window.params.order_by = vec![day.clone().sort(true, false)];
    window.params.window_frame = WindowFrame::new(Some(true));
    Expr::WindowFunction(Box::new(window))
}

pub(crate) fn build(
    frame: DataFrame,
    definition: &BoundDefinition,
    query: &BoundQuery,
    start: TimeGrain,
    aggregates: &mut Aggregates,
) -> Result<DataFrame, CompileError> {
    let [dimension] = query.group.as_slice() else {
        return Err(invalid());
    };
    let date = &definition.dimensions[*dimension].value;
    if !matches!(definition.input.plan, sql_source::SourcePlan::Table(_))
        || date.data_type != ScalarType::Date
        || period::grain(&date.expr).ok() != Some(TimeGrain::Day)
        || query.having.is_some()
    {
        return Err(invalid());
    }
    let predicate = query.filter.as_ref().ok_or_else(invalid)?;
    let (first, last) =
        period::bounds(predicate, &date.expr, TimeGrain::Day).map_err(|_| invalid())?;
    let lower = start
        .start(&Date32Array::from(vec![first]))
        .map_err(CompileError::planner)?
        .value(0);
    let day = exact_column("METRIC_DAY");
    let mut months = BTreeMap::new();
    let mut years = BTreeMap::new();
    let mut outputs = Vec::new();
    for output in &query.outputs {
        match output {
            Output::Dimension { name, .. } => outputs.push(day.clone().alias(name)),
            Output::Measure {
                measure,
                name,
                mode,
            } => {
                let value = aggregates.project(definition.measures[*measure].value.expr.clone())?;
                let unit = match mode {
                    MeasureMode::Plain => {
                        outputs.push(value.alias(name));
                        continue;
                    }
                    MeasureMode::Compare(_) | MeasureMode::Rolling(_) => return Err(invalid()),
                    MeasureMode::ToDate(unit) => *unit,
                };
                let windows = if unit == TimeGrain::Month {
                    &mut months
                } else {
                    &mut years
                };
                let value = value
                    .transform_down(|expr| {
                        let Expr::Column(column) = &expr else {
                            return Ok(Transformed::no(expr));
                        };
                        let alias = format!("{}_{}", unit.unit(), column.name);
                        windows
                            .entry(alias.clone())
                            .or_insert_with(|| running_sum(&day, expr, unit).alias(&alias));
                        Ok(Transformed::yes(exact_column(alias)))
                    })
                    .map_err(CompileError::planner)?;
                outputs.push(value.data.alias(name));
            }
        }
    }
    for expr in &aggregates.expressions {
        if !matches!(expr, Expr::Alias(alias) if matches!(alias.expr.as_ref(),
            Expr::AggregateFunction(function) if function.func.name() == "sum"))
        {
            return Err(invalid());
        }
    }
    let range = |key: Expr, from| {
        key.clone()
            .gt_eq(lit(ScalarValue::Date32(Some(from))))
            .and(key.lt_eq(lit(ScalarValue::Date32(Some(last)))))
    };
    let mut frame = frame
        .filter(range(date.expr.clone(), lower))
        .and_then(|frame| {
            frame.aggregate(
                vec![date.expr.clone().alias("METRIC_DAY")],
                std::mem::take(&mut aggregates.expressions),
            )
        })
        .map_err(CompileError::planner)?;
    for windows in [months, years] {
        if !windows.is_empty() {
            frame = frame
                .window(windows.into_values().collect())
                .map_err(CompileError::planner)?;
        }
    }
    frame
        .filter(range(day, first))
        .and_then(|frame| frame.select(outputs))
        .map_err(CompileError::planner)
}
