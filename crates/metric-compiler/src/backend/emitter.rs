use std::collections::BTreeSet;

use datafusion::common::{DFSchema, JoinType, NullEquality, ScalarValue};
use datafusion::logical_expr::{Aggregate, Expr, LogicalPlan, Union};

use super::{
    BackendTarget, CapabilityReport, CompiledQuery, Detail, Operation, Phase, Reason, requirements,
};
use crate::contract::Column;

mod expression;
use expression::{Scope, unalias};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DorisCandidate {
    pub sql: String,
    pub params: Vec<ScalarValue>,
    pub output_schema: Vec<Column>,
    pub report: CapabilityReport,
    non_null_outputs: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DorisResultError {
    ColumnCount,
    ColumnMismatch(usize),
    RowWidth(usize),
    UnexpectedNull { row: usize, column: usize },
}

impl std::fmt::Display for DorisResultError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Doris 结果不符合合同 {self:?}")
    }
}

impl std::error::Error for DorisResultError {}

impl DorisCandidate {
    pub fn validate_result<Value>(
        &self,
        wire: &[Column],
        rows: &[Vec<Option<Value>>],
    ) -> Result<Vec<Column>, DorisResultError> {
        if wire.len() != self.output_schema.len() {
            return Err(DorisResultError::ColumnCount);
        }
        let mut schema = wire.to_vec();
        for (index, (actual, expected)) in schema.iter_mut().zip(&self.output_schema).enumerate() {
            if actual.nullable && self.non_null_outputs.binary_search(&index).is_ok() {
                actual.nullable = false;
            }
            if actual != expected {
                return Err(DorisResultError::ColumnMismatch(index));
            }
        }
        for (row, values) in rows.iter().enumerate() {
            if values.len() != schema.len() {
                return Err(DorisResultError::RowWidth(row));
            }
            for (column, (field, value)) in schema.iter().zip(values).enumerate() {
                if !field.nullable && value.is_none() {
                    return Err(DorisResultError::UnexpectedNull { row, column });
                }
            }
        }
        Ok(schema)
    }
}

#[derive(Debug)]
pub struct DorisError {
    pub reason: Reason,
    pub report: Box<CapabilityReport>,
}

impl std::fmt::Display for DorisError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Doris SQL 生成失败 {:?}", self.reason)
    }
}

impl std::error::Error for DorisError {}

impl CompiledQuery {
    pub fn emit_doris(&self, target: &BackendTarget) -> Result<DorisCandidate, DorisError> {
        let tables = self
            .sources
            .as_slice()
            .iter()
            .map(|source| source.logical_name.as_str())
            .collect::<Vec<_>>();
        self.emit_with_tables(target, &tables, false)
    }

    pub fn emit_doris_for_table(
        &self,
        target: &BackendTarget,
        logical: &str,
        physical: &str,
    ) -> Result<DorisCandidate, DorisError> {
        if !matches!(self.sources.as_slice(), [source] if source.logical_name == logical)
            || physical.split('.').any(str::is_empty)
        {
            return Err(DorisError {
                reason: Reason::ReadBlocked,
                report: Box::new(self.assess_backend(target)),
            });
        }
        self.emit_with_tables(target, &[physical], true)
    }

    fn emit_with_tables(
        &self,
        target: &BackendTarget,
        tables: &[&str],
        bound_table: bool,
    ) -> Result<DorisCandidate, DorisError> {
        let report = self.assess_backend(target);
        let blocked = [
            Reason::DataLoss,
            Reason::UnknownEngine,
            Reason::UnknownBuild,
            Reason::MissingSetting,
            Reason::SettingMismatch,
            Reason::LossyOperation,
            Reason::UnknownOperator,
            Reason::UnknownLineage,
        ]
        .into_iter()
        .find(|reason| report.reasons.contains(reason));
        let mut non_null_outputs = Vec::new();
        let result = match blocked {
            Some(reason) => Err(reason),
            None => render(self, tables, bound_table, &report, &mut non_null_outputs),
        };
        match result {
            Ok((sql, params)) => Ok(DorisCandidate {
                sql,
                params,
                output_schema: self.output_schema.clone(),
                report,
                non_null_outputs,
            }),
            Err(reason) => Err(DorisError {
                reason,
                report: Box::new(report),
            }),
        }
    }
}

