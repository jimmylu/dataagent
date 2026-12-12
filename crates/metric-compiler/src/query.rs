//! 消费查询绑定：AST白名单、公开作用域、MEASURE形状校验和展开。
//! 计划由结构化绑定结果构建，不做SQL字符串替换。

use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

use datafusion::logical_expr::Expr;
use datafusion::sql::sqlparser::ast::{
    Expr as AstExpr, Function, FunctionArg, FunctionArgExpr, FunctionArguments, GroupByExpr, Ident,
    LimitClause, OrderByKind, Select, SelectItem, SetExpr, Statement, TableFactor, Value,
};

use crate::definition::BoundDefinition;
use crate::sql::{self, ScalarType, Scope, fold, single_ident};
use crate::{CompileError, ErrorCode, Stage};

const MAX_LIMIT: usize = 10_000;
const QUERY_PATH: &str = "/query";

/// SELECT输出项：维度或度量在定义中的位置，以及输出名称。
pub(crate) enum Output {
    Dimension { dimension: usize, name: String },
    Measure { measure: usize, name: String },
}

pub(crate) struct Order {
    pub name: String,
    pub ascending: bool,
    pub nulls_first: bool,
}

pub(crate) struct BoundQuery {
    pub outputs: Vec<Output>,
    /// 分组维度，按SELECT中首次出现顺序。
    pub group: Vec<usize>,
    /// 公开维度上的消费过滤，聚合之前生效。
    pub filter: Option<Expr>,
    pub order_by: Vec<Order>,
    pub limit: Option<usize>,
}

fn error(code: ErrorCode, message: impl Into<String>) -> CompileError {
    CompileError::new(code, Stage::QueryBind, QUERY_PATH, message)
}

fn unsupported(message: &str) -> CompileError {
    error(
        ErrorCode::UnsupportedSyntax,
        format!("不支持的语法: {message}"),
    )
}

fn internal(message: &str) -> CompileError {
    CompileError::new(
        ErrorCode::InternalError,
        Stage::Internal,
        QUERY_PATH,
        message,
    )
}

fn is_measure(function: &Function) -> bool {
    single_ident(&function.name).is_some_and(|ident| fold(ident) == "measure")
}

/// MEASURE参数只能是度量名，或带一个关系限定名的度量名。
fn is_measure_argument(expr: &AstExpr) -> bool {
    match expr {
        AstExpr::Identifier(_) => true,
        AstExpr::CompoundIdentifier(parts) => parts.len() == 2,
        _ => false,
    }
}

/// MEASURE必须恰好带一个标识符参数，且没有DISTINCT、FILTER、OVER等修饰。
fn well_formed_measure(function: &Function) -> bool {
    let single_argument = match &function.args {
        FunctionArguments::List(list) => {
            list.duplicate_treatment.is_none()
                && list.clauses.is_empty()
                && matches!(
                    list.args.as_slice(),
                    [FunctionArg::Unnamed(FunctionArgExpr::Expr(argument))]
                        if is_measure_argument(argument)
                )
        }
        _ => false,
    };
    single_argument
        && !function.uses_odbc_syntax
        && matches!(function.parameters, FunctionArguments::None)
        && function.filter.is_none()
        && function.null_treatment.is_none()
        && function.over.is_none()
        && function.within_group.is_empty()
}

fn is_reference(expr: &AstExpr) -> bool {
    matches!(
        expr,
        AstExpr::Identifier(_) | AstExpr::CompoundIdentifier(_)
    )
}

fn projection_expr(item: &SelectItem) -> Option<&AstExpr> {
    match item {
        SelectItem::UnnamedExpr(expr) | SelectItem::ExprWithAlias { expr, .. } => Some(expr),
        _ => None,
    }
}

