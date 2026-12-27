use std::collections::BTreeSet;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_postgres::{Client, GenericClient, Transaction};

use super::{Deployment, Directory, Error, Session, parse};
use crate::Reason;

pub struct Lease {
    client: Client,
    pending: Mutex<BTreeSet<String>>,
}

impl Lease {
    pub(super) async fn acquire(
        directory: &Directory,
        deployment: &Deployment,
        client: Client,
    ) -> Result<Self, Error> {
        if !client
            .query_one("SELECT pg_try_advisory_lock(41001)", &[])
            .await?
            .try_get::<_, bool>(0)?
        {
            return Err(Error::Unavailable);
        }
        let rows = client
            .query(
                "SELECT query_id,name,source_id FROM metric.query_state WHERE workspace=$1
             AND state IN ('admitted','running','cancelling','pending_review')",
                &[&deployment.workspace],
            )
            .await?;
        let mut pending = BTreeSet::new();
        for row in rows {
            let model: &str = row.try_get(1)?;
            let source: &str = row.try_get(2)?;
            let Ok(binding) = deployment.by_source_id(source) else {
                return Err(Error::Unavailable);
            };
            if !directory.identities.values().any(|principal| {
                principal.workspace == deployment.workspace
                    && principal.managed.recover
                    && principal.sources.contains(binding.reference())
                    && principal.model(model).is_ok()
            }) {
                return Err(Error::Unavailable);
            }
            pending.insert(row.try_get(0)?);
        }
        Ok(Self {
            client,
            pending: Mutex::new(pending),
        })
    }

    pub fn blocked(&self) -> bool {
        self.client.is_closed()
            || self
                .pending
                .lock()
                .map_or(true, |pending| !pending.is_empty())
    }

    pub fn pending_review(&self) -> Result<Vec<String>, Error> {
        Ok(self
            .pending
            .lock()
            .map_err(|_| Error::Unavailable)?
            .iter()
            .take(100)
            .cloned()
            .collect())
    }

    fn pending(&self, id: &str) -> Result<bool, Error> {
        Ok(self
            .pending
            .lock()
            .map_err(|_| Error::Unavailable)?
            .contains(id))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Failed,
    Cancelled,
    Unconfirmed,
}

#[derive(Serialize)]
pub struct QueryStatus {
    query_id: String,
    model: String,
    publication: i64,
    revision: i64,
    binding_version: i64,
    state: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Revoke {
    publication: i64,
    reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    reason: String,
}

impl Session {
    async fn transition<'client>(
        &self,
        client: &'client mut Client,
    ) -> Result<Transaction<'client>, Error> {
        let transaction = client.transaction().await?;
        transaction
            .query_one(
                "SELECT pg_advisory_xact_lock(hashtextextended($1,39))",
                &[&self.principal.workspace],
            )
            .await?;
        Ok(transaction)
    }

    pub(super) async fn check_publication(
        &self,
        client: &impl GenericClient,
        model: &str,
        publication: i64,
    ) -> Result<(), Error> {
        if client
            .query_opt(
                "SELECT 1 FROM metric.events WHERE workspace=$1 AND name=$2
            AND publication=$3 AND action='revoke' AND outcome='accepted'",
                &[&self.principal.workspace, &model, &publication],
            )
            .await?
            .is_some()
        {
            return Err(Error::Forbidden);
        }
        Ok(())
    }

    async fn lookup(
        &self,
        client: &impl GenericClient,
        deployment: &Deployment,
        id: &str,
        delegate: bool,
    ) -> Result<QueryStatus, Error> {
        self.authorize_managed(deployment)?;
        if !self.principal.managed.execute {
            return Err(Error::Forbidden);
        }
        let sources = deployment.source_ids();
        let row = client
            .query_opt(
                "SELECT name,publication,revision,binding_version,state,source_id
            FROM metric.query_state WHERE workspace=$1 AND query_id=$2 AND source_id=ANY($3)
            AND (actor=$4 OR $5)",
                &[
                    &deployment.workspace,
                    &id,
                    &sources,
                    &self.principal.actor,
                    &(delegate && self.principal.managed.cancel_others),
                ],
            )
            .await?
            .ok_or(Error::NotFound)?;
        let model: String = row.try_get(0)?;
        self.principal.model(&model)?;
        let source: &str = row.try_get(5)?;
        self.authorize_source(deployment.by_source_id(source)?)?;
        Ok(QueryStatus {
            query_id: id.into(),
            model,
            publication: row.try_get(1)?,
            revision: row.try_get(2)?,
            binding_version: row.try_get(3)?,
            state: row.try_get(4)?,
        })
    }