fn quote(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

struct Source {
    from: String,
    columns: Vec<String>,
    predicates: Vec<String>,
    params: Vec<ScalarValue>,
}

impl Source {
    fn select(&self, fields: &[String]) -> String {
        let mut sql = format!("SELECT {} FROM {}", fields.join(", "), self.from);
        if !self.predicates.is_empty() {
            sql.push_str(&format!(" WHERE {}", self.predicates.join(" AND ")));
        }
        sql
    }
}

struct SourceContext<'a> {
    tables: std::iter::Enumerate<std::slice::Iter<'a, &'a str>>,
    required: BTreeSet<String>,
}

impl SourceContext<'_> {
    fn require(&mut self, expr: &Expr) {
        self.required.extend(
            expr.column_refs()
                .into_iter()
                .map(|column| column.name.clone()),
        );
    }
}

fn aggregate_source(
    query: &CompiledQuery,
    aggregate: &Aggregate,
    tables: &[&str],
) -> Result<Source, Reason> {
    let mut context = SourceContext {
        tables: tables.iter().enumerate(),
        required: BTreeSet::new(),
    };
    for expr in aggregate.group_expr.iter().chain(&aggregate.aggr_expr) {
        context.require(expr);
    }
    let result = if let LogicalPlan::Join(join) = aggregate.input.as_ref()
        && let LogicalPlan::Aggregate(days) = join.left.as_ref()
        && let Some(predicate) = &join.filter
        && join.join_type == JoinType::Inner
        && join.on.is_empty()
        && days.group_expr.len() == 1
        && days.aggr_expr.is_empty()
        && tables.len() == 1
    {
        let mut display = grouped(query, tables, days)?;
        context.require(predicate);
        let mut history = source(&join.right, &mut context)?;
        history.columns.insert(0, "days.g0".into());
        let scope = Scope {
            schema: aggregate.input.schema(),
            columns: &history.columns,
            phase: Phase::Row,
        };
        let condition = scope.render(predicate, &mut display.params)?;
        history.from = format!(
            "({}) AS days INNER JOIN {} ON {condition}",
            display.from, history.from
        );
        display.params.extend(history.params);
        history.params = display.params;
        history
    } else {
        source(&aggregate.input, &mut context)?
    };
    if context.tables.next().is_some() {
        return Err(Reason::UnknownLineage);
    }
    Ok(result)
}

fn union_source(
    union: &Union,
    distinct: bool,
    context: &mut SourceContext<'_>,
) -> Result<Source, Reason> {
    let positions = union
        .schema
        .fields()
        .iter()
        .enumerate()
        .filter(|(_, field)| distinct || context.required.contains(field.name()))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let mut branches = Vec::new();
    let mut params = Vec::new();
    for input in &union.inputs {
        let branch = source(input, context)?;
        let mut fields = Vec::new();
        for index in &positions {
            let value = branch.columns.get(*index).ok_or(Reason::UnknownLineage)?;
            fields.push(format!("{value} AS c{index}"));
        }
        if fields.is_empty() {
            fields.push("1 AS unit_row".into());
        }
        branches.push(branch.select(&fields));
        params.extend(branch.params);
    }
    let operator = if distinct {
        " UNION DISTINCT "
    } else {
        " UNION ALL "
    };
    Ok(Source {
        from: format!("({}) AS merged", branches.join(operator)),
        columns: (0..union.schema.fields().len())
            .map(|index| format!("merged.c{index}"))
            .collect(),
        predicates: Vec::new(),
        params,
    })
}

