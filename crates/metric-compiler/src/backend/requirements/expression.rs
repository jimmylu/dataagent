use datafusion::arrow::datatypes::{DataType, TimeUnit};
use datafusion::common::ScalarValue;
use datafusion::common::tree_node::{TreeNode, TreeNodeRecursion};
use datafusion::logical_expr::{Expr, Operator, WindowFrame};

use super::{Detail, Input, Operation, Outputs, Phase, Reason, Walker};
use crate::backend::Condition;
use crate::query::RollingWindow;
use crate::sql::grain::{DateTrunc, TimeGrain};

impl Operation {
    pub(in crate::backend) fn conditions(self) -> &'static [Condition] {
        use Condition::*;
        match self {
            Self::Scan(_) | Self::InnerJoin | Self::LeftJoin | Self::Group | Self::Global => {
                &[PreserveGrain]
            }
            Self::IntegerDivision => &[PreserveNulls, Truncate, ZeroError, OverflowError],
            Self::Remainder => &[PreserveNulls, ZeroError],
            Self::Add | Self::Subtract | Self::Multiply => &[PreserveNulls, OverflowError],
            Self::Ratio => &[PreserveNulls, ZeroNull, HalfAwayFromZero, OverflowError],
            Self::Round => &[PreserveNulls, HalfAwayFromZero],
            Self::BusinessDate
            | Self::DateTrunc(_)
            | Self::PeriodShift(_)
            | Self::DaysBefore(_) => &[PreserveNulls],
            Self::Sum | Self::RunningSum(_) => {
                &[IgnoreNulls, EmptyNull, WideAccumulator, OverflowError]
            }
            Self::Average => &[IgnoreNulls, EmptyNull, WideAccumulator, HalfAwayFromZero],
            Self::Min | Self::Max => &[IgnoreNulls, EmptyNull],
            Self::ClosingDay => &[PreserveGrain, IgnoreNulls, EmptyNull],
            Self::Count => &[IgnoreNulls, EmptyZero],
            Self::CountAll => &[EmptyZero, PreserveGrain],
            Self::CountDistinct => &[IgnoreNulls, EmptyZero, ExactDistinct],
            Self::UnionAll => &[PreserveGrain, PreserveNulls],
            Self::UnionDistinct => &[ExactDistinct, PreserveNulls],
            Self::Sort { .. } | Self::Rank { .. } => &[NullOrdering],
            _ => &[],
        }
    }
}

fn wide_input(expr: &Expr) -> Option<(&Expr, DataType)> {
    if let Expr::Cast(cast) = expr
        && let data_type @ DataType::Decimal256(..) = cast.field.data_type()
    {
        return Some((&cast.expr, data_type.clone()));
    }
    None
}

fn wide_operation(expr: &Expr) -> Option<(Operation, Vec<&Expr>, DataType)> {
    let Expr::BinaryExpr(binary) = expr else {
        return None;
    };
    let (left, wide) = wide_input(&binary.left)?;
    let (right, _) = wide_input(&binary.right)?;
    match binary.op {
        Operator::Divide => {
            if matches!(right, Expr::Literal(ScalarValue::Int64(Some(value)), _) if *value != 0) {
                return Some((Operation::Ratio, vec![left, right], wide));
            }
            let Expr::ScalarFunction(nonzero) = right else {
                return None;
            };
            let [denominator, Expr::Literal(ScalarValue::Int64(Some(0)), _)] =
                nonzero.args.as_slice()
            else {
                return None;
            };
            (nonzero.name() == "nullif").then_some((
                Operation::Ratio,
                vec![left, denominator],
                wide,
            ))
        }
        Operator::Plus => Some((Operation::Add, vec![left, right], wide)),
        Operator::Minus => Some((Operation::Subtract, vec![left, right], wide)),
        Operator::Multiply => Some((Operation::Multiply, vec![left, right], wide)),
        _ => None,
    }
}

