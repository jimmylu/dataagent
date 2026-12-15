use datafusion::common::{Column, JoinType, NullEquality};
use datafusion::logical_expr::{Expr, LogicalPlanBuilder};
use datafusion::prelude::DataFrame;

use super::{Aggregates, exact_column, group_name, groups};
use crate::definition::{self, BoundDefinition};
use crate::query::{BoundQuery, FixedKind, MeasureMode, Output};
use crate::sql::ScalarType;
use crate::sql_source::SourcePlan;
use crate::{CompileError, ErrorCode, Stage};

fn invalid() -> CompileError {
    CompileError::new(
        ErrorCode::InvalidQuery,
        Stage::QueryBind,
        "/query",
        "固定粒度需要单表且不支持 HAVING，SHARE 仅接受 Decimal SUM",
    )
}

pub(super) fn build(
    mut frame: DataFrame,
    definition: &BoundDefinition,
    query: &BoundQuery,
    key: usize,
    tables: &mut Vec<usize>,
    detail: &mut Aggregates,
) -> Result<DataFrame, CompileError> {
    let SourcePlan::Table(table) = definition.input.plan else {
        return Err(invalid());
    };
    if query.having.is_some() {
        return Err(invalid());
    }
    if let Some(predicate) = &query.filter {
        frame = frame
            .filter(predicate.clone())
            .map_err(CompileError::planner)?;
    }
    let mut fixed = Aggregates::new("FIXED_AGG");
    let mut outputs = Vec::with_capacity(query.outputs.len());
    for output in &query.outputs {
        let (expr, name) = match output {
            Output::Dimension { dimension, name } => (exact_column(group_name(*dimension)), name),
            Output::Measure {
                measure,
                name,
                mode,
            } => {
                let value = &definition.measures[*measure].value;
                let expr = match mode {
                    MeasureMode::Plain => detail.project(value.expr.clone())?,
                    MeasureMode::Fixed {
                        kind: FixedKind::Value,
                        ..
                    } => fixed.project(value.expr.clone())?,
                    MeasureMode::Fixed {
                        kind: FixedKind::Share,
                        ..
                    } => {
                        let (ScalarType::Decimal(_, scale), Expr::Cast(total)) =
                            (value.data_type, &value.expr)
                        else {
                            return Err(invalid());
                        };
                        if !matches!(total.expr.as_ref(), Expr::AggregateFunction(function) if function.func.name() == "sum")
                        {
                            return Err(invalid());
                        }
                        definition::share(
                            detail.project(value.expr.clone())?,
                            fixed.project(value.expr.clone())?,
                            scale,
                        )
                    }
                    _ => return Err(invalid()),
                };
                (expr, name)
            }
        };
        outputs.push(expr.alias(name));
    }
    let fine = frame
        .clone()
        .aggregate(
            groups(definition, query),
            std::mem::take(&mut detail.expressions),
        )
        .map_err(CompileError::planner)?;
    let dimension = definition.dimensions[key]
        .value
        .expr
        .clone()
        .alias("FIXED_KEY");
    let coarse = frame
        .aggregate(vec![dimension], fixed.expressions)
        .map_err(CompileError::planner)?;
    detail.results.extend(fixed.results);
    tables.push(table);
    let (state, plan) = fine.into_parts();
    let keys = (
        vec![Column::new_unqualified(group_name(key))],
        vec![Column::new_unqualified("FIXED_KEY")],
    );
    let joined = LogicalPlanBuilder::from(plan)
        .join_detailed(
            coarse.into_unoptimized_plan(),
            JoinType::Inner,
            keys,
            None,
            NullEquality::NullEqualsNull,
        )
        .and_then(|builder| builder.project(outputs))
        .and_then(|builder| builder.build())
        .map_err(CompileError::planner)?;
    Ok(DataFrame::new(state, joined))
}
