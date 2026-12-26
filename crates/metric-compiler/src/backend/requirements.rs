use std::collections::BTreeSet;

use datafusion::common::{DFSchema, JoinType, NullEquality, ScalarValue};
use datafusion::logical_expr::{Distinct, Expr, ExprSchemable, LogicalPlan, Union};

use super::{CompiledQuery, Condition, Detail, Operation, Phase, Reason, SourceColumn, ValueType};

mod expression;
pub(super) use expression::classify;

type Outputs = BTreeSet<usize>;
type Sources = BTreeSet<SourceColumn>;

pub(super) fn union(plan: &LogicalPlan) -> Option<(&Union, bool)> {
    match plan {
        LogicalPlan::Union(union) => Some((union, false)),
        LogicalPlan::Distinct(Distinct::All(input)) => match input.as_ref() {
            LogicalPlan::Union(union) => Some((union, true)),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn filter_predicate(predicate: &Expr) -> &Expr {
    match predicate {
        Expr::IsTrue(inner) => inner,
        other => other,
    }
}

fn window_phase(input: &LogicalPlan) -> Phase {
    match input {
        LogicalPlan::TableScan(_) => Phase::Row,
        LogicalPlan::Filter(filter) => window_phase(&filter.input),
        _ => Phase::PostAggregate,
    }
}

pub(super) fn collect(query: &CompiledQuery) -> Vec<Detail> {
    let outputs: Vec<_> = (0..query.output_schema.len())
        .map(|index| Outputs::from([index]))
        .collect();
    let mut walker = Walker {
        query,
        details: Vec::new(),
        path: Vec::new(),
        sources: query.sources.as_slice().iter(),
    };
    walker.walk(&query.plan, outputs);
    if walker.sources.next().is_some() {
        walker.unknown_lineage(&(0..query.output_schema.len()).collect());
    }
    walker.details
}

struct Walker<'query> {
    query: &'query CompiledQuery,
    details: Vec<Detail>,
    path: Vec<usize>,
    sources: std::slice::Iter<'query, crate::SourceBinding>,
}

struct Input<'plan> {
    schema: &'plan DFSchema,
    columns: Vec<Sources>,
}

impl Input<'_> {
    fn resolve(&self, expr: &Expr, detail: &mut Detail) {
        let mut sources = Sources::new();
        for column in expr.column_refs() {
            match self
                .schema
                .index_of_column(column)
                .ok()
                .and_then(|index| self.columns.get(index))
            {
                Some(origin) => sources.extend(origin),
                None => {
                    detail.reasons.insert(Reason::UnknownLineage);
                }
            }
        }
        detail.sources = sources.into_iter().collect();
    }

    fn value(&self, expr: &Expr, detail: &mut Detail) -> Option<ValueType> {
        match expr.to_field(self.schema) {
            Ok((_, field)) => Some(ValueType {
                data_type: field.data_type().clone(),
                nullable: field.is_nullable(),
            }),
            Err(_) => {
                detail.reasons.insert(Reason::UnknownLineage);
                None
            }
        }
    }
}

fn demand(schema: &DFSchema, expr: &Expr, outputs: &Outputs, required: &mut [Outputs]) {
    for column in expr.column_refs() {
        if let Ok(index) = schema.index_of_column(column) {
            required[index].extend(outputs);
        }
    }
}

