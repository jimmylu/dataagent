use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio_postgres::{Client, GenericClient};

use super::{
    CompileRequest, Deployment, Error, Publication, SELECT, Session, Snapshot, SourceBinding,
    parse, valid_name,
};
use crate::Reason;
use crate::store::valid_key;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Publish {
    revision: i64,
    expected_publication: i64,
    expected_binding_version: i64,
    #[serde(default)]
    reviewed: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rollback {
    publication: i64,
    expected_publication: i64,
    reason: String,
}

enum Intent {
    Publish(Publish),
    Rollback(Rollback),
}

struct Action<'request> {
    name: &'request str,
    key: &'request str,
    hash: Vec<u8>,
    expected: i64,
    intent: Intent,
}

impl<'request> Action<'request> {
    fn new(
        name: &'request str,
        key: &'request str,
        rollback: bool,
        bytes: &[u8],
    ) -> Result<Self, Error> {
        if !valid_name(name) || !valid_key(key) {
            return Err(Error::Invalid);
        }
        let (expected, intent, body) = if rollback {
            let target: Rollback = parse(bytes)?;
            if !valid_name(&target.reason)
                || target.publication < 1
                || target.publication >= target.expected_publication
            {
                return Err(Error::Invalid);
            }
            let body = serde_json::to_vec(&target);
            (target.expected_publication, Intent::Rollback(target), body)
        } else {
            let publish: Publish = parse(bytes)?;
            if publish.revision < 1 || publish.expected_binding_version < 1 {
                return Err(Error::Invalid);
            }
            let body = serde_json::to_vec(&publish);
            (publish.expected_publication, Intent::Publish(publish), body)
        };
        if !(0..i64::MAX).contains(&expected) {
            return Err(Error::Invalid);
        }
        let hash = Sha256::new()
            .chain_update(name)
            .chain_update(body.map_err(|_| Error::Invalid)?)
            .finalize()
            .to_vec();
        Ok(Self {
            name,
            key,
            hash,
            expected,
            intent,
        })
    }
}

struct Prepared<'binding> {
    epoch: i64,
    revision: i64,
    version: i64,
    hash: &'binding [u8],
    removed: Vec<String>,
}

const BINDING_HASH: &str = "SELECT fingerprint FROM metric.bindings
    WHERE workspace=$1 AND source_id=$2 AND source_version=$3 AND version=$4";

async fn generation(client: &impl GenericClient, workspace: &str) -> Result<i64, Error> {
    Ok(client
        .query_one(
            "SELECT count(*) FROM metric.revisions WHERE workspace=$1",
            &[&workspace],
        )
        .await?
        .try_get(0)?)
}

impl Session {
    async fn prior(
        &self,
        client: &Client,
        action: &Action<'_>,
    ) -> Result<Option<Publication>, Error> {
        let rollback = matches!(action.intent, Intent::Rollback(_));
        let lookup = format!(
            "{SELECT} AND p.actor=$2 AND (p.rollback_to IS NOT NULL)=$3 AND p.request_key=$4"
        );
        let row = client
            .query_opt(
                &lookup,
                &[
                    &self.principal.workspace,
                    &self.principal.actor,
                    &rollback,
                    &action.key,
                ],
            )
            .await?;
        let Some(row) = row else { return Ok(None) };
        if row.try_get::<_, &[u8]>(11)? != action.hash {
            return Err(Error::Conflict);
        }
        let publication = Publication::from_row(row)?;
        let previous = self.read(client, action.name, publication.revision).await?;
        self.verify_links(client, &previous.snapshot).await?;
        Ok(Some(publication))
    }