fn source(plan: &LogicalPlan, context: &mut SourceContext<'_>) -> Result<Source, Reason> {
    if let Some((union, distinct)) = requirements::union(plan) {
        return union_source(union, distinct, context);
    }
    match plan {
        LogicalPlan::TableScan(scan) if scan.filters.is_empty() && scan.fetch.is_none() => {
            let (position, table) = context.tables.next().ok_or(Reason::UnknownLineage)?;
            let name = table.split('.').map(quote).collect::<Vec<_>>().join(".");
            let columns = plan
                .schema()
                .fields()
                .iter()
                .map(|field| format!("t{position}.{}", quote(field.name())))
                .collect();
            Ok(Source {
                from: format!("{name} AS t{position}"),
                columns,
                predicates: Vec::new(),
                params: Vec::new(),
            })
        }
        LogicalPlan::SubqueryAlias(alias) => source(&alias.input, context),
        LogicalPlan::Window(window) => {
            let [expr] = window.window_expr.as_slice() else {
                return Err(Reason::UnknownOperator);
            };
            let schema = window.input.schema();
            let mut fields = Vec::new();
            let mut columns = Vec::with_capacity(schema.fields().len() + 1);
            let input = source(&window.input, context)?;
            for (index, field) in schema.fields().iter().enumerate() {
                let name = format!("c{index}");
                if context.required.contains(field.name()) {
                    fields.push(format!("{} AS {name}", input.columns[index]));
                }
                columns.push(format!("snap.{name}"));
            }
            let scope = Scope {
                schema,
                columns: &input.columns,
                phase: Phase::Row,
            };
            let mut params = Vec::new();
            let (sql, operation) = scope.render_operation(unalias(expr), &mut params)?;
            if operation != Operation::ClosingDay {
                return Err(Reason::UnknownOperator);
            }
            fields.push(format!("{sql} AS latest_day"));
            columns.push("snap.latest_day".into());
            let from = format!("({}) AS snap", input.select(&fields));
            params.extend(input.params);
            Ok(Source {
                from,
                columns,
                predicates: Vec::new(),
                params,
            })
        }
        LogicalPlan::Join(join) => {
            let kind = match join.join_type {
                JoinType::Inner => "INNER",
                JoinType::Left => "LEFT",
                _ => return Err(Reason::UnknownOperator),
            };
            let [(left_key, right_key)] = join.on.as_slice() else {
                return Err(Reason::UnknownOperator);
            };
            let mut left = source(&join.left, context)?;
            let mut right = source(&join.right, context)?;
            if join.filter.is_some() {
                return Err(Reason::UnknownOperator);
            }
            let first = column(join.left.schema(), &left.columns, left_key)?;
            let second = column(join.right.schema(), &right.columns, right_key)?;
            left.from = format!(
                "{} {kind} JOIN {} ON {first} = {second}",
                left.from, right.from
            );
            for predicate in right.predicates {
                left.from.push_str(&format!(" AND ({predicate})"));
            }
            right.params.append(&mut left.params);
            left.params = right.params;
            left.columns.extend(right.columns);
            Ok(left)
        }
        LogicalPlan::Projection(project) => {
            let mut input = source(&project.input, context)?;
            input.columns = project
                .expr
                .iter()
                .map(|expr| column(project.input.schema(), &input.columns, unalias(expr)))
                .collect::<Result<_, _>>()?;
            Ok(input)
        }
        LogicalPlan::Filter(filter) => {
            context.require(&filter.predicate);
            let mut input = source(&filter.input, context)?;
            let scope = Scope {
                schema: filter.input.schema(),
                columns: &input.columns,
                phase: Phase::Row,
            };
            let predicate = scope.render(
                requirements::filter_predicate(&filter.predicate),
                &mut input.params,
            )?;
            input.predicates.push(predicate);
            Ok(input)
        }
        _ => Err(Reason::UnknownOperator),
    }
}

fn column(schema: &DFSchema, columns: &[String], expr: &Expr) -> Result<String, Reason> {
    expr.try_as_col()
        .and_then(|key| schema.index_of_column(key).ok())
        .and_then(|index| columns.get(index))
        .cloned()
        .ok_or(Reason::UnknownLineage)
}

struct Grouped {
    from: String,
    columns: Vec<String>,
    params: Vec<ScalarValue>,
    non_null_candidates: BTreeSet<usize>,
    rank: Option<usize>,
}

fn aggregate_join(
    query: &CompiledQuery,
    tables: &[&str],
    plan: &LogicalPlan,
    position: &mut usize,
) -> Result<Grouped, Reason> {
    match plan {
        LogicalPlan::Aggregate(aggregate) if tables.len() == 1 => {
            let alias = format!("period{position}");
            *position += 1;
            let mut branch = grouped(query, tables, aggregate)?;
            branch.from = format!("({}) AS {alias}", branch.from);
            for name in &mut branch.columns {
                *name = format!("{alias}.{name}");
            }
            Ok(branch)
        }
        LogicalPlan::Join(join) if join.filter.is_none() => {
            let (kind, equality) = match (join.join_type, join.null_equality) {
                (JoinType::Left, NullEquality::NullEqualsNothing) => ("LEFT", "="),
                (JoinType::Inner, NullEquality::NullEqualsNull) => ("INNER", "<=>"),
                _ => return Err(Reason::UnknownOperator),
            };
            let [(lookup, key)] = join.on.as_slice() else {
                return Err(Reason::UnknownOperator);
            };
            let mut left = aggregate_join(query, tables, &join.left, position)?;
            let right = aggregate_join(query, tables, &join.right, position)?;
            left.params.extend(right.params);
            let scope = Scope {
                schema: join.left.schema(),
                columns: &left.columns,
                phase: Phase::PostAggregate,
            };
            let source = scope.render(lookup, &mut left.params)?;
            let target = column(join.right.schema(), &right.columns, key)?;
            left.from.push_str(&format!(
                " {kind} JOIN {} ON {source} {equality} {target}",
                right.from
            ));
            if join.join_type == JoinType::Inner {
                let (LogicalPlan::Aggregate(detail), LogicalPlan::Aggregate(_)) =
                    (join.left.as_ref(), join.right.as_ref())
                else {
                    return Err(Reason::UnknownOperator);
                };
                let offset = left.columns.len();
                left.non_null_candidates.extend(0..detail.group_expr.len());
                left.non_null_candidates.extend(
                    right
                        .non_null_candidates
                        .into_iter()
                        .map(|index| offset + index),
                );
            }
            left.columns.extend(right.columns);
            Ok(left)
        }
        _ => Err(Reason::UnknownOperator),
    }
}

