use datafusion::functions_aggregate::min_max::max_udaf;
use datafusion::logical_expr::{Expr, expr::WindowFunction};
use datafusion::prelude::DataFrame;

use super::{calendar, exact_column};
use crate::definition::BoundDefinition;
use crate::query::{BoundQuery, ClosingKey, Output};
use crate::sql::ScalarType;
use crate::sql::grain::TimeGrain;
use crate::sql_source::SourcePlan;
use crate::{CompileError, ErrorCode, Stage};

fn direct_sum(expr: &Expr) -> bool {
    matches!(expr, Expr::Cast(result)
        if matches!(result.expr.as_ref(), Expr::AggregateFunction(function)
            if function.func.name() == "sum"))
}

pub(super) fn select(
    mut frame: DataFrame,
    definition: &BoundDefinition,
    query: &mut BoundQuery,
    key: ClosingKey,
) -> Result<DataFrame, CompileError> {
    let entity = &definition.dimensions[key.entity].value;
    let day = &definition.dimensions[key.day].value;
    if !matches!(definition.input.plan, SourcePlan::Table(_))
        || query.having.is_some()
        || entity.data_type != ScalarType::Int64
        || entity.nullable
        || entity.expr.try_as_col().is_none()
        || day.data_type != ScalarType::Date
        || calendar::grain(&day.expr) != Some(TimeGrain::Day)
        || query.outputs.iter().any(|output| {
            matches!(output, Output::Measure { measure, .. }
                if !direct_sum(&definition.measures[*measure].value.expr))
        })
    {
        return Err(CompileError::new(
            ErrorCode::InvalidQuery,
            Stage::QueryBind,
            "/query",
            "CLOSING_SUM 需要单表、非空整数实体列、业务日和直接 SUM，不支持 HAVING",
        ));
    }
    if let Some(predicate) = query.filter.take() {
        frame = frame.filter(predicate).map_err(CompileError::planner)?;
    }
    let mut window = WindowFunction::new(max_udaf(), vec![day.expr.clone()]);
    window.params.partition_by = query
        .group
        .iter()
        .map(|index| definition.dimensions[*index].value.expr.clone())
        .collect();
    if !window.params.partition_by.contains(&entity.expr) {
        window.params.partition_by.push(entity.expr.clone());
    }
    let latest = Expr::WindowFunction(Box::new(window)).alias("CLOSING_DAY");
    frame
        .window(vec![latest])
        .and_then(|frame| frame.filter(day.expr.clone().eq(exact_column("CLOSING_DAY"))))
        .map_err(CompileError::planner)
}
