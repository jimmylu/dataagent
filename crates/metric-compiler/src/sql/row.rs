use std::any::TypeId;

use datafusion::arrow::array::timezone::Tz;
use datafusion::arrow::datatypes::{DataType, TimeUnit};
use datafusion::common::{DFSchema, ScalarValue};
use datafusion::functions::{
    core::coalesce,
    string::{lower, upper},
};
use datafusion::logical_expr::{Expr, ExprSchemable, expr::Case, expr_fn::cast, lit};
use datafusion::sql::sqlparser::ast::{
    BinaryOperator, CaseWhen, CastKind, DataType as AstType, Expr as AstExpr, FunctionArg,
    FunctionArgExpr, FunctionArguments, UnaryOperator, Value,
};
use datafusion::sql::sqlparser::dialect::{Dialect, PostgreSqlDialect, Precedence};
use datafusion::sql::sqlparser::keywords::Keyword;
use datafusion::sql::sqlparser::parser::{Parser, ParserError};

use super::{
    BoundColumn, ScalarType, Scope, bind_predicate_with, fold, is_plain_function, literal,
    numeric_literal, single_ident,
};
use crate::{CompileError, Stage};

mod arithmetic;
pub(crate) use arithmetic::CheckedOp;

#[derive(Debug)]
struct RowExpressionDialect;

impl Dialect for RowExpressionDialect {
    fn dialect(&self) -> TypeId {
        PostgreSqlDialect {}.dialect()
    }

    fn is_identifier_start(&self, character: char) -> bool {
        PostgreSqlDialect {}.is_identifier_start(character)
    }

    fn is_identifier_part(&self, character: char) -> bool {
        PostgreSqlDialect {}.is_identifier_part(character)
    }

    fn is_reserved_for_identifier(&self, keyword: Keyword) -> bool {
        PostgreSqlDialect {}.is_reserved_for_identifier(keyword)
    }

    fn prec_value(&self, precedence: Precedence) -> u8 {
        PostgreSqlDialect {}.prec_value(precedence)
    }

    fn get_next_precedence(&self, parser: &Parser) -> Option<Result<u8, ParserError>> {
        PostgreSqlDialect {}.get_next_precedence(parser)
    }

    fn supports_filter_during_aggregation(&self) -> bool {
        true
    }

    fn supports_notnull_operator(&self) -> bool {
        true
    }

    fn supports_named_fn_args_with_expr_name(&self) -> bool {
        false
    }
}

pub(crate) fn parse_field(sql: &str, path: &str) -> Result<AstExpr, CompileError> {
    super::parse_expression_with_dialect(sql, Stage::Definition, path, &RowExpressionDialect)
}

pub(crate) fn typed_null(data_type: ScalarType) -> Result<Expr, CompileError> {
    ScalarValue::try_new_null(&data_type.data_type())
        .map(lit)
        .map_err(CompileError::planner)
}

fn bind_date(expr: &AstExpr, scope: &Scope<'_>) -> Result<(Expr, ScalarType), CompileError> {
    let AstExpr::Cast {
        kind: CastKind::Cast,
        expr: input,
        data_type: AstType::Date,
        array: false,
        format: None,
    } = expr
    else {
        return Err(scope.unsupported(expr));
    };
    let (timestamp, zone) = match input.as_ref() {
        AstExpr::AtTimeZone {
            timestamp,
            time_zone,
        } => {
            let AstExpr::Value(value) = time_zone.as_ref() else {
                return Err(scope.unsupported(expr));
            };
            let Value::SingleQuotedString(zone) = &value.value else {
                return Err(scope.unsupported(expr));
            };
            if zone != "UTC" && (!zone.contains('/') || zone.parse::<Tz>().is_err()) {
                return Err(scope.type_error("业务时区需要 UTC 或有效的 IANA 地区名称".into()));
            }
            (timestamp.as_ref(), zone.as_str())
        }
        column => (column, "UTC"),
    };
    let column = scope.column(timestamp)?;
    if column.data_type != ScalarType::Timestamp {
        return Err(scope.type_error("转换到 date 需要 timestamp 列".into()));
    }
    let zoned = DataType::Timestamp(TimeUnit::Microsecond, Some(zone.into()));
    Ok((
        cast(cast(column.expr.clone(), zoned), DataType::Date32),
        ScalarType::Date,
    ))
}

