use datafusion::arrow::datatypes::DataType;
use datafusion::common::ScalarValue;
use datafusion::functions::core::nullif;
use datafusion::logical_expr::{Expr, expr_fn::cast, lit};
use datafusion::sql::sqlparser::ast::BinaryOperator;

use super::{error, quotient_type};
use crate::sql::{BoundColumn, CheckedOp, ScalarType, Scope};
use crate::{CompileError, ErrorCode};

mod decimal_ratio;

pub(crate) fn share(value: Expr, total: Expr, scale: i8) -> Expr {
    decimal_ratio::bind(value, scale, total, scale).expr
}

pub(crate) fn growth(current: Expr, baseline: Expr, precision: u8, scale: i8) -> Expr {
    let wide = DataType::Decimal256(precision, scale);
    let difference = cast(current, wide.clone()) - cast(baseline.clone(), wide);
    let result = DataType::Decimal128((precision + 1).min(38), scale);
    decimal_ratio::bind(cast(difference, result), scale, baseline, scale).expr
}

fn ratio(left: BoundColumn, denominator: Expr, precision: u8, scale: i8) -> BoundColumn {
    let data_type = quotient_type(precision, scale);
    let numerator = cast(left.expr, DataType::Decimal256(76, scale + 1));
    let known_nonzero =
        matches!(&denominator, Expr::Literal(ScalarValue::Int64(Some(value)), _) if *value != 0);
    let nonzero = if known_nonzero {
        denominator
    } else {
        nullif().call(vec![denominator, lit(0_i64)])
    };
    let denominator = cast(nonzero, DataType::Decimal256(19, 0));
    BoundColumn {
        expr: cast(numerator / denominator, data_type.data_type()),
        data_type,
        nullable: left.nullable || !known_nonzero,
    }
}

pub(super) fn combine(
    left: BoundColumn,
    op: &BinaryOperator,
    right: BoundColumn,
    scope: &Scope<'_>,
) -> Result<BoundColumn, CompileError> {
    use BinaryOperator::{Divide, Minus, Multiply, Plus};
    use ScalarType::{Decimal, Int64};

    let path = scope.path;
    let literal = matches!(left.expr, Expr::Literal(..)) || matches!(right.expr, Expr::Literal(..));
    let (expr, data_type) = match (left.data_type, op, right.data_type) {
        (Int64, Plus, Int64) => (CheckedOp::Add.call(left.expr, right.expr), Int64),
        (Int64, Minus, Int64) => (CheckedOp::Sub.call(left.expr, right.expr), Int64),
        (Int64, Multiply, Int64) => (CheckedOp::Mul.call(left.expr, right.expr), Int64),
        (Int64, Divide, Int64) => return Ok(ratio(left, right.expr, 19, 0)),
        (Decimal(precision, scale), Divide, Int64) => {
            return Ok(ratio(left, right.expr, precision, scale));
        }
        (Int64, Divide, Decimal(_, scale)) => {
            return Ok(decimal_ratio::bind(left.expr, 0, right.expr, scale));
        }
        (Decimal(_, first), Divide, Decimal(_, second)) => {
            return Ok(decimal_ratio::bind(left.expr, first, right.expr, second));
        }
        (_, Plus | Minus | Multiply, _) if literal => {
            let operation = match op {
                Plus => CheckedOp::Add,
                Minus => CheckedOp::Sub,
                _ => CheckedOp::Mul,
            };
            operation.decimal(
                (left.expr, left.data_type),
                (right.expr, right.data_type),
                scope,
            )?
        }
        (Decimal(first, scale), Plus | Minus, Decimal(second, other)) if scale == other => {
            let result = Decimal((first.max(second) + 1).min(38), scale);
            let left = cast(left.expr, DataType::Decimal256(first, scale));
            let right = cast(right.expr, DataType::Decimal256(second, scale));
            let wide = if *op == Plus {
                left + right
            } else {
                left - right
            };
            (cast(wide, result.data_type()), result)
        }
        (_, Plus | Minus | Multiply | Divide, _) => {
            return Err(error(
                ErrorCode::TypeError,
                path,
                format!(
                    "不支持的聚合结果类型组合 {} {op} {}",
                    left.data_type.tag(),
                    right.data_type.tag()
                ),
            ));
        }
        _ => {
            return Err(error(
                ErrorCode::UnsupportedSyntax,
                path,
                format!("不支持的聚合组合运算符 {op}"),
            ));
        }
    };
    Ok(BoundColumn {
        expr,
        data_type,
        nullable: left.nullable || right.nullable,
    })
}
