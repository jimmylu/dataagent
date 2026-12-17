use std::collections::{BTreeMap, BTreeSet};

use metric_compiler::contract::{
    Catalog, Column, MetricViewInput, SEMANTIC_PROFILE, Table, object, objects,
};
use metric_compiler::{ModelInput, ValidatedModel, validate_model};
use serde::{Deserialize, Serialize};

use super::{Directory, Error, MAX_REQUEST_BYTES, Principal, valid_id, valid_name};

const FORMAT: u32 = 1;
const COMPILER: &str = concat!("metric-compiler/", env!("CARGO_PKG_VERSION"), "/038");

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    pub name: String,
    pub expected_head: i64,
    pub definition: String,
    #[serde(deserialize_with = "objects")]
    pub sources: Vec<Reference>,
    #[serde(deserialize_with = "objects")]
    pub queries: Vec<Query>,
}

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reference {
    pub id: String,
    pub version: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "upstream"
    )]
    pub upstream: Option<Upstream>,
}

fn upstream<'de, Data: serde::Deserializer<'de>>(
    data: Data,
) -> Result<Option<Upstream>, Data::Error> {
    object(data).map(Some)
}

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Upstream {
    pub model: String,
    pub revision: i64,
    pub query: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Query {
    name: String,
    sql: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Registered {
    pub name: String,
    pub sql: String,
    pub schema: Vec<Column>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    format: u32,
    compiler: String,
    pub workspace: String,
    pub actor: String,
    input_dialect: String,
    semantic_profile: String,
    pub metric_view: MetricViewInput,
    pub sources: Vec<Reference>,
    pub catalog: Catalog,
    pub queries: Vec<Registered>,
}

impl Draft {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        super::parse_request::<Self>(bytes)?.validate()
    }

    pub fn validate(self) -> Result<Self, Error> {
        if !valid_name(&self.name)
            || !(0..i64::MAX).contains(&self.expected_head)
            || !(1..=16).contains(&self.sources.len())
            || self.queries.len() > 16
            || self.sources.iter().any(|source| {
                let registered = valid_id(&source.id);
                (!registered && (!valid_name(&source.id) || source.relation.is_some()))
                    || (registered && source.upstream.is_some())
                    || source.relation.as_ref().is_some_and(|name| {
                        name.split('.').count() != 3 || !name.split('.').all(valid_name)
                    })
                    || source.version < 1
                    || source.upstream.as_ref().is_some_and(|target| {
                        !valid_name(&target.model)
                            || target.revision < 1
                            || !valid_name(&target.query)
                    })
            })
        {
            return Err(Error::Invalid);
        }
        Ok(self)
    }
}

impl Principal {
    pub(super) fn authorize(&self, sources: &[Reference]) -> Result<(), Error> {
        let granted = |source: &Reference| {
            let reference = self.access.as_ref().is_some_and(|access| {
                access
                    .objects
                    .iter()
                    .any(|grant| grant.reference && grant.id == source.id)
            });
            if valid_id(&source.id) {
                reference
            } else {
                reference || self.sources.contains(&source.id)
            }
        };
        if sources.iter().all(granted) {
            Ok(())
        } else {
            Err(Error::Forbidden)
        }
    }
}

impl Directory {
    #[cfg(test)]
    pub(super) fn snapshot(&self, principal: &Principal, draft: Draft) -> Result<Snapshot, Error> {
        let mut snapshot = self.prepare(principal, draft)?;
        snapshot.validate()?;
        Ok(snapshot)
    }

    #[cfg(test)]
    pub(super) fn prepare(&self, principal: &Principal, draft: Draft) -> Result<Snapshot, Error> {
        self.prepare_with(principal, draft, BTreeMap::new())
    }

    pub(super) fn prepare_with(
        &self,
        principal: &Principal,
        draft: Draft,
        mut registered: BTreeMap<String, Table>,
    ) -> Result<Snapshot, Error> {
        principal.authorize(&draft.sources)?;
        let mut tables = Vec::new();
        let mut ids = BTreeSet::new();
        for source in &draft.sources {
            if !ids.insert(&source.id) {
                return Err(Error::Invalid);
            }
            if let Some(table) = registered.remove(&source.id) {
                tables.push(table);
                continue;
            }
            let key = (
                principal.workspace.clone(),
                source.id.clone(),
                source.version,
            );
            tables.push(self.sources.get(&key).ok_or(Error::Model)?.clone());
        }
        Ok(Snapshot {
            format: FORMAT,
            compiler: COMPILER.to_owned(),
            workspace: principal.workspace.clone(),
            actor: principal.actor.clone(),
            input_dialect: "postgresql".into(),
            semantic_profile: SEMANTIC_PROFILE.into(),
            metric_view: MetricViewInput {
                name: draft.name,
                definition: draft.definition,
            },
            sources: draft.sources,
            catalog: Catalog { tables },
            queries: draft
                .queries
                .into_iter()
                .map(|query| Registered {
                    name: query.name,
                    sql: query.sql,
                    schema: Vec::new(),
                })
                .collect(),
        })
    }
}

impl Snapshot {
    pub fn links(&self) -> impl Iterator<Item = (&Reference, &Upstream, &Table)> {
        self.sources
            .iter()
            .zip(&self.catalog.tables)
            .filter_map(|(source, table)| Some((source, source.upstream.as_ref()?, table)))
    }

    pub fn query(&self, name: &str) -> Option<&Registered> {
        self.queries.iter().find(|query| query.name == name)
    }

    pub fn contracts(&self) -> impl Iterator<Item = (&str, i64, &Table)> {
        self.sources
            .iter()
            .zip(&self.catalog.tables)
            .map(|(source, table)| (source.id.as_str(), source.version, table))
    }

    pub fn check_access(&self, principal: &Principal) -> Result<(), Error> {
        principal.authorize(&self.sources)
    }

    pub fn check_size(&self) -> Result<(), Error> {
        if self.format != FORMAT
            || self.compiler != COMPILER
            || self.sources.len() != self.catalog.tables.len()
        {
            return Err(Error::Unavailable);
        }
        if serde_json::to_vec(self)
            .map_err(|_| Error::Unavailable)?
            .len()
            > MAX_REQUEST_BYTES
        {
            return Err(Error::TooLarge);
        }
        Ok(())
    }

    pub fn model(&self) -> Result<ValidatedModel<'_>, Error> {
        self.check_size()?;
        let model = validate_model(ModelInput {
            input_dialect: &self.input_dialect,
            semantic_profile: &self.semantic_profile,
            metric_view: &self.metric_view,
            catalog: &self.catalog,
        })
        .map_err(|_| Error::Model)?;
        if model.referenced_tables().len() != self.sources.len() {
            return Err(Error::Model);
        }
        let mut names = BTreeSet::new();
        for query in &self.queries {
            if !valid_name(&query.name) || !names.insert(&query.name) {
                return Err(Error::Invalid);
            }
        }
        Ok(model)
    }

    pub fn validate(&mut self) -> Result<(), Error> {
        let model = self.model()?;
        let schemas = self
            .queries
            .iter()
            .map(|query| {
                model
                    .compile(&query.sql)
                    .map(|compiled| compiled.output_schema().to_vec())
                    .map_err(|_| Error::Model)
            })
            .collect::<Result<Vec<_>, _>>()?;
        drop(model);
        for (query, schema) in self.queries.iter_mut().zip(schemas) {
            query.schema = schema;
        }
        self.check_size()
    }
}
