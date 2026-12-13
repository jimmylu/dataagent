use datafusion::common::{DFSchema, ScalarValue};
use datafusion::logical_expr::{Expr, ExprSchemable, expr::Case, lit};
use datafusion::sql::sqlparser::ast::{Expr as AstExpr, Value};

use super::{BoundColumn, Operand, ScalarType, Scope, bind_predicate, operand};
use crate::CompileError;

fn bind_result(
    expr: &AstExpr,
    scope: &Scope<'_>,
    result_type: &mut Option<ScalarType>,
) -> Result<Option<Expr>, CompileError> {
    if matches!(expr, AstExpr::Value(value) if value.value == Value::Null) {
        return Ok(None);
    }
    let (value, data_type) = match operand(scope, expr)? {
        Operand::Column(column, data_type) => (column, data_type),
        Operand::Literal(literal) => literal.into_typed(),
    };
    let expected = result_type.get_or_insert(data_type);
    if *expected != data_type {
        return Err(scope.type_error(format!(
            "CASE结果类型不一致，预期{}，实际{}",
            expected.tag(),
            data_type.tag()
        )));
    }
    Ok(Some(value))
}

pub(crate) fn bind_dimension(
    expr: &AstExpr,
    scope: &Scope<'_>,
    schema: &DFSchema,
) -> Result<BoundColumn, CompileError> {
    if matches!(expr, AstExpr::Identifier(_)) {
        return scope.column(expr).cloned();
    }
    let AstExpr::Case {
        operand: None,
        conditions,
        else_result,
        ..
    } = expr
    else {
        return Err(scope.unsupported(expr));
    };
    let mut result_type = None;
    let mut branches = Vec::with_capacity(conditions.len());
    for branch in conditions {
        let predicate = bind_predicate(&branch.condition, scope)?;
        let value = bind_result(&branch.result, scope, &mut result_type)?;
        branches.push((predicate, value));
    }
    let fallback = match else_result {
        Some(value) => bind_result(value, scope, &mut result_type)?,
        None => None,
    };
    let data_type = result_type
        .ok_or_else(|| scope.type_error("CASE至少需要一个非NULL类型的结果".to_owned()))?;
    let null = ScalarValue::try_new_null(&data_type.data_type()).map_err(CompileError::planner)?;
    let typed = |value: Option<Expr>| Box::new(value.unwrap_or_else(|| lit(null.clone())));
    let branches = branches
        .into_iter()
        .map(|(predicate, value)| (Box::new(predicate), typed(value)))
        .collect();
    let expr = Expr::Case(Case::new(None, branches, Some(typed(fallback))));
    let nullable = expr.nullable(schema).map_err(CompileError::planner)?;
    Ok(BoundColumn {
        expr,
        data_type,
        nullable,
    })
}
