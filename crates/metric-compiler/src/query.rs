//! 消费查询绑定：AST白名单、公开作用域、MEASURE形状校验和展开。
//! 计划由结构化绑定结果构建，不做SQL字符串替换。

use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

use datafusion::logical_expr::Expr;
use datafusion::sql::sqlparser::ast::{
    Expr as AstExpr, Function, FunctionArg, FunctionArgExpr, FunctionArguments, GroupByExpr, Ident,
    LimitClause, OrderByKind, Query, Select, SelectItem, SetExpr, Statement, TableFactor, Value,
};

use crate::definition::{BoundDefinition, ExpansionBudget};
use crate::sql::grain::TimeGrain;
use crate::sql::{self, BoundColumn, Relation, Scope, fold, single_ident};
use crate::{CompileError, ErrorCode, Stage};

mod analysis;
mod ranking;

pub(crate) use analysis::{Analysis, Comparison, Periods, RollingWindow};
pub(crate) use ranking::Ranking;

const MAX_LIMIT: usize = 10_000;
const QUERY_PATH: &str = "/query";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FixedKind {
    Value,
    Share,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClosingKey {
    pub entity: usize,
    pub day: usize,
}

#[derive(Clone, Copy)]
pub(crate) enum MeasureMode {
    Plain,
    Compare(Comparison),
    ToDate(TimeGrain),
    Rolling(RollingWindow),
    Rank(Ranking),
    Fixed { dimension: usize, kind: FixedKind },
    Closing(ClosingKey),
}

/// SELECT输出项：维度或度量在定义中的位置，以及输出名称。
pub(crate) enum Output {
    Dimension {
        dimension: usize,
        name: String,
    },
    Measure {
        measure: usize,
        name: String,
        mode: MeasureMode,
    },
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
    pub having: Option<Expr>,
    pub analysis: Analysis,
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

fn fixed_kind(function: &Function) -> Option<FixedKind> {
    match fold(single_ident(&function.name)?).as_str() {
        "fixed" => Some(FixedKind::Value),
        "share" => Some(FixedKind::Share),
        _ => None,
    }
}

fn is_measure_call(function: &Function) -> bool {
    measure_mode(function).is_some() || fixed_kind(function).is_some() || is_closing(function)
}

fn is_closing(function: &Function) -> bool {
    single_ident(&function.name).is_some_and(|name| fold(name) == "closing_sum")
}

fn measure_mode(function: &Function) -> Option<MeasureMode> {
    Some(match fold(single_ident(&function.name)?).as_str() {
        "measure" => MeasureMode::Plain,
        "previous_period" => MeasureMode::Compare(Comparison::Previous),
        "year_ago" => MeasureMode::Compare(Comparison::YearAgo),
        "pop_growth" => MeasureMode::Compare(Comparison::PeriodGrowth),
        "yoy_growth" => MeasureMode::Compare(Comparison::YearGrowth),
        "mtd" => MeasureMode::ToDate(TimeGrain::Month),
        "ytd" => MeasureMode::ToDate(TimeGrain::Year),
        "rolling_7d" => MeasureMode::Rolling(RollingWindow::SevenDays),
        "rolling_30d" => MeasureMode::Rolling(RollingWindow::ThirtyDays),
        _ => return None,
    })
}

/// MEASURE参数只能是度量名，或带一个关系限定名的度量名。
fn is_measure_argument(expr: &AstExpr) -> bool {
    match expr {
        AstExpr::Identifier(_) => true,
        AstExpr::CompoundIdentifier(parts) => parts.len() == 2,
        _ => false,
    }
}

enum MeasureKeys<'query> {
    None,
    Fixed(FixedKind, &'query AstExpr),
    Closing(&'query AstExpr, &'query AstExpr),
}

fn measure_arguments(function: &Function) -> Option<(&AstExpr, MeasureKeys<'_>)> {
    let FunctionArguments::List(list) = &function.args else {
        return None;
    };
    if !sql::is_plain_function(function)
        || list.duplicate_treatment.is_some()
        || !list.clauses.is_empty()
    {
        return None;
    }
    let [
        FunctionArg::Unnamed(FunctionArgExpr::Expr(metric)),
        rest @ ..,
    ] = list.args.as_slice()
    else {
        return None;
    };
    if !is_measure_argument(metric) {
        return None;
    }
    let keys = match rest {
        [] if measure_mode(function).is_some() => MeasureKeys::None,
        [FunctionArg::Unnamed(FunctionArgExpr::Expr(key))] if is_measure_argument(key) => {
            MeasureKeys::Fixed(fixed_kind(function)?, key)
        }
        [
            FunctionArg::Unnamed(FunctionArgExpr::Expr(entity)),
            FunctionArg::Unnamed(FunctionArgExpr::Expr(day)),
        ] if is_closing(function) && is_measure_argument(entity) && is_measure_argument(day) => {
            MeasureKeys::Closing(entity, day)
        }
        _ => return None,
    };
    Some((metric, keys))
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
            && is_measure_call(function)
        {
            total += 1;
            malformed |= measure_arguments(function).is_none();
        }
        ControlFlow::Continue(())
    });
    let mut projected = 0;
    for expr in select.projection.iter().filter_map(projection_expr) {
        if let AstExpr::Function(function) = expr
            && (is_measure_call(function)
                || (ranking::is_rank(function) && ranking::ordering(function).is_some()))
        {
            projected += 1;
        }
    }
    // 仅被括号包裹的MEASURE形状合规，由通用白名单按不支持的SELECT项拒绝。
    let wrapped = select
        .projection
        .iter()
        .filter_map(projection_expr)
        .filter(|expr| wrapped_measure(expr))
        .count();
    let mut having = 0;
    if let Some(predicate) = &select.having {
        let _ = sql::for_each_expression(predicate, |expr| {
            if matches!(expr, AstExpr::Function(function) if is_measure(function)) {
                having += 1;
            }
            ControlFlow::Continue(())
        });
    }
    if malformed
        || total != projected + wrapped + having
        || (select.distinct.is_some() && total > 0)
    {
        return Err(error(
            ErrorCode::InvalidMeasure,
            "度量函数的位置、标识符参数或修饰符不合法",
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
    if let Some(clause) = sql::unsupported_clause(query, select) {
        return Err(unsupported(clause));
    }
    let [from] = select.from.as_slice() else {
        return Err(unsupported("FROM必须恰好是一个关系"));
    };
    if !from.joins.is_empty() {
        return Err(unsupported("JOIN"));
    }
    if sql::plain_table(&from.relation).is_none_or(|(name, _)| single_ident(name).is_none()) {
        return Err(unsupported("FROM关系"));
    }
    for item in &select.projection {
        let supported = projection_expr(item).is_some_and(|expr| {
            is_reference(expr)
                || matches!(expr, AstExpr::Function(function)
                    if is_measure_call(function) || ranking::is_rank(function))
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

struct Consumption<'sql> {
    query: &'sql Query,
    select: &'sql Select,
    model: String,
    alias: Option<String>,
    limit: Option<usize>,
}

fn consumption(statements: &[Statement]) -> Result<Consumption<'_>, CompileError> {
    let [Statement::Query(query)] = statements else {
        return Err(unsupported("只接受恰好一条SELECT语句"));
    };
    let SetExpr::Select(select) = query.body.as_ref() else {
        return Err(unsupported("集合操作、VALUES或嵌套查询"));
    };
    check_measures(query, select)?;
    let limit = check_shape(query, select)?;

    let Some(TableFactor::Table { name, alias, .. }) =
        select.from.first().map(|from| &from.relation)
    else {
        return Err(internal("FROM形状已通过检查但无法绑定"));
    };
    let model = single_ident(name)
        .map(fold)
        .ok_or_else(|| unsupported("FROM关系"))?;
    Ok(Consumption {
        query,
        select,
        model,
        alias: alias.as_ref().map(|item| fold(&item.name)),
        limit,
    })
}

pub fn query_model(text: &str) -> Result<String, CompileError> {
    let statements = sql::parse_statements(text, Stage::QueryParse, QUERY_PATH)?;
    Ok(consumption(&statements)?.model)
}

pub fn catalog_query(text: &str) -> Result<(Vec<String>, String), CompileError> {
    let mut statements = sql::parse_statements(text, Stage::QueryParse, QUERY_PATH)?;
    let [Statement::Query(query)] = statements.as_mut_slice() else {
        return Err(unsupported("只接受一条 SELECT"));
    };
    let SetExpr::Select(select) = query.body.as_mut() else {
        return Err(unsupported("需要 SELECT 查询模型"));
    };
    let Some(TableFactor::Table { name, .. }) =
        select.from.first_mut().map(|from| &mut from.relation)
    else {
        return Err(unsupported("FROM 需要模型名"));
    };
    let parts = sql::table_parts(name)
        .filter(|parts| (1..=3).contains(&parts.len()))
        .ok_or_else(|| unsupported("模型名称需要一至三段"))?;
    for part in &parts {
        crate::definition::check_name(part, QUERY_PATH).map_err(|_| unsupported("非法模型名称"))?;
    }
    name.0.drain(..parts.len() - 1);
    let bound = consumption(&statements)?;
    if parts.len() == 1 {
        return Ok((parts, text.to_owned()));
    }
    let normalized = bound.query.to_string();
    if sql::parse_statements(&normalized, Stage::QueryParse, QUERY_PATH)? != statements {
        return Err(unsupported("无法无损解析限定名查询"));
    }
    Ok((parts, normalized))
}

#[test]
fn catalog_targets() -> Result<(), CompileError> {
    let text = "SELECT m.region FROM Prod.east.metrics AS m WHERE m.region = 'Prod.east.metrics' GROUP BY m.region";
    let (parts, sql) = catalog_query(text)?;
    assert_eq!(parts, ["prod", "east", "metrics"]);
    assert!(sql.contains("'Prod.east.metrics'"));
    assert!(sql.contains("m.region"));
    assert_eq!(query_model(&sql)?, "metrics");
    assert!(query_model(text).is_err());
    for invalid in [
        "SELECT region FROM a.b.c.d",
        "SELECT region FROM a.b JOIN c ON true",
        "SELECT region FROM a.b; SELECT region FROM c",
        "SELECT region FROM \"Prod\".east.metrics",
        "SELECT region FROM 'prod'.east.metrics",
    ] {
        assert!(catalog_query(invalid).is_err(), "{invalid}");
    }
    Ok(())
}

pub(crate) fn bind(definition: &BoundDefinition, text: &str) -> Result<BoundQuery, CompileError> {
    let statements = sql::parse_statements(text, Stage::QueryParse, QUERY_PATH)?;
    let Consumption {
        query,
        select,
        model,
        alias,
        limit,
    } = consumption(&statements)?;
    if model != definition.name {
        return Err(error(
            ErrorCode::UnknownRelation,
            format!("关系{model}不是当前定义"),
        ));
    }
    let from_name = alias.unwrap_or(model);

    let columns: BTreeMap<String, BoundColumn> = definition
        .dimensions
        .iter()
        .map(|dimension| (dimension.name.clone(), dimension.value.clone()))
        .collect();
    let measure_names: BTreeSet<String> = definition
        .measures
        .iter()
        .map(|measure| measure.name.clone())
        .collect();
    let scope = Scope {
        relations: &[Relation {
            qualifier: Some(&from_name),
            columns: &columns,
        }],
        measures: &measure_names,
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
    let mut expansion = ExpansionBudget::default();
    let mut resolve_measure = |function: &Function| {
        let (qualifier, ident) = measure_arguments(function)
            .and_then(|(metric, _)| reference_parts(metric))
            .ok_or_else(|| scope.invalid_measure("MEASURE需要一个度量标识符"))?;
        if qualifier.is_some_and(|qualifier| fold(qualifier) != from_name) {
            return Err(scope.invalid_measure("MEASURE参数的限定名不在当前作用域"));
        }
        let name = fold(ident);
        let index = definition
            .measures
            .iter()
            .position(|measure| measure.name == name)
            .ok_or_else(|| scope.invalid_measure("MEASURE参数不是已定义的度量"))?;
        expansion.charge(definition.measures[index].expansion, QUERY_PATH)?;
        if fixed_kind(function) == Some(FixedKind::Share) {
            expansion.charge(definition.measures[index].expansion, QUERY_PATH)?;
        }
        Ok(index)
    };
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
                let (measure, mode) = if ranking::is_rank(function) {
                    let (metric, ranking) = ranking::bind(function, public_dimension)?;
                    (resolve_measure(metric)?, MeasureMode::Rank(ranking))
                } else {
                    let measure = resolve_measure(function)?;
                    let (_, keys) =
                        measure_arguments(function).ok_or_else(|| internal("度量参数缺失"))?;
                    let mode = match keys {
                        MeasureKeys::None => {
                            measure_mode(function).ok_or_else(|| internal("未知度量函数"))?
                        }
                        MeasureKeys::Fixed(kind, key) => MeasureMode::Fixed {
                            dimension: public_dimension(key)?,
                            kind,
                        },
                        MeasureKeys::Closing(entity, day) => MeasureMode::Closing(ClosingKey {
                            entity: public_dimension(entity)?,
                            day: public_dimension(day)?,
                        }),
                    };
                    (measure, mode)
                };
                let Some(name) = alias else {
                    return Err(error(ErrorCode::InvalidQuery, "度量输出必须显式指定别名"));
                };
                Output::Measure {
                    measure,
                    name,
                    mode,
                }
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
    if outputs.is_empty() {
        return Err(error(ErrorCode::InvalidQuery, "SELECT至少需要一个输出列"));
    }

    let having = select
        .having
        .as_ref()
        .map(|predicate| {
            sql::bind_predicate_with(predicate, &scope, &mut |expr| match expr {
                AstExpr::Function(function) if is_measure(function) => {
                    let index = resolve_measure(function)?;
                    Ok(definition.measures[index].value.expression())
                }
                _ if reference_parts(expr)
                    .is_some_and(|(_, ident)| measure_names.contains(&fold(ident))) =>
                {
                    Err(scope.invalid_measure("度量只能通过MEASURE()引用"))
                }
                _ => Err(unsupported("HAVING只支持MEASURE与字面量比较或空值判断")),
            })
        })
        .transpose()?;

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

    let analysis = Analysis::bind(&outputs, &group, select.qualify.as_ref(), &mut order_by)?;
    Ok(BoundQuery {
        outputs,
        group,
        filter,
        having,
        analysis,
        order_by,
        limit,
    })
}
