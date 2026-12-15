use std::collections::BTreeSet;

use metric_compiler::contract::{CompileRequest, MetricViewInput, Table};
use metric_compiler::{CompiledQuery, ModelInput, validate_model};

use super::Error;

mod permits;

#[derive(Clone, Copy, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    #[default]
    Items,
    OrderLines,
    AdEvents,
    CalendarEvents,
    TemporalEvents,
    PeriodSales,
    ActivityEvents,
    RollingEvents,
    StoreSales,
    StoreLines,
    InventorySnapshots,
}

pub(super) type Permit = (&'static str, CompiledQuery);

struct Group {
    definition: Option<&'static str>,
    queries: &'static [(&'static str, &'static str)],
}

impl Model {
    pub(super) fn approved(self) -> Result<(Table, Vec<Permit>), Error> {
        let (template, groups) = permits::manifest(self);
        let request = CompileRequest::from_json(template).map_err(|_| Error::Configuration)?;
        let approved = bind_groups(&request, groups)?;
        let [table]: [Table; 1] = request
            .catalog
            .tables
            .try_into()
            .map_err(|_| Error::Configuration)?;
        Ok((table, approved))
    }
}

fn bind_groups(request: &CompileRequest, groups: &[Group]) -> Result<Vec<Permit>, Error> {
    if groups.is_empty() {
        return Err(Error::Configuration);
    }
    let mut ids = BTreeSet::new();
    let mut permits: Vec<Permit> = Vec::new();
    for group in groups {
        if group.queries.is_empty() {
            return Err(Error::Configuration);
        }
        let variant = group.definition.map(|definition| MetricViewInput {
            name: request.metric_view.name.clone(),
            definition: definition.into(),
        });
        let model = validate_model(ModelInput {
            metric_view: variant.as_ref().unwrap_or(&request.metric_view),
            ..request.into()
        })
        .map_err(|_| Error::Configuration)?;
        for &(id, sql) in group.queries {
            if id.trim().is_empty() || !ids.insert(id) {
                return Err(Error::Configuration);
            }
            let plan = model.compile(sql).map_err(|_| Error::Configuration)?;
            if permits
                .iter()
                .any(|(_, prior)| prior.logical_plan() == plan.logical_plan())
            {
                return Err(Error::Configuration);
            }
            permits.push((id, plan));
        }
    }
    Ok(permits)
}

#[test]
fn rejects_duplicate_permits() -> Result<(), Error> {
    let request = CompileRequest::from_json(include_bytes!("items.json"))
        .map_err(|_| Error::Configuration)?;
    const FIRST: &str = "SELECT MEASURE(total) AS amount FROM sales_metrics";
    const SECOND: &str = "SELECT MEASURE(total) AS sales FROM sales_metrics";
    for queries in [
        &[][..],
        &[("same", FIRST), ("same", SECOND)],
        &[
            ("one", FIRST),
            ("two", "select measure(total) as amount from sales_metrics"),
        ],
        &[("", FIRST)],
    ] {
        assert!(matches!(
            bind_groups(
                &request,
                &[Group {
                    definition: None,
                    queries
                }]
            ),
            Err(Error::Configuration)
        ));
    }
    assert!(matches!(
        bind_groups(&request, &[]),
        Err(Error::Configuration)
    ));
    for (definition, queries) in [
        (Some("invalid"), &[("two", SECOND)][..]),
        (None, &[("one", SECOND)]),
        (None, &[("two", FIRST)]),
    ] {
        let groups = [
            Group {
                definition: None,
                queries: &[("one", FIRST)],
            },
            Group {
                definition,
                queries,
            },
        ];
        assert!(matches!(
            bind_groups(&request, &groups),
            Err(Error::Configuration)
        ));
    }
    Ok(())
}
