use super::{BoundSource, Catalog, CompileError, SourcePlan};
use crate::lineage::Lineage;

impl BoundSource {
    pub(crate) fn trace(
        &self,
        path: &str,
        catalog: &Catalog,
        graph: &mut Lineage,
    ) -> Result<(), CompileError> {
        let rows = format!("{path}/rows");
        match &self.plan {
            SourcePlan::Table(index) => {
                let table = &catalog.tables[*index];
                graph.tables.insert(path.into(), table.name.clone());
                graph.edge(&rows, format!("table/{}/rows", table.name));
                for column in &table.columns {
                    graph.edge(
                        &format!("{path}/column/{}", column.name),
                        format!("table/{}/column/{}", table.name, column.name),
                    );
                }
            }
            SourcePlan::Union {
                left,
                right,
                distinct,
            } => {
                for (side, branch) in [("left", left), ("right", right)] {
                    let input = format!("{path}/{side}");
                    branch.trace(&input, catalog, graph)?;
                    graph.edge(&rows, format!("{input}/rows"));
                    for (output, field) in self.schema.fields().iter().zip(branch.schema.fields()) {
                        let column = format!("{input}/column/{}", field.name());
                        if *distinct {
                            graph.edge(&rows, column.clone());
                        }
                        graph.edge(&format!("{path}/column/{}", output.name()), column);
                    }
                }
            }
            SourcePlan::Select(select) => {
                select
                    .input
                    .source
                    .trace(&format!("{path}/left"), catalog, graph)?;
                graph.edge(&rows, format!("{path}/left/rows"));
                if let Some(join) = &select.join {
                    join.right
                        .source
                        .trace(&format!("{path}/right"), catalog, graph)?;
                    graph.edge(&rows, format!("{path}/right/rows"));
                    graph.edge(&rows, format!("{path}/left/column/{}", join.left_key));
                    graph.edge(&rows, format!("{path}/right/column/{}", join.right_key));
                }
                let projections = self
                    .schema
                    .fields()
                    .iter()
                    .zip(&select.projection)
                    .map(|(field, expr)| (format!("{path}/column/{}", field.name()), expr));
                for (target, expr) in
                    projections.chain(select.filter.as_ref().map(|expr| (rows, expr)))
                {
                    for column in expr.column_refs() {
                        let qualifier = column.relation.as_ref().map(|relation| relation.table());
                        let side = if qualifier == Some(&select.input.qualifier) {
                            "left"
                        } else if select
                            .join
                            .as_ref()
                            .is_some_and(|join| qualifier == Some(&join.right.qualifier))
                        {
                            "right"
                        } else {
                            return Err(CompileError::internal("来源列缺少关系实例"));
                        };
                        graph.edge(&target, format!("{path}/{side}/column/{}", column.name));
                    }
                }
            }
        }
        Ok(())
    }
}
