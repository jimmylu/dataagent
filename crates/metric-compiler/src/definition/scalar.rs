use std::collections::BTreeMap;

use datafusion::arrow::datatypes::DataType;
use datafusion::common::{DFSchema, tree_node::TreeNode};
use datafusion::functions::core::coalesce;
use datafusion::logical_expr::{
    Expr, ExprSchemable, and, binary_expr, expr::Case, expr_fn::cast, is_not_null, is_null, not, or,
};
use datafusion::sql::sqlparser::ast::{
    BinaryOperator, Expr as AstExpr, FunctionArg, FunctionArgExpr, FunctionArguments,
    UnaryOperator, Value,
};

use super::{
    BoundColumn, CompileError, ScalarType, Scope, bind_aggregate, composite, derived, sql,
    unsupported,
};

pub(super) fn bind_measure(
    expr: &AstExpr,
    scope: &Scope<'_>,
    schema: &DFSchema,
    measures: &BTreeMap<usize, derived::BoundMeasure>,
) -> Result<BoundColumn, CompileError> {
    let result = Measure {
        scope,
        schema,
        measures,
    }
    .value(expr)?;
    if !result
        .expr
        .exists(|node| Ok(matches!(node, Expr::AggregateFunction(_))))
        .map_err(CompileError::planner)?
    {
        return Err(unsupported(scope.path, expr));
    }
    Ok(result)
}

struct Measure<'a> {
    scope: &'a Scope<'a>,
    schema: &'a DFSchema,
    measures: &'a BTreeMap<usize, derived::BoundMeasure>,
}

fn unnest(mut expr: &AstExpr) -> &AstExpr {
    while let AstExpr::Nested(inner) = expr {
        expr = inner;
    }
    expr
}

impl Measure<'_> {
    fn value(&self, expr: &AstExpr) -> Result<BoundColumn, CompileError> {
        let expr = unnest(expr);
        if let Some(number) = sql::numeric_literal(expr) {
            let (expr, data_type) = sql::bind_numeric_literal(number, None, self.scope)?;
            return Ok(BoundColumn {
                expr,
                data_type,
                nullable: false,
            });
        }
        let invalid = || unsupported(self.scope.path, expr);
        let (expr, data_type) = match expr {
            AstExpr::BinaryOp { left, op, right } => {
                return composite::combine(self.value(left)?, op, self.value(right)?, self.scope);
            }
            AstExpr::Function(function) => {
                let name = sql::single_ident(&function.name)
                    .map(sql::fold)
                    .ok_or_else(invalid)?;
                if name == "measure" {
                    let target = derived::reference(function).ok_or_else(invalid)?;
                    return self
                        .measures
                        .values()
                        .find(|measure| measure.name == target)
                        .map(|measure| measure.value.clone())
                        .ok_or_else(invalid);
                }
                if !matches!(name.as_str(), "round" | "coalesce") {
                    return bind_aggregate(expr, self.scope, self.schema);
                }
                let FunctionArguments::List(list) = &function.args else {
                    return Err(invalid());
                };
                if !sql::is_plain_function(function)
                    || list.duplicate_treatment.is_some()
                    || !list.clauses.is_empty()
                {
                    return Err(invalid());
                }
                let args = list
                    .args
                    .iter()
                    .map(|arg| match arg {
                        FunctionArg::Unnamed(FunctionArgExpr::Expr(value)) => Ok(value),
                        _ => Err(invalid()),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                match (name.as_str(), args.as_slice()) {
                    ("round", [input, digits]) => {
                        let input = self.value(input)?;
                        let ScalarType::Decimal(precision, scale) = input.data_type else {
                            return Err(self.scope.type_error("ROUND需要Decimal表达式".into()));
                        };
                        let result = sql::round_type(expr, digits, precision, scale, self.scope)?;
                        let wide = cast(input.expr, DataType::Decimal256(precision, scale));
                        (cast(wide, result.data_type()), result)
                    }
                    ("coalesce", [_, _, ..]) => {
                        let (values, kind) = self.common(args)?;
                        (coalesce().call(values), kind)
                    }
                    _ => return Err(invalid()),
                }
            }
            AstExpr::Case {
                operand: None,
                conditions,
                else_result,
                ..
            } => {
                let results = conditions
                    .iter()
                    .map(|branch| &branch.result)
                    .chain(else_result.as_deref())
                    .collect();
                let (mut values, kind) = self.common(results)?;
                let fallback = if else_result.is_some() {
                    values.pop().ok_or_else(invalid)?
                } else {
                    sql::typed_null(kind)?
                };
                let mut branches = Vec::with_capacity(conditions.len());
                for (branch, value) in conditions.iter().zip(values) {
                    let condition = self.predicate(&branch.condition)?;
                    branches.push((Box::new(condition), Box::new(value)));
                }
                (
                    Expr::Case(Case::new(None, branches, Some(Box::new(fallback)))),
                    kind,
                )
            }
            _ => return Err(invalid()),
        };
        let nullable = expr.nullable(self.schema).map_err(CompileError::planner)?;
        Ok(BoundColumn {
            expr,
            data_type,
            nullable,
        })
    }

    fn common(&self, args: Vec<&AstExpr>) -> Result<(Vec<Expr>, ScalarType), CompileError> {
        let mut target = None;
        let mut values = Vec::with_capacity(args.len());
        let mut numbers = Vec::new();
        for arg in args.into_iter().map(unnest) {
            if let Some(number) = sql::numeric_literal(arg) {
                numbers.push((values.len(), number));
                values.push(None);
                continue;
            }
            if matches!(arg, AstExpr::Value(value) if value.value == Value::Null) {
                values.push(None);
                continue;
            }
            let value = self.value(arg)?;
            if *target.get_or_insert(value.data_type) != value.data_type {
                return Err(self.scope.type_error("聚合后表达式类型不一致".into()));
            }
            values.push(Some(value.expr));
        }
        for (index, number) in numbers {
            let (value, kind) = sql::bind_numeric_literal(number, target, self.scope)?;
            target = Some(kind);
            values[index] = Some(value);
        }
        let kind = target.ok_or_else(|| self.scope.type_error("结果不能全为NULL".into()))?;
        let null = sql::typed_null(kind)?;
        Ok((
            values
                .into_iter()
                .map(|value| value.unwrap_or_else(|| null.clone()))
                .collect(),
            kind,
        ))
    }

    fn predicate(&self, expr: &AstExpr) -> Result<Expr, CompileError> {
        use BinaryOperator::{And, Or};
        let invalid = || unsupported(self.scope.path, expr);
        Ok(match unnest(expr) {
            AstExpr::IsNull(inner) => is_null(self.value(inner)?.expr),
            AstExpr::IsNotNull(inner) => is_not_null(self.value(inner)?.expr),
            AstExpr::UnaryOp {
                op: UnaryOperator::Not,
                expr,
            } => not(self.predicate(expr)?),
            AstExpr::BinaryOp {
                left,
                op: And,
                right,
            } => and(self.predicate(left)?, self.predicate(right)?),
            AstExpr::BinaryOp {
                left,
                op: Or,
                right,
            } => or(self.predicate(left)?, self.predicate(right)?),
            AstExpr::BinaryOp { left, op, right } => {
                let operator = sql::comparison_operator(op).ok_or_else(invalid)?;
                let (values, _) = self.common(vec![left, right])?;
                let [left, right]: [Expr; 2] = values.try_into().map_err(|_| invalid())?;
                binary_expr(left, operator, right)
            }
            _ => return Err(invalid()),
        })
    }
}