pub(in crate::backend) fn classify<'expr>(
    expr: &'expr Expr,
    phase: Phase,
    detail: &mut Detail,
) -> Vec<&'expr Expr> {
    let mut children = Vec::new();
    let visited = expr.apply_children(|child| {
        children.push(child);
        Ok(TreeNodeRecursion::Continue)
    });
    if visited.is_err() {
        detail.reasons.insert(Reason::UnknownLineage);
        return children;
    }
    detail.operation = match expr {
        Expr::WindowFunction(window) if phase == Phase::Row => {
            let params = &window.params;
            if window.fun.name() != "max"
                || params.args.len() != 1
                || params.partition_by.is_empty()
                || !params.order_by.is_empty()
                || params.window_frame != WindowFrame::new(None)
                || params.distinct
                || params.filter.is_some()
                || params.null_treatment.is_some()
            {
                return children;
            }
            children = params.args.iter().chain(&params.partition_by).collect();
            Operation::ClosingDay
        }
        Expr::WindowFunction(window) if phase == Phase::PostAggregate => {
            let params = &window.params;
            if params.distinct || params.filter.is_some() || params.null_treatment.is_some() {
                return children;
            }
            if matches!(window.fun.name(), "rank" | "dense_rank")
                && params.args.is_empty()
                && params.partition_by.len() <= 1
                && params
                    .partition_by
                    .iter()
                    .all(|key| key.try_as_col().is_some())
                && let [order] = params.order_by.as_slice()
                && params.window_frame == WindowFrame::new(Some(false))
            {
                detail.operation = Operation::Rank {
                    dense: window.fun.name() == "dense_rank",
                    ascending: order.asc,
                    nulls_first: order.nulls_first,
                };
                children = params.partition_by.iter().collect();
                children.push(&order.expr);
                return children;
            }
            if window.fun.name() != "sum" || params.window_frame != WindowFrame::new(Some(true)) {
                return children;
            }
            let ([value], [Expr::ScalarFunction(partition)], [order]) = (
                params.args.as_slice(),
                params.partition_by.as_slice(),
                params.order_by.as_slice(),
            ) else {
                return children;
            };
            let Some(trunc) = partition.func.inner().downcast_ref::<DateTrunc>() else {
                return children;
            };
            if !matches!(trunc.grain, TimeGrain::Month | TimeGrain::Year)
                || !order.asc
                || order.nulls_first
                || partition.args.as_slice() != std::slice::from_ref(&order.expr)
                || order.expr.try_as_col().is_none()
                || value.try_as_col().is_none()
            {
                return children;
            }
            children = vec![value, &order.expr];
            Operation::RunningSum(trunc.grain)
        }
        Expr::AggregateFunction(function) => {
            let params = &function.params;
            if params.filter.is_some()
                || !params.order_by.is_empty()
                || params.null_treatment.is_some()
            {
                return children;
            }
            if let [input] = params.args.as_slice()
                && let Some((original, wide)) = wide_input(input)
            {
                children = vec![original];
                detail.intermediate = Some(wide);
            }
            match (
                function.func.name(),
                params.distinct,
                params.args.as_slice(),
            ) {
                ("sum", false, [_]) => Operation::Sum,
                ("avg", false, [_]) => Operation::Average,
                ("min", false, [_]) => Operation::Min,
                ("max", false, [_]) => Operation::Max,
                ("count", true, [_]) => Operation::CountDistinct,
                ("count", false, [Expr::Literal(ScalarValue::Int64(Some(1)), _)]) => {
                    children.clear();
                    Operation::CountAll
                }
                ("count", false, [_]) => Operation::Count,
                _ => Operation::Unknown,
            }
        }
        Expr::ScalarFunction(function)
            if phase == Phase::Row
                && let Some(trunc) = function.func.inner().downcast_ref::<DateTrunc>() =>
        {
            Operation::DateTrunc(trunc.grain)
        }
        Expr::ScalarFunction(function) => match function.name() {
            "checked_decimal_ratio" if phase == Phase::PostAggregate => {
                let [first, second] = function.args.as_slice() else {
                    return children;
                };
                let (Some((left, wide)), Some((right, _))) =
                    (wide_input(first), wide_input(second))
                else {
                    return children;
                };
                children = vec![left, right];
                detail.intermediate = Some(wide);
                Operation::Ratio
            }
            "checked_add" => Operation::Add,
            "checked_sub" => Operation::Subtract,
            "checked_mul" => Operation::Multiply,
            "checked_div" => Operation::IntegerDivision,
            "checked_rem" => Operation::Remainder,
            "upper" => Operation::Upper,
            "lower" => Operation::Lower,
            "coalesce" => Operation::Coalesce,
            _ => Operation::Unknown,
        },
        Expr::Cast(cast) if matches!(phase, Phase::Row | Phase::PostAggregate) => {
            if phase == Phase::Row
                && cast.field.data_type() == &DataType::Date32
                && let Expr::Cast(zoned) = cast.expr.as_ref()
                && let time @ DataType::Timestamp(TimeUnit::Microsecond, Some(_)) =
                    zoned.field.data_type()
            {
                children = vec![&zoned.expr];
                detail.intermediate = Some(time.clone());
                Operation::BusinessDate
            } else if let Some((op, args, wide)) = wide_operation(&cast.expr) {
                children = args;
                detail.intermediate = Some(wide);
                op
            } else if phase == Phase::PostAggregate
                && matches!(cast.field.data_type(), DataType::Decimal128(..))
                && let Some((original, wide)) = wide_input(&cast.expr)
            {
                children = vec![original];
                detail.intermediate = Some(wide);
                Operation::Round
            } else if phase == Phase::Row
                && matches!(cast.field.data_type(), DataType::Decimal128(..))
            {
                Operation::Round
            } else {
                Operation::Unknown
            }
        }
        Expr::BinaryExpr(binary)
            if phase == Phase::Row
                && binary.op == Operator::Minus
                && let Expr::Literal(value, _) = binary.right.as_ref()
                && let Some(width) = RollingWindow::from_interval(value) =>
        {
            children = vec![&binary.left];
            Operation::DaysBefore(width.offset())
        }
        Expr::BinaryExpr(binary)
            if binary.op == Operator::Minus
                && phase == Phase::PostAggregate
                && let Expr::Literal(value, _) = binary.right.as_ref()
                && let Some(unit) = [TimeGrain::Day, TimeGrain::Month, TimeGrain::Year]
                    .into_iter()
                    .find(|unit| unit.period_interval().as_ref() == Some(value)) =>
        {
            children = vec![&binary.left];
            Operation::PeriodShift(unit)
        }
        Expr::BinaryExpr(binary) => match binary.op {
            Operator::Eq
            | Operator::NotEq
            | Operator::Lt
            | Operator::LtEq
            | Operator::Gt
            | Operator::GtEq
            | Operator::And
            | Operator::Or => Operation::Predicate(binary.op),
            _ => Operation::Unknown,
        },
        Expr::IsNull(_) => Operation::IsNull,
        Expr::IsNotNull(_) => Operation::IsNotNull,
        Expr::Not(_) => Operation::Not,
        Expr::Case(_) => Operation::Case,
        _ => Operation::Unknown,
    };
    children
}