fn bind_function(expr: &AstExpr, scope: &Scope<'_>) -> Result<(Expr, ScalarType), CompileError> {
    let AstExpr::Function(function) = expr else {
        return Err(scope.unsupported(expr));
    };
    let FunctionArguments::List(list) = &function.args else {
        return Err(scope.unsupported(expr));
    };
    if !is_plain_function(function)
        || list.duplicate_treatment.is_some()
        || !list.clauses.is_empty()
    {
        return Err(scope.unsupported(expr));
    }
    let name = single_ident(&function.name).ok_or_else(|| scope.unsupported(expr))?;
    let (builtin, mut result_type) = match (fold(name).as_str(), list.args.len()) {
        ("date_trunc", 2) => return bind_date_trunc(expr, &list.args, scope),
        ("round", 2) => return bind_round(expr, &list.args, scope),
        ("upper", 1) => (upper(), Some(ScalarType::Utf8)),
        ("lower", 1) => (lower(), Some(ScalarType::Utf8)),
        ("coalesce", 2..) => (coalesce(), None),
        _ => return Err(scope.unsupported(expr)),
    };
    let mut args = Vec::with_capacity(list.args.len());
    for arg in &list.args {
        let FunctionArg::Unnamed(FunctionArgExpr::Expr(value)) = arg else {
            return Err(scope.unsupported(expr));
        };
        args.push(bind_result(value, scope, &mut result_type)?);
    }
    let data_type = result_type
        .ok_or_else(|| scope.type_error("COALESCE至少需要一个有类型的参数".to_owned()))?;
    let null = typed_null(data_type)?;
    let args = args
        .into_iter()
        .map(|arg| arg.unwrap_or_else(|| null.clone()))
        .collect();
    Ok((builtin.call(args), data_type))
}

pub(crate) fn bind_row_predicate(expr: &AstExpr, scope: &Scope<'_>) -> Result<Expr, CompileError> {
    bind_predicate_with(expr, scope, &mut |reference| match reference {
        AstExpr::Cast { .. } => bind_date(reference, scope),
        AstExpr::Function(function)
            if single_ident(&function.name).is_some_and(|name| fold(name) == "date_trunc") =>
        {
            bind_function(reference, scope)
        }
        _ => scope.column(reference).map(BoundColumn::expression),
    })
}

fn bind_date_trunc(
    expr: &AstExpr,
    args: &[FunctionArg],
    scope: &Scope<'_>,
) -> Result<(Expr, ScalarType), CompileError> {
    let [
        FunctionArg::Unnamed(FunctionArgExpr::Expr(AstExpr::Value(unit))),
        FunctionArg::Unnamed(FunctionArgExpr::Expr(value)),
    ] = args
    else {
        return Err(scope.unsupported(expr));
    };
    let Value::SingleQuotedString(unit) = &unit.value else {
        return Err(scope.unsupported(expr));
    };
    let grain = super::grain::TimeGrain::parse(unit).ok_or_else(|| {
        scope.type_error("DATE_TRUNC 粒度限 day、week、month、quarter、year".into())
    })?;
    let mut input_type = None;
    let input = bind_result(value, scope, &mut input_type)?;
    let (Some(input), Some(kind @ (ScalarType::Date | ScalarType::Timestamp))) =
        (input, input_type)
    else {
        return Err(scope.type_error("DATE_TRUNC 需要 date 或 timestamp 表达式".into()));
    };
    Ok((grain.call(input, kind.data_type()), kind))
}

