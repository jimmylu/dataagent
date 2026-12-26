use std::collections::{BTreeMap, BTreeSet, VecDeque};

use metric_compiler::lineage::Lineage;
use serde::Serialize;

use crate::snapshot::Upstream;
use crate::{Error, Snapshot};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
enum Verdict {
    Compatible,
    Review,
    Breaking,
}

#[derive(Serialize)]
struct Change {
    verdict: Verdict,
    reason: &'static str,
}

#[derive(Serialize)]
struct QueryImpact {
    name: String,
    old_sql_valid: bool,
    path: Vec<String>,
}

#[derive(Serialize)]
pub(crate) struct Consumer {
    pub model: String,
    pub revision: i64,
    pub source: String,
    pub upstream: Upstream,
    pub contract_matches: bool,
}

#[derive(Serialize)]
pub struct Report {
    pub(crate) baseline: i64,
    verdict: Verdict,
    changes: BTreeMap<String, Change>,
    affected_queries: Vec<QueryImpact>,
    downstream: Vec<Consumer>,
    external_sql: &'static str,
}

impl Report {
    pub(crate) fn approve(&self, reviewed: bool) -> Result<(), Error> {
        match self.verdict {
            Verdict::Breaking => Err(Error::Breaking),
            Verdict::Review if !reviewed => Err(Error::Review),
            _ => Ok(()),
        }
    }

    fn record(&mut self, path: &str, verdict: Verdict, reason: &'static str) {
        self.verdict = self.verdict.max(verdict);
        self.changes.insert(path.into(), Change { verdict, reason });
    }

    pub(crate) fn consumer(&mut self, consumer: Consumer) {
        if !consumer.contract_matches {
            self.verdict = Verdict::Breaking;
        }
        self.downstream.push(consumer);
    }

    fn path(&self, graph: &Lineage, root: &str) -> Option<Vec<String>> {
        let mut queue = VecDeque::from([vec![root.to_owned()]]);
        let mut visited = BTreeSet::new();
        while let Some(path) = queue.pop_front() {
            let node = path.last()?;
            if !visited.insert(node.clone()) {
                continue;
            }
            if node != root && self.changes.contains_key(node) {
                return Some(path);
            }
            if let Some(inputs) = graph.dependencies.get(node) {
                for input in inputs {
                    let mut next = path.clone();
                    next.push(input.clone());
                    queue.push_back(next);
                }
            }
        }
        None
    }
}

impl Snapshot {
    pub(crate) fn graph(&self) -> Result<Lineage, Error> {
        let model = self.model()?;
        let mut graph = model.lineage().map_err(|_| Error::Model)?;
        for query in &self.queries {
            model
                .trace_query(&mut graph, &query.name, &query.sql)
                .map_err(|_| Error::Model)?;
        }
        Ok(graph)
    }

    pub(crate) fn compare(&self, candidate: &mut Snapshot) -> Result<Report, Error> {
        let before = self.graph()?;
        let model = candidate.model()?;
        let after = model.lineage().map_err(|_| Error::Model)?;
        let mut report = Report {
            baseline: 0,
            verdict: Verdict::Compatible,
            changes: BTreeMap::new(),
            affected_queries: Vec::new(),
            downstream: Vec::new(),
            external_sql: "unknown",
        };
        if self.sources != candidate.sources
            || before.expressions["source"] != after.expressions["source"]
        {
            report.record("source/rows", Verdict::Review, "source_changed");
        }
        if before.expressions.get("model/filter") != after.expressions.get("model/filter") {
            report.record("model/rows", Verdict::Review, "filter_changed");
        }
        for (key, column) in &before.fields {
            match after.fields.get(key) {
                None => report.record(key, Verdict::Breaking, "removed"),
                Some(next) if column != next => {
                    report.record(key, Verdict::Breaking, "contract_changed")
                }
                Some(_) if before.expressions[key] != after.expressions[key] => {
                    report.record(key, Verdict::Review, "expression_changed")
                }
                _ => {}
            }
        }
        for key in after
            .fields
            .keys()
            .filter(|key| !before.fields.contains_key(*key))
        {
            report.record(key, Verdict::Compatible, "added");
        }
        let mut schemas = Vec::new();
        for query in &candidate.queries {
            let path = format!("query/{}", query.name);
            let previous = self.query(&query.name);
            let schema = match model.compile(&query.sql) {
                Ok(compiled) => compiled.output_schema().to_vec(),
                Err(_) => {
                    report.record(&path, Verdict::Breaking, "invalid_candidate_sql");
                    schemas.push(Vec::new());
                    continue;
                }
            };
            match previous {
                None => report.record(&path, Verdict::Compatible, "added"),
                Some(old) if old.schema != schema => {
                    report.record(&path, Verdict::Breaking, "contract_changed")
                }
                Some(old) if old.sql != query.sql => {
                    report.record(&path, Verdict::Review, "sql_changed")
                }
                _ => {}
            }
            schemas.push(schema);
        }
        for query in &self.queries {
            let root = format!("query/{}", query.name);
            let recompiled = model.compile(&query.sql);
            let path = report.path(&before, &root);
            if candidate.query(&query.name).is_none() {
                report.record(&root, Verdict::Breaking, "removed");
            } else if let Ok(compiled) = &recompiled {
                if compiled.output_schema() != query.schema {
                    report.record(&root, Verdict::Breaking, "old_contract_changed");
                }
            } else {
                report.record(&root, Verdict::Breaking, "invalid_old_sql");
            }
            if path.is_some() || report.changes.contains_key(&root) {
                report.affected_queries.push(QueryImpact {
                    name: query.name.clone(),
                    old_sql_valid: recompiled.is_ok(),
                    path: path.unwrap_or_else(|| vec![root]),
                });
            }
        }
        drop(model);
        for (query, schema) in candidate.queries.iter_mut().zip(schemas) {
            query.schema = schema;
        }
        candidate.check_size()?;
        Ok(report)
    }
}