impl Walker<'_> {
    pub(super) fn expression(
        &mut self,
        mut expr: &Expr,
        input: &Input<'_>,
        outputs: &Outputs,
        phase: Phase,
        path: &mut Vec<usize>,
        final_type: Option<&DataType>,
    ) {
        while let Expr::Alias(alias) = expr {
            expr = &alias.expr;
        }
        if matches!(expr, Expr::Column(_) | Expr::Literal(..)) {
            return;
        }
        if phase == Phase::PostAggregate
            && let Expr::Cast(cast) = expr
            && cast.expr.try_as_col().is_some()
        {
            return;
        }
        let mut detail = Detail::new(phase, Operation::Unknown);
        let children = classify(expr, phase, &mut detail);
        let child_phase = if phase == Phase::Aggregate {
            Phase::Row
        } else {
            phase
        };
        for (index, child) in children.into_iter().enumerate() {
            path.push(index);
            self.expression(child, input, outputs, child_phase, path, None);
            path.pop();
            if let Some(value) = input.value(child, &mut detail) {
                detail.inputs.push(value);
            }
        }
        detail.expression_path.clone_from(path);
        input.resolve(expr, &mut detail);
        detail.result = input.value(expr, &mut detail);
        if let (Some(value), Some(data_type)) = (&mut detail.result, final_type) {
            value.data_type = data_type.clone();
        }
        self.emit(detail, outputs);
    }
}