/// 先于通用白名单识别非法MEASURE：参数、位置和修饰符。
fn check_measures(
    query: &datafusion::sql::sqlparser::ast::Query,
    select: &Select,
) -> Result<(), CompileError> {
    let mut total = 0usize;
    let mut malformed = false;
    let _ = sql::for_each_expression(query, |expr| {
        if let AstExpr::Function(function) = expr
            && is_measure(function)
        {
            total += 1;
            malformed |= !well_formed_measure(function);
        }
        ControlFlow::Continue(())
    });
    let projected = select
        .projection
        .iter()
        .filter_map(projection_expr)
        .filter(|expr| matches!(expr, AstExpr::Function(function) if is_measure(function)))
        .count();
    // 仅被括号包裹的MEASURE形状合规，由通用白名单按不支持的SELECT项拒绝。
    let wrapped = select
        .projection
        .iter()
        .filter_map(projection_expr)
        .filter(|expr| wrapped_measure(expr))
        .count();
    if malformed
        || total != projected + wrapped
        || (select.distinct.is_some() && projected + wrapped > 0)
    {
        return Err(error(
            ErrorCode::InvalidMeasure,
            "MEASURE只能作为SELECT项并带一个度量标识符参数",
        ));
    }
    Ok(())
}

/// 仅被括号包裹的MEASURE函数。
fn wrapped_measure(expr: &AstExpr) -> bool {
    let mut current = expr;
    let mut nested = false;
    while let AstExpr::Nested(inner) = current {
        nested = true;
        current = inner.as_ref();
    }
    nested && matches!(current, AstExpr::Function(function) if is_measure(function))
}

/// 通用AST白名单；返回LIMIT。
fn check_shape(
    query: &datafusion::sql::sqlparser::ast::Query,
    select: &Select,
) -> Result<Option<usize>, CompileError> {
    if query.with.is_some()
        || query.fetch.is_some()
        || !query.locks.is_empty()
        || query.for_clause.is_some()
        || query.settings.is_some()
        || query.format_clause.is_some()
        || !query.pipe_operators.is_empty()
    {
        return Err(unsupported("CTE、FETCH、锁或管道操作"));
    }
    if select.distinct.is_some() {
        return Err(unsupported("SELECT DISTINCT"));
    }
    if !select.optimizer_hints.is_empty()
        || select.select_modifiers.is_some()
        || select.top.is_some()
        || select.exclude.is_some()
        || select.into.is_some()
        || !select.lateral_views.is_empty()
        || select.prewhere.is_some()
        || !select.connect_by.is_empty()
        || !select.cluster_by.is_empty()
        || !select.distribute_by.is_empty()
        || !select.sort_by.is_empty()
        || select.having.is_some()
        || !select.named_window.is_empty()
        || select.qualify.is_some()
        || select.value_table_mode.is_some()
    {
        return Err(unsupported("HAVING、WINDOW、QUALIFY等子句"));
    }
    let [from] = select.from.as_slice() else {
        return Err(unsupported("FROM必须恰好是一个关系"));
    };
    if !from.joins.is_empty() {
        return Err(unsupported("JOIN"));
    }
    match &from.relation {
        TableFactor::Table {
            name,
            alias,
            args,
            with_hints,
            version,
            with_ordinality,
            partitions,
            json_path,
            sample,
            index_hints,
        } => {
            let alias_ok = alias
                .as_ref()
                .is_none_or(|alias| alias.columns.is_empty() && alias.at.is_none());
            if single_ident(name).is_none()
                || !alias_ok
                || args.is_some()
                || !with_hints.is_empty()
                || version.is_some()
                || *with_ordinality
                || !partitions.is_empty()
                || json_path.is_some()
                || sample.is_some()
                || !index_hints.is_empty()
            {
                return Err(unsupported("FROM关系"));
            }
        }
        _ => return Err(unsupported("FROM子查询或表函数")),
    }
    for item in &select.projection {
        let supported = projection_expr(item).is_some_and(|expr| {
            is_reference(expr)
                || matches!(expr, AstExpr::Function(function) if is_measure(function))
        });
        if !supported {
            return Err(unsupported("SELECT项"));
        }
    }
    match &select.group_by {
        GroupByExpr::Expressions(exprs, modifiers) if modifiers.is_empty() => {
            if !exprs.iter().all(is_reference) {
                return Err(unsupported("GROUP BY表达式"));
            }
        }
        _ => return Err(unsupported("GROUP BY ALL或分组修饰符")),
    }
    if let Some(order_by) = &query.order_by {
        let OrderByKind::Expressions(items) = &order_by.kind else {
            return Err(unsupported("ORDER BY ALL"));
        };
        if order_by.interpolate.is_some()
            || !items
                .iter()
                .all(|item| matches!(item.expr, AstExpr::Identifier(_)) && item.with_fill.is_none())
        {
            return Err(unsupported("ORDER BY表达式"));
        }
    }
    match &query.limit_clause {
        None => Ok(None),
        Some(LimitClause::LimitOffset {
            limit: Some(AstExpr::Value(value)),
            offset: None,
            limit_by,
        }) if limit_by.is_empty() => match &value.value {
            Value::Number(text, _) => match text.parse::<usize>() {
                Ok(limit) if limit <= MAX_LIMIT => Ok(Some(limit)),
                Ok(limit) => Err(CompileError::new(
                    ErrorCode::ResourceLimit,
                    Stage::Request,
                    QUERY_PATH,
                    format!("LIMIT {limit}超过上限{MAX_LIMIT}"),
                )),
                Err(_) => Err(unsupported("LIMIT必须是非负整数字面量")),
            },
            _ => Err(unsupported("LIMIT必须是非负整数字面量")),
        },
        Some(_) => Err(unsupported("OFFSET或非字面量LIMIT")),
    }
}

