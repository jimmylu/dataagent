use datafusion::arrow::datatypes::Date32Type;
use datafusion::common::ScalarValue;
use datafusion::logical_expr::{Expr, Operator};

use crate::definition::BoundDefinition;
use crate::query::BoundQuery;
use crate::sql::ScalarType;
use crate::sql::grain::{DateTrunc, TimeGrain};
use crate::sql_source::SourcePlan;

pub(super) fn is_snapshot_day(mut expr: &Expr) -> bool {
    while let Expr::ScalarFunction(function) = expr
        && let Some(trunc) = function.func.inner().downcast_ref::<DateTrunc>()
        && trunc.grain == TimeGrain::Day
        && let [input] = function.args.as_slice()
    {
        expr = input;
    }
    matches!(expr, Expr::Column(_) | Expr::Cast(_))
}

pub(super) fn grain(expr: &Expr) -> Option<TimeGrain> {
    match expr {
        Expr::Column(_) | Expr::Cast(_) => Some(TimeGrain::Day),
        Expr::ScalarFunction(function)
            if let Some(trunc) = function.func.inner().downcast_ref::<DateTrunc>()
                && matches!(trunc.grain, TimeGrain::Day | TimeGrain::Month)
                && let [input] = function.args.as_slice()
                && matches!(input, Expr::Column(_) | Expr::Cast(_)) =>
        {
            Some(trunc.grain)
        }
        _ => None,
    }
}

pub(super) fn bounds(filter: &Expr, key: &Expr, unit: TimeGrain) -> Option<(i32, i32)> {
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
        return Some((day, day));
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
                    Date32Type::subtract_year_months_opt(end, 1)?
                };
                return Some((first, last));
            }
        }
    }
    None
}

pub(super) struct BusinessDays<'query> {
    pub key: &'query Expr,
    pub filter: &'query Expr,
    pub first: i32,
    pub last: i32,
}

impl<'query> BusinessDays<'query> {
    pub fn bind(definition: &'query BoundDefinition, query: &'query BoundQuery) -> Option<Self> {
        let [dimension] = query.group.as_slice() else {
            return None;
        };
        let SourcePlan::Table(_) = definition.input.plan else {
            return None;
        };
        let date = &definition.dimensions[*dimension].value;
        if date.data_type != ScalarType::Date
            || grain(&date.expr)? != TimeGrain::Day
            || query.having.is_some()
        {
            return None;
        }
        let filter = query.filter.as_ref()?;
        let (first, last) = bounds(filter, &date.expr, TimeGrain::Day)?;
        Some(Self {
            key: &date.expr,
            filter,
            first,
            last,
        })
    }
}
