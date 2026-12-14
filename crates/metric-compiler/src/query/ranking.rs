use datafusion::functions_window::rank::{dense_rank_udwf, rank_udwf};
use datafusion::logical_expr::{WindowFrame, expr::WindowFunction};
use datafusion::sql::sqlparser::ast::{BinaryOperator, OrderByExpr, WindowSpec, WindowType};

use super::{
    AstExpr, CompileError, ErrorCode, Expr, Function, FunctionArguments, MAX_LIMIT, MeasureMode,
    Order, Output, Value, error, fold, is_measure, is_reference, single_ident, unsupported,
};
use crate::{exact_column, group_name};

#[derive(Clone, Copy)]
pub(crate) struct Ranking {
    dense: bool,
    partition: Option<usize>,
    ascending: bool,
    nulls_first: bool,
}

impl Ranking {
    pub(crate) fn window(self, value: Expr) -> Expr {
        let function = if self.dense {
            dense_rank_udwf()
        } else {
            rank_udwf()
        };
        let mut window = WindowFunction::new(function, vec![]);
        if let Some(index) = self.partition {
            window.params.partition_by = vec![exact_column(group_name(index))];
        }
        window.params.order_by = vec![value.sort(self.ascending, self.nulls_first)];
        window.params.window_frame = WindowFrame::new(Some(false));
        Expr::WindowFunction(Box::new(window))
    }
}

fn invalid() -> CompileError {
    error(
        ErrorCode::InvalidQuery,
        "排名需要分组、可选的分区维度、一个 MEASURE 排序键及可选的 QUALIFY 排名别名 <= N",
    )
}

pub(super) fn is_rank(function: &Function) -> bool {
    single_ident(&function.name)
        .is_some_and(|name| matches!(fold(name).as_str(), "rank" | "dense_rank"))
}

pub(super) fn ordering(function: &Function) -> Option<(&Function, &WindowSpec, &OrderByExpr)> {
    let WindowType::WindowSpec(window) = function.over.as_ref()? else {
        return None;
    };
    let key = window.order_by.first()?;
    let AstExpr::Function(metric) = &key.expr else {
        return None;
    };
    is_measure(metric).then_some((metric, window, key))
}

pub(super) fn bind(
    function: &Function,
    dimension: impl FnOnce(&AstExpr) -> Result<usize, CompileError>,
) -> Result<(&Function, Ranking), CompileError> {
    let (metric, window, key) = ordering(function).ok_or_else(invalid)?;
    if window.order_by.len() != 1
        || key.with_fill.is_some()
        || function.uses_odbc_syntax
        || !matches!(function.parameters, FunctionArguments::None)
        || !matches!(&function.args, FunctionArguments::List(list)
            if list.args.is_empty() && list.clauses.is_empty() && list.duplicate_treatment.is_none())
        || function.filter.is_some()
        || function.null_treatment.is_some()
        || !function.within_group.is_empty()
        || window.window_name.is_some()
        || window.window_frame.is_some()
        || window.partition_by.len() > 1
        || !window.partition_by.iter().all(is_reference)
    {
        return Err(invalid());
    }
    let options = &key.options;
    let ascending = options.asc.unwrap_or(true);
    let ranking = Ranking {
        dense: single_ident(&function.name).is_some_and(|name| fold(name) == "dense_rank"),
        partition: window.partition_by.first().map(dimension).transpose()?,
        ascending,
        nulls_first: options.nulls_first.unwrap_or(!ascending),
    };
    Ok((metric, ranking))
}

pub(super) fn finish(
    outputs: &[Output],
    groups: &[usize],
    qualify: Option<&AstExpr>,
    order: &mut Vec<Order>,
) -> Result<Option<i64>, CompileError> {
    let mut ranks = outputs.iter().filter_map(|output| match output {
        Output::Measure {
            name,
            mode: MeasureMode::Rank(ranking),
            ..
        } => Some((name, ranking)),
        _ => None,
    });
    let Some((name, ranking)) = ranks.next() else {
        return if qualify.is_some() {
            Err(unsupported("QUALIFY 仅用于排名"))
        } else {
            Ok(None)
        };
    };
    if groups.is_empty()
        || ranks.next().is_some()
        || ranking.partition.is_some_and(|key| !groups.contains(&key))
        || outputs.iter().any(|output| {
            matches!(output, Output::Measure { mode, .. }
                if !matches!(mode, MeasureMode::Plain | MeasureMode::Rank(_)))
        })
    {
        return Err(invalid());
    }
    let default_order = order.is_empty();
    let mut append = |key: &str| {
        if !order.iter().any(|item| item.name == key) {
            order.push(Order {
                name: key.into(),
                ascending: true,
                nulls_first: false,
            });
        }
    };
    let dimension_name = |index| {
        outputs.iter().find_map(|output| match output {
            Output::Dimension { dimension, name } if *dimension == index => Some(name.as_str()),
            _ => None,
        })
    };
    if default_order {
        if let Some(partition) = ranking.partition.and_then(dimension_name) {
            append(partition);
        }
        append(name);
    }
    for key in groups.iter().copied().filter_map(dimension_name) {
        append(key);
    }
    let Some(predicate) = qualify else {
        return Ok(None);
    };
    if let AstExpr::BinaryOp {
        left,
        op: BinaryOperator::LtEq,
        right,
    } = predicate
        && let AstExpr::Identifier(alias) = left.as_ref()
        && fold(alias) == *name
        && let AstExpr::Value(value) = right.as_ref()
        && let Value::Number(text, false) = &value.value
        && let Ok(limit) = text.parse::<usize>()
        && (1..=MAX_LIMIT).contains(&limit)
    {
        return Ok(Some(limit as i64));
    }
    Err(invalid())
}