fn bind_round(
    expr: &AstExpr,
    args: &[FunctionArg],
    scope: &Scope<'_>,
) -> Result<(Expr, ScalarType), CompileError> {
    let [
        FunctionArg::Unnamed(FunctionArgExpr::Expr(value)),
        FunctionArg::Unnamed(FunctionArgExpr::Expr(digits)),
    ] = args
    else {
        return Err(scope.unsupported(expr));
    };
    let mut input_type = None;
    let input = bind_result(value, scope, &mut input_type)?;
    let (Some(input), Some(ScalarType::Decimal(precision, scale))) = (input, input_type) else {
        return Err(scope.type_error("ROUND需要Decimal表达式".into()));
    };
    let result = round_type(expr, digits, precision, scale, scope)?;
    Ok((cast(input, result.data_type()), result))
}

pub(crate) fn round_type(
    expr: &AstExpr,
    digits: &AstExpr,
    precision: u8,
    scale: i8,
    scope: &Scope<'_>,
) -> Result<ScalarType, CompileError> {
    let digits = numeric_literal(digits)
        .ok_or_else(|| scope.unsupported(expr))?
        .parse::<i8>()
        .ok()
        .filter(|digits| (0..=scale).contains(digits))
        .ok_or_else(|| scope.type_error(format!("ROUND小数位数必须为0至{scale}的整数")))?;
    Ok(ScalarType::Decimal(precision, digits))
}

fn bind_number(mut expr: &AstExpr, scope: &Scope<'_>) -> Result<(Expr, ScalarType), CompileError> {
    while let AstExpr::Nested(inner) = expr {
        expr = inner;
    }
    let mut data_type = None;
    let value = bind_result(expr, scope, &mut data_type)?;
    match (value, data_type) {
        (Some(value), Some(kind @ (ScalarType::Int64 | ScalarType::Decimal(..)))) => {
            Ok((value, kind))
        }
        (None, None) => Ok((lit(ScalarValue::Int64(None)), ScalarType::Int64)),
        _ => Err(scope.type_error("算术需要int64或Decimal".into())),
    }
}

fn fraction(mut expr: &AstExpr) -> Option<std::borrow::Cow<'_, str>> {
    while let AstExpr::Nested(inner) = expr {
        expr = inner;
    }
    numeric_literal(expr).filter(|text| text.contains('.'))
}

fn bind_fraction(
    text: std::borrow::Cow<'_, str>,
    other: ScalarType,
    scope: &Scope<'_>,
) -> Result<(Expr, ScalarType), CompileError> {
    if !matches!(other, ScalarType::Decimal(..)) {
        return Err(scope.type_error("小数必须与Decimal运算且精度不超过38位".into()));
    }
    super::bind_numeric_literal(text, None, scope)
}

fn bind_arithmetic(expr: &AstExpr, scope: &Scope<'_>) -> Result<(Expr, ScalarType), CompileError> {
    match expr {
        AstExpr::BinaryOp { left, op, right } => {
            let operation = match op {
                BinaryOperator::Plus => CheckedOp::Add,
                BinaryOperator::Minus => CheckedOp::Sub,
                BinaryOperator::Multiply => CheckedOp::Mul,
                BinaryOperator::Divide => CheckedOp::Div,
                BinaryOperator::Modulo => CheckedOp::Rem,
                _ => return Err(scope.unsupported(expr)),
            };
            let (left, right) = if let Some(text) = fraction(left) {
                let right = bind_number(right, scope)?;
                (bind_fraction(text, right.1, scope)?, right)
            } else {
                let left = bind_number(left, scope)?;
                let right = match fraction(right) {
                    Some(text) => bind_fraction(text, left.1, scope)?,
                    None => bind_number(right, scope)?,
                };
                (left, right)
            };
            if left.1 == ScalarType::Int64 && right.1 == ScalarType::Int64 {
                Ok((operation.call(left.0, right.0), ScalarType::Int64))
            } else {
                operation.decimal(left, right, scope)
            }
        }
        AstExpr::UnaryOp { op, expr: value } => match op {
            UnaryOperator::Plus => bind_number(value, scope),
            UnaryOperator::Minus => {
                let (input, kind) = bind_number(value, scope)?;
                if let ScalarType::Decimal(precision, scale) = kind {
                    let zero = lit(ScalarValue::Decimal128(Some(0), precision, scale));
                    let wide = datafusion::arrow::datatypes::DataType::Decimal256(precision, scale);
                    let negated = cast(zero, wide.clone()) - cast(input, wide);
                    Ok((cast(negated, kind.data_type()), kind))
                } else {
                    Ok((CheckedOp::Sub.call(lit(0_i64), input), kind))
                }
            }
            _ => Err(scope.unsupported(expr)),
        },
        _ => Err(scope.unsupported(expr)),
    }
}