/// 列引用的限定名和名称。
fn reference_parts(expr: &AstExpr) -> Option<(Option<&Ident>, &Ident)> {
    match expr {
        AstExpr::Identifier(ident) => Some((None, ident)),
        AstExpr::CompoundIdentifier(parts) => match parts.as_slice() {
            [qualifier, ident] => Some((Some(qualifier), ident)),
            _ => None,
        },
        _ => None,
    }
}

/// 绑定一条消费查询。
pub(crate) fn bind(definition: &BoundDefinition, text: &str) -> Result<BoundQuery, CompileError> {
    let statements = sql::parse_statements(text, Stage::QueryParse, QUERY_PATH)?;
    let [Statement::Query(query)] = statements.as_slice() else {
        return Err(unsupported("只接受恰好一条SELECT语句"));
    };
    let SetExpr::Select(select) = query.body.as_ref() else {
        return Err(unsupported("集合操作、VALUES或嵌套查询"));
    };
    check_measures(query, select)?;
    let limit = check_shape(query, select)?;

    let from_name = match select.from.first().map(|from| &from.relation) {
        Some(TableFactor::Table { name, alias, .. }) => {
            let relation = single_ident(name).map(fold).unwrap_or_default();
            if relation != definition.name {
                return Err(error(
                    ErrorCode::UnknownRelation,
                    format!("关系{relation}不是当前定义"),
                ));
            }
            match alias {
                Some(alias) => fold(&alias.name),
                None => definition.name.clone(),
            }
        }
        _ => return Err(internal("FROM形状已通过检查但无法绑定")),
    };

    let columns: BTreeMap<String, (Expr, ScalarType)> = definition
        .dimensions
        .iter()
        .map(|dimension| {
            (
                dimension.name.clone(),
                (dimension.expr.clone(), dimension.data_type),
            )
        })
        .collect();
    let measure_names: BTreeSet<String> = definition
        .measures
        .iter()
        .map(|measure| measure.name.clone())
        .collect();
    let scope = Scope {
        columns: &columns,
        measures: &measure_names,
        qualifier: Some(from_name.as_str()),
        stage: Stage::QueryBind,
        type_stage: Stage::Plan,
        path: QUERY_PATH,
    };

    let dimension_index = |name: &str| {
        definition
            .dimensions
            .iter()
            .position(|dimension| dimension.name == name)
    };
    // 解析公开维度引用；度量名称和隐藏源列分别报错。
    let public_dimension = |expr: &AstExpr| -> Result<usize, CompileError> {
        match scope.resolve(expr)? {
            sql::Resolved::Column(..) => {}
            sql::Resolved::Measure => {
                return Err(scope.invalid_measure("度量只能通过MEASURE()引用"));
            }
        }
        let (_, ident) = reference_parts(expr).ok_or_else(|| internal("引用形状已通过检查"))?;
        dimension_index(&fold(ident)).ok_or_else(|| internal("公开维度已解析但缺少索引"))
    };

    let mut outputs = Vec::new();
    let mut output_names = BTreeSet::new();
    let mut group = Vec::new();
    for item in &select.projection {
        let (expr, alias) = match item {
            SelectItem::UnnamedExpr(expr) => (expr, None),
            SelectItem::ExprWithAlias { expr, alias } => (expr, Some(fold(alias))),
            _ => return Err(internal("SELECT项形状已通过检查但无法绑定")),
        };
        let output = match expr {
            AstExpr::Function(function) => {
                let Some((qualifier, ident)) = function_argument(function) else {
                    return Err(internal("MEASURE参数形状已通过检查但无法绑定"));
                };
                if qualifier.is_some_and(|qualifier| fold(qualifier) != from_name) {
                    return Err(scope.invalid_measure("MEASURE参数的限定名不在当前作用域"));
                }
                let measure = definition
                    .measures
                    .iter()
                    .position(|measure| measure.name == fold(ident))
                    .ok_or_else(|| scope.invalid_measure("MEASURE参数不是已定义的度量"))?;
                let Some(name) = alias else {
                    return Err(error(
                        ErrorCode::InvalidQuery,
                        "MEASURE输出必须显式指定别名",
                    ));
                };
                Output::Measure { measure, name }
            }
            _ => {
                let dimension = public_dimension(expr)?;
                let name = alias.unwrap_or_else(|| definition.dimensions[dimension].name.clone());
                if !group.contains(&dimension) {
                    group.push(dimension);
                }
                Output::Dimension { dimension, name }
            }
        };
        let name = match &output {
            Output::Dimension { name, .. } | Output::Measure { name, .. } => name.clone(),
        };
        if !output_names.insert(name.clone()) {
            return Err(error(
                ErrorCode::InvalidQuery,
                format!("输出名称{name}重复"),
            ));
        }
        outputs.push(output);
    }

    let filter = select
        .selection
        .as_ref()
        .map(|predicate| sql::bind_predicate(predicate, &scope))
        .transpose()?;

    let mut grouped = BTreeSet::new();
    if let GroupByExpr::Expressions(items, _) = &select.group_by {
        for item in items {
            let dimension = public_dimension(item)?;
            grouped.insert(dimension);
        }
    }
    let selected: BTreeSet<usize> = group.iter().copied().collect();
    if grouped != selected {
        return Err(error(
            ErrorCode::InvalidQuery,
            "SELECT与GROUP BY的维度必须完全一致",
        ));
    }
    if !outputs
        .iter()
        .any(|output| matches!(output, Output::Measure { .. }))
    {
        return Err(error(ErrorCode::InvalidQuery, "至少选择一个MEASURE"));
    }

    let mut order_by = Vec::new();
    if let Some(order) = &query.order_by
        && let OrderByKind::Expressions(items) = &order.kind
    {
        for item in items {
            let AstExpr::Identifier(ident) = &item.expr else {
                return Err(internal("ORDER BY形状已通过检查但无法绑定"));
            };
            let name = fold(ident);
            if !output_names.contains(&name) {
                return Err(error(
                    ErrorCode::InvalidQuery,
                    format!("ORDER BY只能引用输出名称，{name}不是输出"),
                ));
            }
            let ascending = item.options.asc.unwrap_or(true);
            order_by.push(Order {
                name,
                ascending,
                nulls_first: item.options.nulls_first.unwrap_or(!ascending),
            });
        }
    }

    Ok(BoundQuery {
        outputs,
        group,
        filter,
        order_by,
        limit,
    })
}

/// 取出已校验MEASURE函数的唯一标识符参数。
fn function_argument(function: &Function) -> Option<(Option<&Ident>, &Ident)> {
    let FunctionArguments::List(list) = &function.args else {
        return None;
    };
    match list.args.as_slice() {
        [FunctionArg::Unnamed(FunctionArgExpr::Expr(expr))] => reference_parts(expr),
        _ => None,
    }
}