    async fn impact(
        &self,
        client: &mut Client,
        previous: &Publication,
        mut candidate: Snapshot,
        action: &Action<'_>,
    ) -> Result<(Snapshot, Vec<String>), Error> {
        let old = self
            .read(client, action.name, previous.revision)
            .await?
            .snapshot;
        self.verify_links(client, &old).await?;
        let permit = Arc::clone(&self.directory.planners)
            .try_acquire_owned()
            .map_err(|_| Error::Unavailable)?;
        let (candidate, mut report, removed) = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let removed = old
                .queries
                .iter()
                .filter(|query| candidate.query(&query.name).is_none())
                .map(|query| query.name.clone())
                .collect();
            let report = old.compare(&mut candidate)?;
            Ok::<_, Error>((candidate, report, removed))
        })
        .await
        .map_err(|_| Error::Unavailable)??;
        let transaction = client.transaction().await?;
        self.consumers(&transaction, &candidate, &mut report)
            .await?;
        transaction.commit().await?;
        if let Intent::Publish(input) = &action.intent {
            report.approve(input.reviewed)?;
        }
        Ok((candidate, removed))
    }

    pub async fn publish(
        &self,
        deployment: &Deployment,
        name: &str,
        key: &str,
        rollback: bool,
        bytes: &[u8],
        preflight: impl FnOnce(String, i64, i64, Vec<CompileRequest>) -> Result<(), Error>
        + Send
        + 'static,
    ) -> Result<Publication, Error> {
        self.authorize_managed(deployment)?;
        self.principal.model(name)?;
        let grants = &self.principal.managed;
        let allowed = if rollback {
            grants.rollback
        } else {
            grants.publish
        };
        if !allowed {
            return Err(Error::Forbidden);
        }
        let action = Action::new(name, key, rollback, bytes)?;
        let mut client = self.directory.connect().await?;
        if let Some(prior) = self.prior(&client, &action).await? {
            return Ok(prior);
        }
        if self.retired(&client, &[name]).await? {
            return Err(Error::Conflict);
        }
        let current = self.publication(&client, name, None).await?;
        if current.as_ref().map_or(0, |item| item.publication) != action.expected {
            return self.prior(&client, &action).await?.ok_or(Error::Conflict);
        }
        let (revision, version, previous) = match &action.intent {
            Intent::Rollback(target) => {
                self.check_publication(&client, name, target.publication)
                    .await?;
                let previous = self
                    .publication(&client, name, Some(target.publication))
                    .await?
                    .ok_or(Error::NotFound)?;
                (
                    previous.revision,
                    previous.binding_version,
                    Some(previous.fingerprint),
                )
            }
            Intent::Publish(input) => {
                if current.as_ref().is_some_and(|item| {
                    input.revision < item.revision
                        || (input.revision == item.revision
                            && input.expected_binding_version <= item.binding_version)
                }) {
                    return Err(Error::Conflict);
                }
                (input.revision, input.expected_binding_version, None)
            }
        };
        let workspace = deployment.workspace().to_owned();
        let epoch = generation(&client, &workspace).await?;
        let snapshot = self.read(&client, name, revision).await?.snapshot;
        self.verify_links(&client, &snapshot).await?;
        let [declared] = snapshot.sources.as_slice() else {
            return Err(Error::Binding);
        };
        let declared = deployment.binding(&declared.id, declared.version)?;
        self.authorize_source(declared)?;
        let stored = match &action.intent {
            Intent::Publish(input) => {
                if declared.fingerprints().keys().next_back()
                    != Some(&input.expected_binding_version)
                {
                    return Err(Error::Binding);
                }
                let source_id = declared.source_id().to_owned();
                let source_version = declared.version();
                let pinned = client
                    .query_opt(
                        BINDING_HASH,
                        &[
                            &workspace,
                            &source_id,
                            &source_version,
                            &input.expected_binding_version,
                        ],
                    )
                    .await?;
                pinned.map(|row| row.try_get(0)).transpose()?
            }
            Intent::Rollback(_) => previous,
        };
        let (source, hash) = deployment.verify(&snapshot, version, stored.as_deref())?;
        if snapshot.queries.is_empty() {
            return Err(Error::Policy(Reason::PolicyBlocked));
        }
        let (snapshot, removed) = match current {
            Some(previous) => {
                self.impact(&mut client, &previous, snapshot, &action)
                    .await?
            }
            None => (snapshot, Vec::new()),
        };
        let permit = Arc::clone(&self.directory.planners)
            .try_acquire_owned()
            .map_err(|_| Error::Unavailable)?;
        let source_id = source.source_id().to_owned();
        let source_version = source.version();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let requests = snapshot
                .queries
                .iter()
                .map(|query| snapshot.request(&query.sql))
                .collect::<Vec<_>>();
            preflight(source_id, source_version, version, requests)
        })
        .await
        .map_err(|_| Error::Unavailable)??;
        self.commit_publication(
            &mut client,
            deployment,
            source,
            &action,
            Prepared {
                epoch,
                revision,
                version,
                hash,
                removed,
            },
        )
        .await
    }

    async fn commit_publication(
        &self,
        client: &mut Client,
        deployment: &Deployment,
        source: &SourceBinding,
        action: &Action<'_>,
        prepared: Prepared<'_>,
    ) -> Result<Publication, Error> {
        let workspace = deployment.workspace().to_owned();
        let source_id = source.source_id().to_owned();
        let source_version = source.version();
        let Prepared {
            epoch,
            revision,
            version,
            hash,
            removed,
        } = prepared;
        let name = action.name;
        let (target, reason, reviewed) = match &action.intent {
            Intent::Publish(input) => (None, None, input.reviewed),
            Intent::Rollback(input) => (Some(input.publication), Some(&input.reason), false),
        };
        let transaction = client
            .build_transaction()
            .isolation_level(tokio_postgres::IsolationLevel::ReadCommitted)
            .start()
            .await?;
        transaction
            .query_one(
                "SELECT pg_advisory_xact_lock(hashtextextended($1, 39))",
                &[&workspace],
            )
            .await?;
        if self.retired(&transaction, &[name]).await?
            || generation(&transaction, &workspace).await? != epoch
            || self
                .publication(&transaction, name, None)
                .await?
                .map_or(0, |item| item.publication)
                != action.expected
        {
            transaction.rollback().await?;
            return self.prior(client, action).await?.ok_or(Error::Conflict);
        }
        if let Some(target) = target {
            self.check_publication(&transaction, name, target).await?;
        }
        let pin =
            "INSERT INTO metric.bindings(workspace,source_id,source_version,version,fingerprint)
            VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING";
        transaction
            .execute(
                pin,
                &[&workspace, &source_id, &source_version, &version, &hash],
            )
            .await?;
        let pinned = transaction
            .query_one(
                BINDING_HASH,
                &[&workspace, &source_id, &source_version, &version],
            )
            .await?;
        if pinned.try_get::<_, &[u8]>(0)? != hash {
            return Err(Error::Binding);
        }
        let number = action.expected + 1;
        let insert = "INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,
            actor,rollback_to,reason,reviewed,removed_queries,request_key,request_hash)
            VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14) ON CONFLICT DO NOTHING";
        let inserted = transaction
            .execute(
                insert,
                &[
                    &workspace,
                    &name,
                    &number,
                    &revision,
                    &source_id,
                    &source_version,
                    &version,
                    &self.principal.actor,
                    &target,
                    &reason,
                    &reviewed,
                    &removed,
                    &action.key,
                    &action.hash,
                ],
            )
            .await?;
        if inserted != 1 {
            transaction.rollback().await?;
            return self.prior(client, action).await?.ok_or(Error::Conflict);
        }
        let publication = self
            .publication(&transaction, name, Some(number))
            .await?
            .ok_or(Error::Unavailable)?;
        transaction.commit().await?;
        Ok(publication)
    }
}
