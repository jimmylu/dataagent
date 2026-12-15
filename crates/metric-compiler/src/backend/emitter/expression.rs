use datafusion::arrow::datatypes::{DataType, TimeUnit};
use datafusion::logical_expr::{ExprSchemable, Operator};

use super::{DFSchema, Detail, Expr, Operation, Phase, Reason, ScalarValue, column, requirements};

pub(super) fn unalias(mut expr: &Expr) -> &Expr {
    while let Expr::Alias(alias) = expr {
        expr = &alias.expr;
    }
    expr
}

fn sql_type(data_type: &DataType) -> Result<String, Reason> {
    match data_type {
        DataType::Int64 => Ok("BIGINT".into()),
        DataType::Utf8 => Ok("STRING".into()),
        DataType::Boolean => Ok("BOOLEAN".into()),
        DataType::Date32 => Ok("DATE".into()),
        DataType::Timestamp(TimeUnit::Microsecond, Some(zone)) if zone.as_ref() == "UTC" => {
            Ok("DATETIME(6)".into())
        }
        DataType::Decimal128(precision, scale) => Ok(format!("DECIMAL({precision},{scale})")),
        _ => Err(Reason::UnknownOperator),
    }
}

pub(super) fn aggregate(
    detail: &Detail,
    value: &str,
    result: Option<&DataType>,
) -> Result<String, Reason> {
    match detail.operation {
        Operation::CountAll => Ok("COUNT(*)".into()),
        Operation::Count => Ok(format!("COUNT({value})")),
        Operation::CountDistinct => Ok(format!("COUNT(DISTINCT {value})")),
        Operation::Min => Ok(format!("MIN({value})")),
        Operation::Max => Ok(format!("MAX({value})")),
        Operation::Sum => {
            let Some(DataType::Decimal256(_, scale)) = &detail.intermediate else {
                return Err(Reason::UnknownOperator);
            };
            Ok(format!("SUM(CAST({value} AS DECIMAL(38,{scale})))"))
        }
        Operation::Average => {
            let Some(DataType::Decimal128(precision, scale)) = result else {
                return Err(Reason::UnknownOperator);
            };
            let guard = scale + i8::from(*precision < 38);
            Ok(format!("AVG(CAST({value} AS DECIMAL(38,{guard})))"))
        }
        _ => Err(Reason::UnknownOperator),
    }
}

pub(super) struct Scope<'plan> {
    pub schema: &'plan DFSchema,
    pub columns: &'plan [String],
    pub phase: Phase,
}