impl Walker<'_> {
    fn unknown_lineage(&mut self, outputs: &Outputs) {
        let mut detail = Detail::new(Phase::Source, Operation::Unknown);
        detail.reasons.insert(Reason::UnknownLineage);
        self.emit(detail, outputs);
    }

    fn emit(&mut self, mut detail: Detail, outputs: &Outputs) {
        detail.node_path.clone_from(&self.path);
        detail.conditions.extend(detail.operation.conditions());
        detail.outputs = outputs
            .iter()
            .map(|index| self.query.output_schema[*index].name.clone())
            .collect();
        self.details.push(detail);
    }

    fn child(
        &mut self,
        position: usize,
        plan: &LogicalPlan,
        outputs: Vec<Outputs>,
    ) -> Vec<Sources> {
        self.path.push(position);
        let columns = self.walk(plan, outputs);
        self.path.pop();
        columns
    }

    fn walk(&mut self, plan: &LogicalPlan, mut outputs: Vec<Outputs>) -> Vec<Sources> {
        let all: Outputs = (0..self.query.output_schema.len()).collect();
        if let Some((union, distinct)) = union(plan) {
            let operation = if distinct {
                outputs.fill(all.clone());
                self.path.push(0);
                Operation::UnionDistinct
            } else {
                Operation::UnionAll
            };
            let mut columns = vec![Sources::new(); outputs.len()];
            let mut detail = Detail::new(Phase::Source, operation);
            for (position, branch) in union.inputs.iter().enumerate() {
                let origins = self.child(position, branch, outputs.clone());
                if origins.len() != columns.len() {
                    detail.reasons.insert(Reason::UnknownLineage);
                }
                for (column, sources) in columns.iter_mut().zip(origins) {
                    column.extend(sources);
                }
            }
            if distinct {
                self.path.pop();
            }
            detail.sources = columns
                .iter()
                .flatten()
                .copied()
                .collect::<Sources>()
                .into_iter()
                .collect();
            self.emit(detail, &all);
            return columns;
        }
        match plan {
            LogicalPlan::TableScan(scan) => {
                let binding = match &self.query.sources {
                    crate::SourceBindings::Direct(single) => self.sources.next().or(Some(single)),
                    crate::SourceBindings::Sql(_) => self
                        .sources
                        .next()
                        .filter(|source| scan.table_name.to_string() == source.logical_name),
                };
                let Some(binding) =
                    binding.filter(|source| std::sync::Arc::ptr_eq(&source.source, &scan.source))
                else {
                    self.unknown_lineage(&all);
                    return vec![Sources::new(); outputs.len()];
                };
                let table = binding.catalog_index;
                let mut detail = Detail::new(Phase::Source, Operation::Scan(table));
                let mut columns = Vec::new();
                for (index, uses) in outputs.iter().enumerate() {
                    let column = scan
                        .projection
                        .as_ref()
                        .map_or(index, |projection| projection[index]);
                    columns.push(Sources::from([(table, column)]));
                    if !uses.is_empty() {
                        detail.sources.push((table, column));
                        let field = plan.schema().field(index);
                        detail.inputs.push(ValueType {
                            data_type: field.data_type().clone(),
                            nullable: field.is_nullable(),
                        });
                    }
                }
                self.emit(detail, &all);
                columns
            }
            LogicalPlan::SubqueryAlias(alias) => self.child(0, &alias.input, outputs),
            LogicalPlan::Join(join) => {
                let phase = if matches!(join.right.as_ref(), LogicalPlan::Aggregate(_)) {
                    Phase::PostAggregate
                } else {
                    Phase::Source
                };
                let mut detail = Detail::new(
                    phase,
                    match join.join_type {
                        JoinType::Left => Operation::LeftJoin,
                        JoinType::Inner => Operation::InnerJoin,
                        _ => Operation::Unknown,
                    },
                );
                if join.null_equality == NullEquality::NullEqualsNull {
                    detail.conditions.push(Condition::PreserveNulls);
                }
                if let Some(predicate) = &join.filter {
                    demand(plan.schema(), predicate, &all, &mut outputs);
                }
                let mut right = outputs.split_off(join.left.schema().fields().len());
                for (left_key, right_key) in &join.on {
                    demand(join.left.schema(), left_key, &all, &mut outputs);
                    demand(join.right.schema(), right_key, &all, &mut right);
                }
                let left = Input {
                    schema: join.left.schema(),
                    columns: self.child(0, &join.left, outputs),
                };
                let right = Input {
                    schema: join.right.schema(),
                    columns: self.child(1, &join.right, right),
                };
                let mut keys = Sources::new();
                for (left_key, right_key) in &join.on {
                    if phase == Phase::PostAggregate {
                        self.expression(
                            left_key,
                            &left,
                            &all,
                            Phase::PostAggregate,
                            &mut vec![0],
                            None,
                        );
                    }
                    for (input, key) in [(&left, left_key), (&right, right_key)] {
                        input.resolve(key, &mut detail);
                        keys.extend(detail.sources.drain(..));
                        if let Some(value) = input.value(key, &mut detail) {
                            detail.inputs.push(value);
                        }
                    }
                }
                if let Some(predicate) = &join.filter
                    && join.on.is_empty()
                    && join.join_type == JoinType::Inner
                    && matches!(join.left.as_ref(), LogicalPlan::Aggregate(_))
                {
                    let input = Input {
                        schema: plan.schema(),
                        columns: left.columns.into_iter().chain(right.columns).collect(),
                    };
                    self.expression(predicate, &input, &all, Phase::Row, &mut vec![0], None);
                    input.resolve(predicate, &mut detail);
                    if let Some(value) = input.value(predicate, &mut detail) {
                        detail.inputs.push(value);
                    }
                    self.emit(detail, &all);
                    return input.columns;
                }
                detail.sources = keys.into_iter().collect();
                if join.filter.is_some() || join.on.len() != 1 {
                    detail.operation = Operation::Unknown;
                }
                self.emit(detail, &all);
                left.columns.into_iter().chain(right.columns).collect()
            }
            LogicalPlan::Filter(filter) => {
                let predicate = filter_predicate(&filter.predicate);
                let phase = match filter.input.as_ref() {
                    LogicalPlan::Aggregate(_) => Phase::PostAggregate,
                    LogicalPlan::Window(window) => window_phase(&window.input),
                    _ => Phase::Row,
                };
                demand(filter.input.schema(), predicate, &all, &mut outputs);
                let input = Input {
                    schema: filter.input.schema(),
                    columns: self.child(0, &filter.input, outputs),
                };
                self.expression(predicate, &input, &all, phase, &mut vec![0], None);
                let mut detail = Detail::new(phase, Operation::Filter);
                input.resolve(predicate, &mut detail);
                detail.result = input.value(predicate, &mut detail);
                detail.inputs.extend(detail.result.clone());
                self.emit(detail, &all);
                input.columns
            }
            LogicalPlan::Projection(project) => {
                let input = match project.input.as_ref() {
                    LogicalPlan::Filter(filter) => filter.input.as_ref(),
                    plan => plan,
                };
                let phase = if matches!(input, LogicalPlan::Aggregate(_) | LogicalPlan::Window(_))
                    || matches!(input, LogicalPlan::Join(join) if matches!(join.right.as_ref(), LogicalPlan::Aggregate(_)))
                {
                    Phase::PostAggregate
                } else {
                    Phase::Source
                };
                self.project(
                    &project.input,
                    project.expr.iter().collect(),
                    outputs,
                    phase,
                    0,
                )
            }
            LogicalPlan::Window(window) => {
                let columns = window
                    .input
                    .schema()
                    .columns()
                    .into_iter()
                    .map(Expr::Column)
                    .collect::<Vec<_>>();
                self.project(
                    &window.input,
                    columns.iter().chain(&window.window_expr).collect(),
                    outputs,
                    window_phase(&window.input),
                    0,
                )
            }
            LogicalPlan::Aggregate(aggregate) => {
                let expressions = aggregate
                    .group_expr
                    .iter()
                    .chain(&aggregate.aggr_expr)
                    .collect();
                self.project(
                    &aggregate.input,
                    expressions,
                    outputs,
                    Phase::Aggregate,
                    aggregate.group_expr.len(),
                )
            }
            LogicalPlan::Sort(sort) => {
                let input = Input {
                    schema: sort.input.schema(),
                    columns: self.child(0, &sort.input, outputs.clone()),
                };
                for (position, key) in sort.expr.iter().enumerate() {
                    let mut detail = Detail::new(
                        Phase::Sort,
                        Operation::Sort {
                            ascending: key.asc,
                            nulls_first: key.nulls_first,
                        },
                    );
                    detail.expression_path.push(position);
                    input.resolve(&key.expr, &mut detail);
                    let used = key
                        .expr
                        .try_as_col()
                        .and_then(|column| input.schema.index_of_column(column).ok());
                    if let Some(value) = input.value(&key.expr, &mut detail) {
                        detail.inputs.push(value);
                    }
                    self.emit(detail, used.map_or(&all, |index| &outputs[index]));
                }
                input.columns
            }
            LogicalPlan::Limit(limit) => {
                let columns = self.child(0, &limit.input, outputs);
                let operation = match limit.fetch.as_deref() {
                    Some(Expr::Literal(ScalarValue::Int64(Some(rows)), _)) if *rows >= 0 => {
                        Operation::Limit(*rows as usize)
                    }
                    _ => Operation::Unknown,
                };
                self.emit(Detail::new(Phase::Limit, operation), &all);
                columns
            }
            _ => {
                self.emit(Detail::new(Phase::Source, Operation::Unknown), &all);
                Vec::new()
            }
        }
    }

    fn project(
        &mut self,
        plan: &LogicalPlan,
        expressions: Vec<&Expr>,
        outputs: Vec<Outputs>,
        phase: Phase,
        groups: usize,
    ) -> Vec<Sources> {
        let mut required = vec![Outputs::new(); plan.schema().fields().len()];
        for (expr, uses) in expressions.iter().zip(&outputs) {
            demand(plan.schema(), expr, uses, &mut required);
        }
        let input = Input {
            schema: plan.schema(),
            columns: self.child(0, plan, required),
        };
        if phase == Phase::Aggregate && groups == 0 {
            self.emit(
                Detail::new(phase, Operation::Global),
                &outputs.iter().flatten().copied().collect(),
            );
        }
        let mut columns = Vec::new();
        for (position, (expr, uses)) in expressions.into_iter().zip(outputs).enumerate() {
            if uses.is_empty() {
                columns.push(Sources::new());
                continue;
            }
            let group = position < groups;
            let step = if group { Phase::Row } else { phase };
            let mut path = vec![position];
            let final_type = if step == Phase::Aggregate {
                match self.query.aggregate_result(expr) {
                    Ok(result) => result,
                    Err(reason) => {
                        let mut detail = Detail::new(step, Operation::Unknown);
                        detail.reasons.insert(reason);
                        detail.expression_path = path;
                        self.emit(detail, &uses);
                        columns.push(Sources::new());
                        continue;
                    }
                }
            } else {
                None
            };
            self.expression(expr, &input, &uses, step, &mut path, final_type);
            let mut detail = Detail::new(
                phase,
                if group {
                    Operation::Group
                } else {
                    Operation::Project
                },
            );
            detail.expression_path = path;
            input.resolve(expr, &mut detail);
            columns.push(detail.sources.iter().copied().collect());
            if phase != Phase::Aggregate || group {
                detail.result = input.value(expr, &mut detail);
                detail.inputs.extend(detail.result.clone());
                self.emit(detail, &uses);
            }
        }
        columns
    }
}