fn aggregate_input(
    query: &CompiledQuery,
    tables: &[&str],
    plan: &LogicalPlan,
) -> Result<Grouped, Reason> {
    match plan {
        LogicalPlan::Aggregate(aggregate) => {
            let mut result = grouped(query, tables, aggregate)?;
            result.from = format!("({}) AS agg", result.from);
            Ok(result)
        }
        LogicalPlan::Join(_) => aggregate_join(query, tables, plan, &mut 0),
        LogicalPlan::Filter(filter)
            if matches!(filter.input.as_ref(), LogicalPlan::Aggregate(_)) =>
        {
            let mut result = aggregate_input(query, tables, &filter.input)?;
            let scope = Scope {
                schema: filter.input.schema(),
                columns: &result.columns,
                phase: Phase::PostAggregate,
            };
            let predicate = scope.render(&filter.predicate, &mut result.params)?;
            result.from = format!(
                "(SELECT {} FROM {} WHERE {predicate}) AS eligible",
                result.columns.join(", "),
                result.from
            );
            Ok(result)
        }
        LogicalPlan::Window(window) => {
            let mut result = aggregate_input(query, tables, &window.input)?;
            let scope = Scope {
                schema: window.input.schema(),
                columns: &result.columns,
                phase: Phase::PostAggregate,
            };
            let mut fields = result.columns.clone();
            let mut params = Vec::new();
            let mut columns = result.columns.clone();
            for expr in &window.window_expr {
                let name = format!("w{}", columns.len());
                let (sql, operation) = scope.render_operation(unalias(expr), &mut params)?;
                if matches!(operation, Operation::Rank { .. }) {
                    result.rank = Some(columns.len());
                }
                fields.push(format!("{sql} AS {name}"));
                columns.push(name);
            }
            params.extend(result.params);
            result.params = params;
            result.columns = columns;
            result.from = format!(
                "(SELECT {} FROM {}) AS totals",
                fields.join(", "),
                result.from
            );
            Ok(result)
        }
        _ => Err(Reason::UnknownOperator),
    }
}

