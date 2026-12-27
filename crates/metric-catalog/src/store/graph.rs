use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

use metric_compiler::{contract::Table, lineage::Lineage};
use serde::Serialize;
use serde_json::json;
use tokio_postgres::{GenericClient, IsolationLevel, Transaction};

use crate::change::Consumer;
use crate::snapshot::Reference;
use crate::{Draft, Error, MAX_REQUEST_BYTES, Report, Session, Snapshot};

const MAX_VISITS: usize = 128;
const MAX_DEPTH: usize = 16;

#[derive(Serialize)]
pub struct VersionLineage {
    name: String,
    revision: i64,
    graph: Lineage,
    upstream: Vec<Mapping>,
}

#[derive(Serialize)]
struct Mapping {
    #[serde(flatten)]
    source: Reference,
    table: Table,
}

fn bounded<T: Serialize>(value: T) -> Result<T, Error> {
    if serde_json::to_vec(&value)
        .map_err(|_| Error::Unavailable)?
        .len()
        > MAX_REQUEST_BYTES
    {
        return Err(Error::TooLarge);
    }
    Ok(value)
}

fn budget(visits: usize, depth: usize) -> Result<(), Error> {
    if visits > MAX_VISITS || depth > MAX_DEPTH {
        return Err(Error::TooLarge);
    }
    Ok(())
}

pub(super) async fn check_heads(
    transaction: &Transaction<'_>,
    snapshot: &Snapshot,
) -> Result<(), Error> {
    let root = &snapshot.metric_view.name;
    let mut pending: Vec<_> = snapshot
        .links()
        .map(|(_, target, _)| (target.model.clone(), 1))
        .collect();
    let mut visits = pending.len();
    while let Some((name, depth)) = pending.pop() {
        budget(visits, depth)?;
        if &name == root {
            return Err(Error::Model);
        }
        let row = transaction
            .query_one(
                "SELECT ARRAY(SELECT item->'upstream'->>'model'
             FROM jsonb_array_elements(snapshot::jsonb->'sources') item WHERE item ? 'upstream')
             FROM metric.revisions WHERE workspace=$1 AND name=$2 ORDER BY revision DESC LIMIT 1",
                &[&snapshot.workspace, &name],
            )
            .await?;
        let parents: Vec<String> = row.try_get(0)?;
        visits += parents.len();
        pending.extend(parents.into_iter().map(|parent| (parent, depth + 1)));
    }
    Ok(())
}

impl Session {
    pub(super) async fn verify_links(
        &self,
        client: &impl GenericClient,
        snapshot: &Snapshot,
    ) -> Result<(), Error> {
        let mut targets = Vec::new();
        let enqueue = |targets: &mut Vec<_>, path: Vec<String>, current: &Snapshot| {
            for (_, target, table) in current.links() {
                targets.push((path.clone(), target.clone(), table.columns.clone()));
            }
        };
        enqueue(
            &mut targets,
            vec![snapshot.metric_view.name.clone()],
            snapshot,
        );
        let mut visits = 0;
        while let Some((mut path, target, columns)) = targets.pop() {
            self.principal
                .model(&target.model)
                .map_err(|_| Error::Forbidden)?;
            visits += 1;
            budget(visits + targets.len(), path.len())?;
            if path.contains(&target.model) {
                return Err(Error::Model);
            }
            let parent = self
                .read(client, &target.model, target.revision)
                .await
                .map_err(|error| match error {
                    Error::NotFound | Error::NotAuthorized => Error::Model,
                    other => other,
                })?;
            if !parent
                .snapshot
                .query(&target.query)
                .is_some_and(|query| query.schema == columns)
            {
                return Err(Error::Model);
            }
            path.push(target.model);
            enqueue(&mut targets, path, &parent.snapshot);
        }
        Ok(())
    }