impl Scope<'_> {
    pub(super) fn render(
        &self,
        expr: &Expr,
        params: &mut Vec<ScalarValue>,
    ) -> Result<String, Reason> {
        let expr = unalias(expr);
        match expr {
            Expr::Column(_) => return column(self.schema, self.columns, expr),
            Expr::Literal(value, _) => {
                let name = sql_type(&value.data_type())?;
                params.push(value.clone());
                return Ok(format!("CAST(? AS {name})"));
            }
            Expr::Cast(cast)
                if self.phase == Phase::PostAggregate && cast.expr.try_as_col().is_some() =>
            {
                let value = self.render(&cast.expr, params)?;
                let name = sql_type(cast.field.data_type())?;
                return Ok(format!("CAST({value} AS {name})"));
            }
            _ => {}
        }
        self.render_operation(expr, params).map(|(sql, _)| sql)
    }

    pub(super) fn render_operation(
        &self,
        expr: &Expr,
        params: &mut Vec<ScalarValue>,
    ) -> Result<(String, Operation), Reason> {
        let mut detail = Detail::new(self.phase, Operation::Unknown);
        let children = requirements::classify(expr, self.phase, &mut detail);
        let decimal_arithmetic = detail.intermediate.is_some()
            && matches!(
                detail.operation,
                Operation::Add | Operation::Subtract | Operation::Multiply
            );
        let args = children
            .into_iter()
            .map(|arg| {
                let sql = self.render(arg, params)?;
                if decimal_arithmetic
                    && arg
                        .get_type(self.schema)
                        .map_err(|_| Reason::UnknownLineage)?
                        == DataType::Int64
                {
                    Ok(format!("CAST({sql} AS DECIMAL(19,0))"))
                } else {
                    Ok(sql)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let sql = match (detail.operation, args.as_slice()) {
            (Operation::Not, [arg]) => format!("(NOT {arg})"),
            (Operation::IsNull, [arg]) => format!("({arg} IS NULL)"),
            (Operation::IsNotNull, [arg]) => format!("({arg} IS NOT NULL)"),
            (Operation::Upper, [arg]) => format!("UPPER({arg})"),
            (Operation::Lower, [arg]) => format!("LOWER({arg})"),
            (Operation::Coalesce, _) => format!("COALESCE({})", args.join(", ")),
            (Operation::ClosingDay, [day, keys @ ..]) => {
                format!("MAX({day}) OVER (PARTITION BY {})", keys.join(", "))
            }
            (
                Operation::Rank {
                    dense,
                    ascending,
                    nulls_first,
                },
                [partition @ .., value],
            ) => {
                let function = if dense { "DENSE_RANK" } else { "RANK" };
                let partition = match partition {
                    [] => String::new(),
                    [key] => format!("PARTITION BY {key} "),
                    _ => return Err(Reason::UnknownOperator),
                };
                let direction = if ascending { "ASC" } else { "DESC" };
                let nulls = if nulls_first { "FIRST" } else { "LAST" };
                format!("{function}() OVER ({partition}ORDER BY {value} {direction} NULLS {nulls})")
            }
            (Operation::RunningSum(unit), [value, day]) => format!(
                "SUM({value}) OVER (PARTITION BY DATE_TRUNC({day}, '{}') ORDER BY {day} ASC ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW)",
                unit.unit()
            ),
            (Operation::DaysBefore(days), [arg]) => {
                format!("CAST(DATE_SUB({arg}, INTERVAL {days} DAY) AS DATE)")
            }
            (Operation::PeriodShift(unit), [arg]) => {
                format!(
                    "CAST(DATE_SUB({arg}, INTERVAL 1 {}) AS DATE)",
                    unit.unit().to_ascii_uppercase()
                )
            }
            (Operation::DateTrunc(grain), [arg]) => {
                let result = sql_type(
                    &expr
                        .get_type(self.schema)
                        .map_err(|_| Reason::UnknownLineage)?,
                )?;
                format!("CAST(DATE_TRUNC({arg}, '{}') AS {result})", grain.unit())
            }
            (Operation::BusinessDate, [arg]) => {
                let Some(DataType::Timestamp(_, Some(zone))) = detail.intermediate else {
                    return Err(Reason::UnknownOperator);
                };
                if zone.as_ref() == "UTC" {
                    format!("CAST({arg} AS DATE)")
                } else {
                    params.push(ScalarValue::Utf8(Some(zone.to_string())));
                    format!("CAST(CONVERT_TZ({arg}, '+00:00', ?) AS DATE)")
                }
            }
            (Operation::Case, [condition, value]) => {
                format!("CASE WHEN {condition} THEN {value} END")
            }
            (Operation::Case, [branches @ .., fallback]) if branches.len() % 2 == 0 => {
                let mut sql = "CASE".to_owned();
                for [condition, value] in branches.as_chunks::<2>().0 {
                    sql.push_str(&format!(" WHEN {condition} THEN {value}"));
                }
                format!("{sql} ELSE {fallback} END")
            }
            (Operation::Round, [arg]) => {
                let Expr::Cast(cast) = expr else {
                    return Err(Reason::UnknownOperator);
                };
                let DataType::Decimal128(_, scale) = cast.field.data_type() else {
                    return Err(Reason::UnknownOperator);
                };
                let result = sql_type(cast.field.data_type())?;
                format!("CAST(ROUND({arg}, {scale}) AS {result})")
            }
            (Operation::Ratio, [left, right]) => {
                let result = sql_type(
                    &expr
                        .get_type(self.schema)
                        .map_err(|_| Reason::UnknownLineage)?,
                )?;
                let numerator = match (expr, detail.intermediate) {
                    (Expr::Cast(_), _) => result.clone(),
                    (Expr::ScalarFunction(_), Some(DataType::Decimal256(_, scale))) => {
                        format!("DECIMAL(44,{})", scale.max(6))
                    }
                    _ => return Err(Reason::UnknownOperator),
                };
                format!("CAST((CAST({left} AS {numerator}) / NULLIF({right}, 0)) AS {result})")
            }
            (Operation::Predicate(operator), [left, right]) => {
                let symbol = match operator {
                    Operator::Eq => "=",
                    Operator::NotEq => "<>",
                    Operator::Gt => ">",
                    Operator::GtEq => ">=",
                    Operator::Lt => "<",
                    Operator::LtEq => "<=",
                    Operator::And => "AND",
                    Operator::Or => "OR",
                    _ => return Err(Reason::UnknownOperator),
                };
                format!("({left} {symbol} {right})")
            }
            (operation, [left, right]) => {
                let symbol = match operation {
                    Operation::Add => "+",
                    Operation::Subtract => "-",
                    Operation::Multiply => "*",
                    Operation::IntegerDivision => "DIV",
                    Operation::Remainder => "%",
                    _ => return Err(Reason::UnknownOperator),
                };
                if let Expr::Cast(cast) = expr {
                    let result = sql_type(cast.field.data_type())?;
                    format!("CAST(({left} {symbol} {right}) AS {result})")
                } else if matches!(operation, Operation::IntegerDivision | Operation::Remainder) {
                    format!(
                        "CAST(ARRAY_MAP((lhs, rhs) -> IF(ASSERT_TRUE(lhs IS NULL OR rhs IS NULL OR rhs <> 0, 'metric divide by zero'), CAST(lhs AS LARGEINT) {symbol} CAST(rhs AS LARGEINT), NULL), ARRAY({left}), ARRAY({right}))[1] AS BIGINT)"
                    )
                } else {
                    format!(
                        "CAST((CAST({left} AS LARGEINT) {symbol} CAST({right} AS LARGEINT)) AS BIGINT)"
                    )
                }
            }
            _ => return Err(Reason::UnknownOperator),
        };
        Ok((sql, detail.operation))
    }
}