    pub async fn status(
        &self,
        deployment: &Deployment,
        lease: &Lease,
        id: &str,
        active: bool,
    ) -> Result<QueryStatus, Error> {
        let client = self.directory.connect().await?;
        let mut status = self.lookup(&client, deployment, id, false).await?;
        if lease.pending(id)?
            || (!active && matches!(status.state.as_str(), "running" | "admitted" | "cancelling"))
        {
            status.state = "pending_review".into();
        }
        Ok(status)
    }

    async fn mark(
        &self,
        transaction: &Transaction<'_>,
        id: &str,
        action: &str,
        reason: Option<&str>,
    ) -> Result<(), Error> {
        let inserted = transaction.execute("INSERT INTO metric.events(workspace,actor,action,outcome,
            name,revision,publication,source_id,source_version,binding_version,query_id,reason)
            SELECT workspace,$3,$4,'accepted',name,revision,publication,source_id,source_version,binding_version,query_id,$5
            FROM metric.query_state WHERE workspace=$1 AND query_id=$2 ON CONFLICT DO NOTHING",
            &[&self.principal.workspace,&id,&self.principal.actor,&action,&reason]).await?;
        if inserted != 1 {
            return Err(Error::Conflict);
        }
        Ok(())
    }

    pub async fn begin_execution(&self, deployment: &Deployment, id: &str) -> Result<(), Error> {
        let mut client = self.directory.connect().await?;
        let transaction = self.transition(&mut client).await?;
        let state = self
            .lookup(&transaction, deployment, id, false)
            .await?
            .state;
        if state != "admitted" {
            return Err(Error::Cancelled);
        }
        self.mark(&transaction, id, "run", None).await?;
        transaction.commit().await?;
        Ok(())
    }

    pub async fn cancel(
        &self,
        deployment: &Deployment,
        id: &str,
        active: bool,
    ) -> Result<(), Error> {
        let mut client = self.directory.connect().await?;
        let transaction = self.transition(&mut client).await?;
        let state = self.lookup(&transaction, deployment, id, true).await?.state;
        if !active || !matches!(state.as_str(), "admitted" | "running" | "cancelling") {
            return Err(Error::Conflict);
        }
        if state != "cancelling" {
            self.mark(&transaction, id, "cancel", None).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub async fn complete(
        &self,
        deployment: &Deployment,
        id: &str,
        mut outcome: Outcome,
    ) -> Result<Outcome, Error> {
        let mut client = self.directory.connect().await?;
        let transaction = self.transition(&mut client).await?;
        let state = self
            .lookup(&transaction, deployment, id, false)
            .await?
            .state;
        if state == "cancelling" && outcome != Outcome::Unconfirmed {
            outcome = Outcome::Cancelled;
        }
        let label = match outcome {
            Outcome::Success => "success",
            Outcome::Failed => "failed",
            Outcome::Cancelled => "cancelled",
            Outcome::Unconfirmed => "unconfirmed",
        };
        transaction
            .execute(
                "INSERT INTO metric.completions(workspace,query_id,outcome) VALUES($1,$2,$3)",
                &[&deployment.workspace, &id, &label],
            )
            .await?;
        transaction.commit().await?;
        Ok(outcome)
    }

    pub async fn revoke(
        &self,
        deployment: &Deployment,
        model: &str,
        bytes: &[u8],
    ) -> Result<Vec<String>, Error> {
        self.authorize_managed(deployment)?;
        self.principal.model(model)?;
        if !self.principal.managed.revoke {
            return Err(Error::Forbidden);
        }
        let intent: Revoke = parse(bytes)?;
        if intent.publication < 1 || intent.reason != "incident" {
            return Err(Error::Invalid);
        }
        let mut client = self.directory.connect().await?;
        let transaction = self.transition(&mut client).await?;
        let sources = deployment.source_ids();
        let row = transaction
            .query_opt(
                "SELECT source_id FROM metric.publications
            WHERE workspace=$1 AND name=$2 AND publication=$3",
                &[&deployment.workspace, &model, &intent.publication],
            )
            .await?
            .ok_or(Error::NotFound)?;
        let source: &str = row.try_get(0)?;
        self.authorize_source(deployment.by_source_id(source)?)?;
        let inserted = transaction.execute("INSERT INTO metric.events(workspace,actor,action,outcome,
            name,revision,publication,source_id,source_version,binding_version,reason)
            SELECT workspace,$5,'revoke','accepted',name,revision,publication,source_id,source_version,binding_version,'incident'
            FROM metric.publications WHERE workspace=$1 AND name=$2 AND publication=$3 AND source_id=ANY($4)
            ON CONFLICT DO NOTHING", &[&deployment.workspace,&model,&intent.publication,&sources,&self.principal.actor]).await?;
        if inserted != 1 {
            return Err(Error::Conflict);
        }
        let ids = transaction
            .query(
                "SELECT query_id FROM metric.query_state
            WHERE workspace=$1 AND name=$2 AND publication=$3 AND state='cancelling'",
                &[&deployment.workspace, &model, &intent.publication],
            )
            .await?
            .iter()
            .map(|row| row.try_get(0))
            .collect::<Result<_, _>>()?;
        transaction.commit().await?;
        Ok(ids)
    }

    pub async fn recover(
        &self,
        deployment: &Deployment,
        lease: &Lease,
        id: &str,
        bytes: &[u8],
    ) -> Result<(), Error> {
        self.authorize_managed(deployment)?;
        if !self.principal.managed.recover {
            return Err(Error::Forbidden);
        }
        if parse::<Review>(bytes)?.reason != "verified_stopped" {
            return Err(Error::Invalid);
        }
        if !lease.pending(id)? || lease.client.is_closed() {
            return Err(Error::Conflict);
        }
        let mut client = self.directory.connect().await?;
        let transaction = self.transition(&mut client).await?;
        let sources = deployment.source_ids();
        let row = transaction.query_one("SELECT name,source_id FROM metric.query_state WHERE workspace=$1 AND query_id=$2 AND source_id=ANY($3)",
            &[&deployment.workspace,&id,&sources]).await?;
        self.principal.model(row.try_get(0)?)?;
        let source: &str = row.try_get(1)?;
        self.authorize_source(deployment.by_source_id(source)?)?;
        self.mark(&transaction, id, "recover", Some("verified_stopped"))
            .await?;
        transaction.commit().await?;
        lease
            .pending
            .lock()
            .map_err(|_| Error::Unavailable)?
            .remove(id);
        Ok(())
    }

    pub async fn audit(&self) -> Result<Vec<Value>, Error> {
        if !self.principal.managed.audit {
            return Err(Error::Forbidden);
        }
        let client = self.directory.connect().await?;
        client.query("SELECT row_to_json(event)::text FROM (
            SELECT event_id,created_at,workspace,actor,action,outcome,duration_ms,name,revision,publication,
            source_id,source_version,binding_version,query_id,reason FROM metric.events
            WHERE workspace=$1 ORDER BY created_at DESC,event_id LIMIT 100) event",
            &[&self.principal.workspace]).await?.into_iter().map(|row| {
                serde_json::from_str(row.try_get(0)?).map_err(|_| Error::Unavailable)
            }).collect()
    }

    /// 失败与拒绝事件：除错误码外落判定原因，以及路径里的查询 ID 与模型名。
    pub async fn record_failure(
        &self,
        action: &'static str,
        code: &'static str,
        reason: Reason,
        query_id: Option<&str>,
        name: Option<&str>,
        duration_ms: i64,
    ) -> Result<(), Error> {
        // 格式 5 的 metric.events 要求 name 与 object_id 同空同非空（registry-history.sql）。
        // 未知模型的 name 会被 BEFORE INSERT 触发器解析成空 object_id 而违反约束，
        // 所以登记目录可用时只写能解析到对象的模型名，避免整条失败事件写不进去。
        let insert = if self.directory.registry {
            "INSERT INTO metric.events(workspace,actor,action,outcome,duration_ms,query_id,name,reason)
            VALUES($1,$2,$3,$4,$5,$6,
                (SELECT legacy_key FROM metric.objects WHERE workspace=$1 AND kind='METRIC_VIEW' AND legacy_key=$7),
                $8)"
        } else {
            "INSERT INTO metric.events(workspace,actor,action,outcome,duration_ms,query_id,name,reason)
            VALUES($1,$2,$3,$4,$5,$6,$7,$8)"
        };
        self.directory
            .connect()
            .await?
            .execute(
                insert,
                &[
                    &self.principal.workspace,
                    &self.principal.actor,
                    &action,
                    &code,
                    &duration_ms,
                    &query_id,
                    &name,
                    &reason.audit(code),
                ],
            )
            .await?;
        Ok(())
    }
}
