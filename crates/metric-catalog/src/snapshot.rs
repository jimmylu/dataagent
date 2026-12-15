use std::collections::BTreeSet;

use metric_compiler::contract::{
    Catalog, Column, MetricViewInput, SEMANTIC_PROFILE, object, objects,
};
use metric_compiler::{ModelInput, validate_model};
use serde::{Deserialize, Serialize};

use super::{Directory, Error, MAX_REQUEST_BYTES, Principal, valid_name};

const FORMAT: u32 = 1;
const COMPILER: &str = concat!("metric-compiler/", env!("CARGO_PKG_VERSION"), "/038");

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    pub name: String,
    pub expected_head: i64,
    definition: String,
    #[serde(deserialize_with = "objects")]
    sources: Vec<Reference>,
    #[serde(deserialize_with = "objects")]
    queries: Vec<Query>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    id: String,
    version: i64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Query {
    name: String,
    sql: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Registered {
    name: String,
    sql: String,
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
    sources: Vec<Reference>,
    pub catalog: Catalog,
    pub queries: Vec<Registered>,
}

impl Draft {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_REQUEST_BYTES {
            return Err(Error::TooLarge);
        }
        let mut parser = serde_json::Deserializer::from_slice(bytes);
        let draft: Self = object(&mut parser).map_err(|_| Error::Invalid)?;
        parser.end().map_err(|_| Error::Invalid)?;
        if !valid_name(&draft.name)
            || !(0..i64::MAX).contains(&draft.expected_head)
            || !(1..=16).contains(&draft.sources.len())
            || draft.queries.len() > 16
            || draft
                .sources
                .iter()
                .any(|source| !valid_name(&source.id) || source.version < 1)
        {
            return Err(Error::Invalid);
        }
        Ok(draft)
    }
}

impl Principal {
    fn authorize(&self, sources: &[Reference]) -> Result<(), Error> {
        if sources
            .iter()
            .all(|source| self.sources.contains(&source.id))
        {
            Ok(())
        } else {
            Err(Error::Forbidden)
        }
    }
}

impl Directory {
    pub(super) fn snapshot(&self, principal: &Principal, draft: Draft) -> Result<Snapshot, Error> {
        principal.authorize(&draft.sources)?;
        let mut tables = Vec::new();
        let mut ids = BTreeSet::new();
        for source in &draft.sources {
            if !ids.insert(&source.id) {
                return Err(Error::Invalid);
            }
            let key = (
                principal.workspace.clone(),
                source.id.clone(),
                source.version,
            );
            tables.push(self.sources.get(&key).ok_or(Error::Model)?.clone());
        }
        let mut snapshot = Snapshot {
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
        };
        snapshot.validate()?;
        Ok(snapshot)
    }
}

impl Snapshot {
    pub fn contracts(
        &self,
    ) -> impl Iterator<Item = (&str, i64, &metric_compiler::contract::Table)> {
        self.sources
            .iter()
            .zip(&self.catalog.tables)
            .map(|(source, table)| (source.id.as_str(), source.version, table))
    }

    pub fn check_access(&self, principal: &Principal) -> Result<(), Error> {
        principal.authorize(&self.sources)
    }

    pub fn validate(&mut self) -> Result<(), Error> {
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
        for query in &mut self.queries {
            if !valid_name(&query.name) || !names.insert(&query.name) {
                return Err(Error::Invalid);
            }
            let compiled = model.compile(&query.sql).map_err(|_| Error::Model)?;
            query.schema = compiled.output_schema().to_vec();
        }
        Ok(())
    }
}