fn bind_result(
    expr: &AstExpr,
    scope: &Scope<'_>,
    result_type: &mut Option<ScalarType>,
) -> Result<Option<Expr>, CompileError> {
    if matches!(expr, AstExpr::Value(value) if value.value == Value::Null) {
        return Ok(None);
    }
    let (value, data_type) = match expr {
        AstExpr::Nested(inner) => return bind_result(inner, scope, result_type),
        AstExpr::BinaryOp { .. } | AstExpr::UnaryOp { .. } if numeric_literal(expr).is_none() => {
            bind_arithmetic(expr, scope)?
        }
        AstExpr::Function(_) => bind_function(expr, scope)?,
        AstExpr::Cast { .. } => bind_date(expr, scope)?,
        _ => match literal(expr) {
            Some(value) => value.into_typed(scope, None)?,
            None => scope.column(expr)?.expression(),
        },
    };
    let expected = result_type.get_or_insert(data_type);
    if *expected != data_type {
        return Err(scope.type_error(format!(
            "表达式类型不一致，预期{}，实际{}",
            expected.tag(),
            data_type.tag()
        )));
    }
    Ok(Some(value))
}

pub(crate) fn bind_row(
    expr: &AstExpr,
    scope: &Scope<'_>,
    schema: &DFSchema,
) -> Result<BoundColumn, CompileError> {
    if matches!(expr, AstExpr::Identifier(_)) {
        return scope.column(expr).cloned();
    }
    let (expr, data_type) = match expr {
        AstExpr::Nested(inner) => return bind_row(inner, scope, schema),
        AstExpr::BinaryOp { .. } | AstExpr::UnaryOp { .. } if numeric_literal(expr).is_none() => {
            bind_arithmetic(expr, scope)?
        }
        AstExpr::Function(_) => bind_function(expr, scope)?,
        AstExpr::Cast { .. } => bind_date(expr, scope)?,
        AstExpr::Case {
            operand: None,
            conditions,
            else_result,
            ..
        } => bind_case(conditions, else_result.as_deref(), scope)?,
        _ => return Err(scope.unsupported(expr)),
    };
    let nullable = expr.nullable(schema).map_err(CompileError::planner)?;
    Ok(BoundColumn {
        expr,
        data_type,
        nullable,
    })
}

fn bind_case(
    conditions: &[CaseWhen],
    else_result: Option<&AstExpr>,
    scope: &Scope<'_>,
) -> Result<(Expr, ScalarType), CompileError> {
    let mut result_type = None;
    let mut branches = Vec::with_capacity(conditions.len());
    for branch in conditions {
        let predicate = bind_row_predicate(&branch.condition, scope)?;
        let value = bind_result(&branch.result, scope, &mut result_type)?;
        branches.push((predicate, value));
    }
    let fallback = match else_result {
        Some(value) => bind_result(value, scope, &mut result_type)?,
        None => None,
    };
    let data_type = result_type
        .ok_or_else(|| scope.type_error("CASE至少需要一个非NULL类型的结果".to_owned()))?;
    let null = typed_null(data_type)?;
    let typed = |value: Option<Expr>| Box::new(value.unwrap_or_else(|| null.clone()));
    let branches = branches
        .into_iter()
        .map(|(predicate, value)| (Box::new(predicate), typed(value)))
        .collect();
    let expr = Expr::Case(Case::new(None, branches, Some(typed(fallback))));
    Ok((expr, data_type))
}