fn render(
    query: &CompiledQuery,
    tables: &[&str],
    bound_table: bool,
    report: &CapabilityReport,
    non_null_outputs: &mut Vec<usize>,
) -> Result<(String, Vec<ScalarValue>), Reason> {
    let mut plan = &query.plan;
    let mut suffix = String::new();
    if let LogicalPlan::Limit(limit) = plan {
        let Some(Expr::Literal(ScalarValue::Int64(Some(rows)), _)) = limit.fetch.as_deref() else {
            return Err(Reason::UnknownOperator);
        };
        suffix = format!(" LIMIT {rows}");
        plan = &limit.input;
    }
    if let LogicalPlan::Sort(sort) = plan {
        let mut order = Vec::new();
        for key in &sort.expr {
            let name = quote(&key.expr.try_as_col().ok_or(Reason::UnknownLineage)?.name);
            let nulls = if key.nulls_first { "DESC" } else { "ASC" };
            let direction = if key.asc { "ASC" } else { "DESC" };
            order.push(format!("{name} IS NULL {nulls}, {name} {direction}"));
        }
        suffix = format!(" ORDER BY {}{suffix}", order.join(", "));
        plan = &sort.input;
    }
    let LogicalPlan::Projection(project) = plan else {
        return Err(Reason::UnknownOperator);
    };
    let (input, having) = match project.input.as_ref() {
        LogicalPlan::Filter(filter) => (filter.input.as_ref(), Some(&filter.predicate)),
        input => (input, None),
    };
    let Grouped {
        from,
        columns,
        params,
        mut non_null_candidates,
        rank,
    } = aggregate_input(query, tables, input)?;
    if bound_table && let LogicalPlan::Aggregate(aggregate) = input {
        for (index, key) in aggregate.group_expr.iter().enumerate() {
            if unalias(key).try_as_col().is_some() {
                non_null_candidates.insert(index);
            }
        }
    }
    let post = Scope {
        schema: project.input.schema(),
        columns: &columns,
        phase: Phase::PostAggregate,
    };
    let mut ordered = Vec::new();
    let mut outputs = Vec::new();
    for (expr, field) in project.expr.iter().zip(&query.output_schema) {
        let direct_non_null = unalias(expr)
            .try_as_col()
            .and_then(|key| post.schema.index_of_column(key).ok())
            .is_some_and(|index| non_null_candidates.contains(&index));
        let fallback = matches!(unalias(expr), Expr::ScalarFunction(function)
        if function.name() == "coalesce"
            && matches!(function.args.last(), Some(Expr::Literal(
                ScalarValue::Int64(Some(_)) | ScalarValue::Decimal128(Some(_), ..), _
            ))));
        let direct_rank = matches!((rank, unalias(expr)), (Some(index), Expr::Cast(cast))
            if cast.expr.try_as_col().and_then(|key| post.schema.index_of_column(key).ok()) == Some(index));
        if !field.nullable && (direct_non_null || direct_rank || fallback) {
            non_null_outputs.push(outputs.len());
        }
        let value = post.render(expr, &mut ordered)?;
        outputs.push(format!("{value} AS {}", quote(&field.name)));
    }
    ordered.extend(params);
    if let Some(predicate) = having {
        let predicate = post.render(predicate, &mut ordered)?;
        suffix = format!(" WHERE {predicate}{suffix}");
    }
    let settings = if report.details.iter().any(|detail| {
        detail.operation == Operation::Ratio
            && detail
                .inputs
                .get(1)
                .is_some_and(|input| input.data_type.is_decimal())
    }) {
        "enable_strict_cast=true, enable_decimal256=true"
    } else {
        "enable_strict_cast=true"
    };
    Ok((
        format!(
            "SELECT /*+ SET_VAR({settings}) */ {} FROM {from}{suffix}",
            outputs.join(", ")
        ),
        ordered,
    ))
}

fn grouped(
    query: &CompiledQuery,
    tables: &[&str],
    aggregate: &Aggregate,
) -> Result<Grouped, Reason> {
    let input = aggregate_source(query, aggregate, tables)?;
    let row = Scope {
        schema: aggregate.input.schema(),
        columns: &input.columns,
        phase: Phase::Row,
    };
    let mut params = Vec::new();
    let mut fields = Vec::new();
    let mut groups = Vec::new();
    for (index, expr) in aggregate.group_expr.iter().enumerate() {
        let name = format!("g{index}");
        fields.push(format!("{} AS {name}", row.render(expr, &mut params)?));
        groups.push(name);
    }
    let mut columns = groups.clone();
    let mut aggregates = groups.clone();
    let mut non_null_candidates = BTreeSet::new();
    for (index, expr) in aggregate.aggr_expr.iter().enumerate() {
        let mut detail = Detail::new(Phase::Aggregate, Operation::Unknown);
        let args = requirements::classify(unalias(expr), Phase::Aggregate, &mut detail);
        if matches!(
            detail.operation,
            Operation::CountAll | Operation::Count | Operation::CountDistinct
        ) {
            non_null_candidates.insert(columns.len());
        }
        let value = format!("v{index}");
        if let [arg] = args.as_slice() {
            fields.push(format!("{} AS {value}", row.render(arg, &mut params)?));
        }
        let function = expression::aggregate(&detail, &value, query.aggregate_result(expr)?)?;
        let name = format!("a{index}");
        aggregates.push(format!("{function} AS {name}"));
        columns.push(name);
    }
    if fields.is_empty() {
        fields.push("1 AS unit_row".into());
    }
    let rows = input.select(&fields);
    params.extend(input.params);
    let mut grouped = format!("SELECT {} FROM ({rows}) AS src", aggregates.join(", "));
    if !groups.is_empty() {
        grouped.push_str(&format!(" GROUP BY {}", groups.join(", ")));
    }
    Ok(Grouped {
        from: grouped,
        columns,
        params,
        non_null_candidates,
        rank: None,
    })
}