    pub async fn lineage(&self, name: &str, revision: i64) -> Result<VersionLineage, Error> {
        let snapshot = self.show(name, revision).await?.snapshot;
        let permit = Arc::clone(&self.directory.planners)
            .try_acquire_owned()
            .map_err(|_| Error::Unavailable)?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            bounded(VersionLineage {
                name: snapshot.metric_view.name.clone(),
                revision,
                graph: snapshot.graph()?,
                upstream: snapshot
                    .links()
                    .map(|(source, _, table)| Mapping {
                        source: source.clone(),
                        table: table.clone(),
                    })
                    .collect(),
            })
        })
        .await
        .map_err(|_| Error::Unavailable)?
    }

    pub async fn check(&self, name: &str, bytes: &[u8]) -> Result<Report, Error> {
        self.principal.definition(name)?;
        if !self.principal.write {
            return Err(Error::Forbidden);
        }
        let draft = Draft::parse(bytes)?;
        let head = draft.expected_head;
        if draft.name != name || head < 1 {
            return Err(Error::Invalid);
        }
        let mut client = self.directory.connect().await?;
        let transaction = client
            .build_transaction()
            .read_only(true)
            .isolation_level(IsolationLevel::RepeatableRead)
            .start()
            .await?;
        let latest = transaction.query_one(
            "SELECT coalesce(max(revision),0) FROM metric.revisions WHERE workspace=$1 AND name=$2",
            &[&self.principal.workspace, &name],
        ).await?;
        if latest.try_get::<_, i64>(0)? != head {
            return Err(Error::Conflict);
        }
        let previous = self.read(&transaction, name, head).await?.snapshot;
        self.verify_links(&transaction, &previous).await?;
        let registered = self.registered_tables(&transaction, &draft).await?;
        let directory = Arc::clone(&self.directory);
        let principal = Arc::clone(&self.principal);
        let permit = Arc::clone(&directory.planners)
            .try_acquire_owned()
            .map_err(|_| Error::Unavailable)?;
        let (candidate, mut report) = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let mut candidate = directory.prepare_with(&principal, draft, registered)?;
            let report = previous.compare(&mut candidate)?;
            Ok::<_, Error>((candidate, report))
        })
        .await
        .map_err(|_| Error::Unavailable)??;
        report.baseline = head;
        for (id, version, table) in candidate.contracts() {
            if crate::valid_id(id) {
                continue;
            }
            if let Some(row) = transaction.query_opt(
                "SELECT table_contract FROM metric.source_versions WHERE workspace=$1 AND source_id=$2 AND version=$3",
                &[&self.principal.workspace, &id, &version],
            ).await? && row.try_get::<_, &str>(0)? != serde_json::to_string(table).map_err(|_| Error::Unavailable)? {
                return Err(Error::Conflict);
            }
        }
        self.verify_links(&transaction, &candidate).await?;
        self.ensure_active(&transaction, &candidate).await?;
        check_heads(&transaction, &candidate).await?;
        self.consumers(&transaction, &candidate, &mut report)
            .await?;
        transaction.commit().await?;
        bounded(report)
    }

    pub(super) async fn consumers(
        &self,
        transaction: &Transaction<'_>,
        candidate: &Snapshot,
        report: &mut Report,
    ) -> Result<(), Error> {
        let mut queue = VecDeque::from([(candidate.metric_view.name.clone(), None, 0)]);
        let consumers = format!(
            "SELECT name,revision FROM metric.revisions r
             WHERE workspace=$1 AND (snapshot::jsonb -> 'sources') @> $2::text::jsonb
             {} ORDER BY name,revision LIMIT $3",
            self.active_filter()
        );
        let mut visited = BTreeSet::new();
        let mut visits = 0;
        while let Some((name, pinned, depth)) = queue.pop_front() {
            let mut target = json!({"model":name});
            if let Some(revision) = pinned {
                target["revision"] = json!(revision);
            }
            let pattern = json!([{"upstream":target}]).to_string();
            let rows = transaction
                .query(
                    &consumers,
                    &[&candidate.workspace, &pattern, &((MAX_VISITS + 1) as i64)],
                )
                .await?;
            if !rows.is_empty() {
                budget(visits + rows.len(), depth + 1)?;
            }
            for row in rows {
                let model: String = row.try_get(0)?;
                self.principal.model(&model).map_err(|_| Error::Forbidden)?;
                let revision: i64 = row.try_get(1)?;
                let child = self.read(transaction, &model, revision).await?.snapshot;
                self.verify_links(transaction, &child).await?;
                for (source, upstream, table) in child.links() {
                    if upstream.model != name
                        || pinned.is_some_and(|number| upstream.revision != number)
                    {
                        continue;
                    }
                    visits += 1;
                    budget(visits, depth + 1)?;
                    report.consumer(Consumer {
                        model: model.clone(),
                        revision,
                        source: source.id.clone(),
                        upstream: upstream.clone(),
                        contract_matches: pinned.is_some()
                            || candidate
                                .query(&upstream.query)
                                .is_some_and(|query| query.schema == table.columns),
                    });
                }
                if visited.insert((model.clone(), revision)) {
                    queue.push_back((model, Some(revision), depth + 1));
                }
            }
        }
        Ok(())
    }
}
