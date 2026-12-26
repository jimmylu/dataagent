use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

use datafusion::sql::sqlparser::ast::{SetExpr, Statement, Visit};
use serde::Serialize;

use crate::contract::Column;
use crate::{CompileError, Stage, ValidatedModel, metric_view, sql};

#[derive(Default, Serialize)]
pub struct Lineage {
    pub tables: BTreeMap<String, String>,
    pub fields: BTreeMap<String, Column>,
    pub dependencies: BTreeMap<String, BTreeSet<String>>,
    #[serde(skip)]
    pub expressions: BTreeMap<String, String>,
}

impl Lineage {
    pub(crate) fn edge(&mut self, target: &str, input: String) {
        self.dependencies
            .entry(target.into())
            .or_default()
            .insert(input);
    }

    fn references(&mut self, target: &str, node: &impl Visit, output: Option<&str>) {
        let _ = sql::for_each_expression(node, |expr| {
            if let Some((_, ident)) = sql::source_reference(expr) {
                let name = sql::fold(ident);
                let input = match output {
                    Some(query) => format!("{query}/output/{name}"),
                    None if self.fields.contains_key(&format!("dimension/{name}")) => {
                        format!("dimension/{name}")
                    }
                    None => format!("measure/{name}"),
                };
                self.edge(target, input);
            }
            ControlFlow::Continue(())
        });
    }
}

impl ValidatedModel<'_> {
    pub fn lineage(&self) -> Result<Lineage, CompileError> {
        let mut graph = Lineage::default();
        let definition = &self.definition;
        definition.input.trace("source", self.catalog, &mut graph)?;
        graph.edge("model/rows", "source/rows".into());
        let view = metric_view::parse(self.text)?;
        graph.expressions.insert("source".into(), view.source);
        if let Some(filter) = &definition.filter {
            graph
                .expressions
                .insert("model/filter".into(), view.filter.unwrap_or_default());
            graph.edge("model/rows", "model/filter".into());
            for column in filter.column_refs() {
                graph.edge("model/filter", format!("source/column/{}", column.name));
            }
        }
        let dimensions = definition
            .dimensions
            .iter()
            .zip(view.dimensions)
            .map(|(field, raw)| ("dimension", &field.value, raw));
        let measures = definition
            .measures
            .iter()
            .zip(view.measures)
            .map(|(field, raw)| ("measure", &field.value, raw));
        for (kind, value, raw) in dimensions.chain(measures) {
            let path = format!("{kind}/{}", raw.name);
            graph.expressions.insert(path.clone(), raw.expr);
            graph.fields.insert(
                path.clone(),
                Column {
                    name: raw.name,
                    data_type: value.data_type.tag(),
                    nullable: value.nullable,
                },
            );
            graph.edge(&path, "model/rows".into());
        }
        for field in &definition.dimensions {
            for column in field.value.expr.column_refs() {
                graph.edge(
                    &format!("dimension/{}", field.name),
                    format!("source/column/{}", column.name),
                );
            }
        }
        for measure in &definition.measures {
            let target = format!("measure/{}", measure.name);
            for column in &measure.columns {
                graph.edge(&target, format!("source/column/{column}"));
            }
            for reference in &measure.references {
                graph.edge(&target, format!("measure/{reference}"));
            }
        }
        Ok(graph)
    }

    pub fn trace_query(
        &self,
        graph: &mut Lineage,
        name: &str,
        text: &str,
    ) -> Result<(), CompileError> {
        crate::definition::check_name(name, "/queries/name")?;
        let compiled = self.compile(text)?;
        let statements = sql::parse_statements(text, Stage::QueryParse, "/query")?;
        let [Statement::Query(query)] = statements.as_slice() else {
            return Err(CompileError::internal("已绑定查询缺少语句"));
        };
        let SetExpr::Select(select) = query.body.as_ref() else {
            return Err(CompileError::internal("已绑定查询缺少投影"));
        };
        let root = format!("query/{name}");
        for (item, column) in select.projection.iter().zip(compiled.output_schema()) {
            let target = format!("{root}/output/{}", column.name);
            graph.references(&target, item, None);
            graph.edge(&root, target);
        }
        for (kind, expr) in [
            ("where", &select.selection),
            ("having", &select.having),
            ("qualify", &select.qualify),
        ] {
            if let Some(expr) = expr {
                let target = format!("{root}/{kind}");
                graph.references(&target, expr, (kind == "qualify").then_some(root.as_str()));
                graph.edge(&root, target);
            }
        }
        let group = format!("{root}/group");
        graph.references(&group, &select.group_by, None);
        if graph.dependencies.contains_key(&group) {
            graph.edge(&root, group);
        }
        if let Some(order) = &query.order_by {
            let target = format!("{root}/order");
            graph.references(&target, order, Some(&root));
            graph.edge(&root, target);
        }
        Ok(())
    }
}
