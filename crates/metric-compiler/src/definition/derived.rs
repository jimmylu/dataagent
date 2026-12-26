use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

use datafusion::common::DFSchema;
use datafusion::sql::sqlparser::ast::{
    Expr as AstExpr, Function, FunctionArg, FunctionArgExpr, FunctionArguments, Visit, Visitor,
};

use super::{BoundColumn, CompileError, ErrorCode, ParsedField, Scope, Stage, error, scalar, sql};

const MAX_EXPANSION: usize = 4096;

#[derive(Default)]
pub(crate) struct ExpansionBudget {
    used: usize,
}

impl ExpansionBudget {
    pub(crate) fn charge(&mut self, nodes: usize, path: &str) -> Result<(), CompileError> {
        if nodes > MAX_EXPANSION - self.used {
            return Err(CompileError::new(
                ErrorCode::ResourceLimit,
                Stage::Request,
                path,
                format!("度量引用展开超过{MAX_EXPANSION}个节点"),
            ));
        }
        self.used += nodes;
        Ok(())
    }
}

pub(crate) struct BoundMeasure {
    pub name: String,
    pub references: BTreeSet<String>,
    pub columns: BTreeSet<String>,
    pub value: BoundColumn,
    pub expansion: usize,
    nodes: usize,
    depth: usize,
}

pub(super) fn reference(function: &Function) -> Option<String> {
    let FunctionArguments::List(list) = &function.args else {
        return None;
    };
    let [FunctionArg::Unnamed(FunctionArgExpr::Expr(AstExpr::Identifier(ident)))] =
        list.args.as_slice()
    else {
        return None;
    };
    (sql::is_plain_function(function)
        && list.duplicate_treatment.is_none()
        && list.clauses.is_empty())
    .then(|| sql::fold(ident))
}

#[derive(Default)]
struct Dependencies {
    nodes: usize,
    depth: usize,
    current: usize,
    row_depth: Option<usize>,
    references: Vec<(String, usize)>,
    columns: BTreeSet<String>,
    in_reference: bool,
}

impl Visitor for Dependencies {
    type Break = ();

    fn pre_visit_expr(&mut self, expr: &AstExpr) -> ControlFlow<()> {
        self.nodes += 1;
        self.current += 1;
        self.depth = self.depth.max(self.current);
        if !self.in_reference
            && let Some((_, column)) = sql::source_reference(expr)
        {
            self.columns.insert(sql::fold(column));
        }
        if self.row_depth.is_none()
            && let AstExpr::Function(function) = expr
        {
            match sql::single_ident(&function.name).map(sql::fold).as_deref() {
                Some("round" | "coalesce") => {}
                Some("measure") => {
                    self.in_reference = true;
                    if let Some(name) = reference(function) {
                        self.references.push((name, self.current - 1));
                    }
                    self.row_depth = Some(self.current);
                }
                _ => self.row_depth = Some(self.current),
            }
        }
        ControlFlow::Continue(())
    }

    fn post_visit_expr(&mut self, _: &AstExpr) -> ControlFlow<()> {
        if self.row_depth == Some(self.current) {
            self.row_depth = None;
            self.in_reference = false;
        }
        self.current -= 1;
        ControlFlow::Continue(())
    }
}

#[derive(Default)]
struct Resolver {
    active: BTreeSet<usize>,
    bound: BTreeMap<usize, BoundMeasure>,
    budget: ExpansionBudget,
}

impl Resolver {
    fn resolve(
        &mut self,
        index: usize,
        fields: &[ParsedField],
        scope: &Scope<'_>,
        schema: &DFSchema,
    ) -> Result<(), CompileError> {
        if self.bound.contains_key(&index) {
            return Ok(());
        }
        self.active.insert(index);
        let field = &fields[index];
        let path = &field.path;
        let mut dependencies = Dependencies::default();
        let _ = field.expr.visit(&mut dependencies);
        let mut depth = dependencies.depth;
        let mut expansion = 0;
        for (name, ancestors) in &dependencies.references {
            let target = fields
                .iter()
                .position(|item| item.name == *name)
                .ok_or_else(|| error(ErrorCode::UnknownField, path, format!("未知度量{name}")))?;
            if self.active.contains(&target) {
                return Err(error(
                    ErrorCode::InvalidDefinition,
                    path,
                    format!("度量{}循环引用{name}", field.name),
                ));
            }
            self.resolve(target, fields, scope, schema)?;
            let dependency = &self.bound[&target];
            depth = depth.max(ancestors + dependency.depth);
            if depth > sql::MAX_AST_DEPTH {
                return Err(CompileError::new(
                    ErrorCode::ResourceLimit,
                    Stage::Request,
                    path,
                    format!("度量展开深度超过{}", sql::MAX_AST_DEPTH),
                ));
            }
            self.budget.charge(dependency.nodes, path)?;
            expansion += dependency.nodes;
        }
        let scope = Scope { path, ..*scope };
        let value = scalar::bind_measure(&field.expr, &scope, schema, &self.bound)?;
        self.bound.insert(
            index,
            BoundMeasure {
                name: field.name.clone(),
                references: dependencies
                    .references
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect(),
                columns: dependencies.columns,
                value,
                expansion,
                nodes: dependencies.nodes + expansion,
                depth,
            },
        );
        self.active.remove(&index);
        Ok(())
    }
}

pub(super) fn bind(
    fields: &[ParsedField],
    scope: &Scope<'_>,
    schema: &DFSchema,
) -> Result<Vec<BoundMeasure>, CompileError> {
    let mut resolver = Resolver::default();
    for index in 0..fields.len() {
        resolver.resolve(index, fields, scope, schema)?;
    }
    Ok(resolver.bound.into_values().collect())
}
