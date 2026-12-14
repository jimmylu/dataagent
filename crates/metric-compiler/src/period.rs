use datafusion::arrow::compute::kernels::cast_utils::Parser;
use datafusion::arrow::datatypes::Date32Type;
use datafusion::common::{JoinType, ScalarValue};
use datafusion::logical_expr::{Expr, LogicalPlanBuilder, Operator, expr_fn::cast, lit};
use datafusion::prelude::DataFrame;

use crate::definition::{self, BoundDefinition};
use crate::query::{BoundQuery, MeasureMode, Output};
use crate::sql::grain::{DateTrunc, TimeGrain};
use crate::{Aggregates, CompileError, ErrorCode, ScalarType, Stage, exact_column, sql_source};

#[derive(Clone, Copy)]
pub(crate) enum Comparison {
    Previous,
    YearAgo,
    PeriodGrowth,
    YearGrowth,
}

impl Comparison {
    pub(crate) fn growth(self) -> bool {
        matches!(self, Self::PeriodGrowth | Self::YearGrowth)
    }

    fn annual(self) -> bool {
        matches!(self, Self::YearAgo | Self::YearGrowth)
    }
}

pub(crate) fn compared_measure(query: &BoundQuery) -> Option<usize> {
    query.outputs.iter().find_map(|output| match output {
        Output::Measure {
            measure,
            mode: MeasureMode::Compare(_),
            ..
        } => Some(*measure),
        _ => None,
    })
}

fn invalid() -> CompileError {
    CompileError::new(
        ErrorCode::InvalidQuery,
        Stage::QueryBind,
        "/query",
        "同期比较需要单表、一个 Decimal SUM、一个日或月维度和有效日期范围",
    )
}

pub(crate) fn grain(expr: &Expr) -> Result<TimeGrain, CompileError> {
    match expr {
        Expr::Column(_) | Expr::Cast(_) => Ok(TimeGrain::Day),
        Expr::ScalarFunction(function)
            if let Some(trunc) = function.func.inner().downcast_ref::<DateTrunc>()
                && matches!(trunc.grain, TimeGrain::Day | TimeGrain::Month)
                && let [input] = function.args.as_slice()
                && matches!(input, Expr::Column(_) | Expr::Cast(_)) =>
        {
            Ok(trunc.grain)
        }
        _ => Err(invalid()),
    }
}

pub(crate) fn bounds(
    filter: &Expr,
    key: &Expr,
    unit: TimeGrain,
) -> Result<(i32, i32), CompileError> {
    let endpoint = |expr: &Expr, operator| {
        if let Expr::BinaryExpr(binary) = expr
            && binary.op == operator
            && binary.left.as_ref() == key
            && let Expr::Literal(ScalarValue::Date32(Some(day)), _) = binary.right.as_ref()
            && (unit == TimeGrain::Day
                || Date32Type::to_naive_date_opt(*day)?
                    .to_string()
                    .ends_with("-01"))
        {
            Some(*day)
        } else {
            None
        }
    };
    if let Some(day) = endpoint(filter, Operator::Eq) {
        return Ok((day, day));
    }
    if let Expr::BinaryExpr(binary) = filter
        && binary.op == Operator::And
    {
        for (lower, upper) in [(&binary.left, &binary.right), (&binary.right, &binary.left)] {
            if let Some(first) = endpoint(lower, Operator::GtEq)
                && let Some(end) = endpoint(upper, Operator::Lt)
                && first < end
            {
                let last = if unit == TimeGrain::Day {
                    end - 1
                } else {
                    Date32Type::subtract_year_months_opt(end, 1).ok_or_else(invalid)?
                };
                return Ok((first, last));
            }
        }
    }
    Err(invalid())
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

pub(crate) fn interval(unit: TimeGrain) -> Option<ScalarValue> {
    match unit {
        TimeGrain::Day => Some(ScalarValue::new_interval_dt(1, 0)),
        TimeGrain::Month => Some(ScalarValue::new_interval_ym(0, 1)),
        TimeGrain::Year => Some(ScalarValue::new_interval_ym(1, 0)),
        _ => None,
    }
}

pub(crate) fn build(
    frame: DataFrame,
    definition: &BoundDefinition,
    query: &BoundQuery,
    measure: usize,
    tables: &mut Vec<usize>,
    aggregates: &mut Aggregates,
) -> Result<DataFrame, CompileError> {
    let [dimension] = query.group.as_slice() else {
        return Err(invalid());
    };
    let period = &definition.dimensions[*dimension].value;
    let value = &definition.measures[measure].value;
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
            |output| matches!(output, Output::Measure { measure: other, .. } if *other != measure),
        )
    {
        return Err(invalid());
    }
    let key = &period.expr;
    let unit = grain(key)?;
    let filter = query.filter.as_ref().ok_or_else(invalid)?;
    let (first, last) = bounds(filter, key, unit)?;
    let needs_current = query.outputs.iter().any(|output| match output {
        Output::Measure { mode, .. } => match mode {
            MeasureMode::Compare(kind) => kind.growth(),
            _ => true,
        },
        Output::Dimension { .. } => false,
    });
    let grouped = |predicate: Expr, name: &str, include_sum: bool| {
        let sum = include_sum.then(|| total.expr.as_ref().clone().alias(name));
        frame.clone().filter(predicate)?.aggregate(
            vec![key.clone().alias(format!("{name}_date"))],
            sum.into_iter().collect(),
        )
    };
    let current =
        grouped(filter.clone(), "current_value", needs_current).map_err(CompileError::planner)?;
    let (state, plan) = current.into_parts();
    let mut joined = LogicalPlanBuilder::from(plan);
    for (annual, offset, name) in [
        (false, unit, "previous_value"),
        (true, TimeGrain::Year, "annual_value"),
    ] {
        if !query.outputs.iter().any(|output| matches!(output, Output::Measure { mode: MeasureMode::Compare(kind), .. } if kind.annual() == annual)) {
            continue;
        }
        let date = |day| lit(ScalarValue::Date32(Some(day)));
        let range = key
            .clone()
            .gt_eq(date(shift(first, offset)?))
            .and(key.clone().lt_eq(date(shift(last, offset)?)));
        let history = grouped(range, name, true).map_err(CompileError::planner)?;
        let lookup =
            exact_column("current_value_date") - lit(interval(offset).ok_or_else(invalid)?);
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
    aggregates.results.push(Some(value.data_type.data_type()));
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
