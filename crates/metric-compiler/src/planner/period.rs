use datafusion::arrow::compute::kernels::cast_utils::Parser;
use datafusion::arrow::datatypes::Date32Type;
use datafusion::common::{JoinType, ScalarValue};
use datafusion::logical_expr::{Expr, LogicalPlanBuilder, expr_fn::cast, lit};
use datafusion::prelude::DataFrame;

use super::{Aggregates, calendar, exact_column};
use crate::definition::{self, BoundDefinition};
use crate::query::{BoundQuery, MeasureMode, Output, Periods};
use crate::sql::ScalarType;
use crate::sql::grain::TimeGrain;
use crate::{CompileError, ErrorCode, Stage, sql_source};

fn invalid() -> CompileError {
    CompileError::new(
        ErrorCode::InvalidQuery,
        Stage::QueryBind,
        "/query",
        "同期比较需要单表、一个 Decimal SUM、一个日或月维度和有效日期范围",
    )
}

fn shift(day: i32, unit: TimeGrain) -> Result<i32, CompileError> {
    let result = match unit {
        TimeGrain::Day => day.checked_sub(1),
        TimeGrain::Month => Date32Type::subtract_year_months_opt(day, 1),
        TimeGrain::Year => Date32Type::subtract_year_months_opt(day, 12),
        _ => None,
    };
    let minimum = Date32Type::parse("0001-01-01").ok_or_else(invalid)?;
    result.filter(|date| *date >= minimum).ok_or_else(invalid)
}

pub(super) fn build(
    frame: DataFrame,
    definition: &BoundDefinition,
    query: &BoundQuery,
    periods: Periods,
    tables: &mut Vec<usize>,
    aggregates: &mut Aggregates,
) -> Result<DataFrame, CompileError> {
    let [dimension] = query.group.as_slice() else {
        return Err(invalid());
    };
    let period = &definition.dimensions[*dimension].value;
    let value = &definition.measures[periods.measure].value;
    let ScalarType::Decimal(precision, scale) = value.data_type else {
        return Err(invalid());
    };
    let Expr::Cast(total) = &value.expr else {
        return Err(invalid());
    };
    let sql_source::SourcePlan::Table(table) = definition.input.plan else {
        return Err(invalid());
    };
    if !matches!(total.expr.as_ref(), Expr::AggregateFunction(function) if function.func.name() == "sum")
        || period.data_type != ScalarType::Date
        || query.having.is_some()
        || query.outputs.iter().any(
            |output| matches!(output, Output::Measure { measure, .. } if *measure != periods.measure),
        )
    {
        return Err(invalid());
    }
    let key = &period.expr;
    let unit = calendar::grain(key).ok_or_else(invalid)?;
    let filter = query.filter.as_ref().ok_or_else(invalid)?;
    let (first, last) = calendar::bounds(filter, key, unit).ok_or_else(invalid)?;
    let mut grouped = |predicate: Expr, name: &str, include_sum: bool| {
        let sum = include_sum.then(|| {
            aggregates
                .results
                .insert(name.to_owned(), Some(value.data_type.data_type()));
            total.expr.as_ref().clone().alias(name)
        });
        frame.clone().filter(predicate)?.aggregate(
            vec![key.clone().alias(format!("{name}_date"))],
            sum.into_iter().collect(),
        )
    };
    let current =
        grouped(filter.clone(), "current_value", periods.current).map_err(CompileError::planner)?;
    let (state, plan) = current.into_parts();
    let mut joined = LogicalPlanBuilder::from(plan);
    for (needed, offset, name) in [
        (periods.previous, unit, "previous_value"),
        (periods.annual, TimeGrain::Year, "annual_value"),
    ] {
        if !needed {
            continue;
        }
        let date = |day| lit(ScalarValue::Date32(Some(day)));
        let range = key
            .clone()
            .gt_eq(date(shift(first, offset)?))
            .and(key.clone().lt_eq(date(shift(last, offset)?)));
        let history = grouped(range, name, true).map_err(CompileError::planner)?;
        let lookup = exact_column("current_value_date")
            - lit(offset.period_interval().ok_or_else(invalid)?);
        joined = joined
            .join_with_expr_keys(
                history.into_unoptimized_plan(),
                JoinType::Left,
                (vec![lookup], vec![exact_column(format!("{name}_date"))]),
                None,
            )
            .map_err(CompileError::planner)?;
        tables.push(table);
    }
    let amount = |name| cast(exact_column(name), value.data_type.data_type());
    let outputs = query.outputs.iter().map(|output| match output {
        Output::Dimension { name, .. } => exact_column("current_value_date").alias(name),
        Output::Measure { name, mode, .. } => {
            let current = amount("current_value");
            let result = match mode {
                MeasureMode::Compare(kind) => {
                    let baseline = amount(if kind.annual() {
                        "annual_value"
                    } else {
                        "previous_value"
                    });
                    if kind.growth() {
                        definition::growth(current, baseline, precision, scale)
                    } else {
                        baseline
                    }
                }
                _ => current,
            };
            result.alias(name)
        }
    });
    let plan = joined
        .project(outputs)
        .and_then(|builder| builder.build())
        .map_err(CompileError::planner)?;
    Ok(DataFrame::new(state, plan))
}
