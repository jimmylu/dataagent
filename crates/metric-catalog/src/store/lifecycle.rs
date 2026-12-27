use serde_json::json;
use tokio_postgres::GenericClient;

use super::{Error, Session, Snapshot, valid_key};

const BLOCKERS: &str = "
    WITH current_release AS (
        SELECT publication FROM metric.publications WHERE workspace=$1 AND name=$2
        ORDER BY publication DESC LIMIT 1
    )
    SELECT EXISTS (
        SELECT 1 FROM current_release p WHERE NOT EXISTS (
            SELECT 1 FROM metric.events e WHERE e.workspace=$1 AND e.name=$2
            AND e.publication=p.publication AND e.action='revoke' AND e.outcome='accepted'
        )
    ), EXISTS (
        SELECT 1 FROM metric.revisions r WHERE r.workspace=$1
        AND (r.snapshot::jsonb->'sources') @> $3::text::jsonb
        AND NOT EXISTS (SELECT 1 FROM metric.retirements t WHERE t.workspace=$1 AND t.name=r.name)
    ), EXISTS (
        SELECT 1 FROM metric.query_state WHERE workspace=$1 AND name=$2
        AND state NOT IN ('success','failed','cancelled','reviewed')
    )";

impl Session {
    pub(super) fn active_filter(&self) -> &'static str {
        if self.directory.lifecycle {
            "AND NOT EXISTS (SELECT 1 FROM metric.retirements t WHERE t.workspace=r.workspace AND t.name=r.name)"
        } else {
            ""
        }
    }

    pub(crate) async fn definition_at(
        &self,
        name: &str,
        revision: i64,
    ) -> Result<(Snapshot, bool), Error> {
        let result = self.show(name, revision).await?;
        let client = self.directory.connect().await?;
        Ok((result.snapshot, self.retired(&client, &[name]).await?))
    }

    pub(super) async fn retired(
        &self,
        client: &impl GenericClient,
        names: &[&str],
    ) -> Result<bool, Error> {
        if !self.directory.lifecycle {
            return Ok(false);
        }
        Ok(client.query_opt(
            "SELECT 1 FROM metric.retirements WHERE workspace=$1 AND name=ANY($2::text[]) LIMIT 1",
            &[&self.principal.workspace,&names],
        ).await?.is_some())
    }

    pub(super) async fn ensure_active(
        &self,
        client: &impl GenericClient,
        snapshot: &Snapshot,
    ) -> Result<(), Error> {
        let mut names = vec![snapshot.metric_view.name.as_str()];
        names.extend(snapshot.links().map(|(_, target, _)| target.model.as_str()));
        if self.retired(client, &names).await? {
            return Err(Error::Conflict);
        }
        Ok(())
    }

    pub(crate) async fn retire(&self, name: &str, head: i64, key: &str) -> Result<(), Error> {
        if !self.principal.write || !self.principal.managed.retire {
            return Err(Error::Forbidden);
        }
        self.principal.definition(name)?;
        if head < 1 || !valid_key(key) {
            return Err(Error::Invalid);
        }
        let workspace = &self.principal.workspace;
        let actor = &self.principal.actor;
        let mut client = self.directory.connect().await?;
        let current = self
            .read(&client, name, head)
            .await
            .map_err(|error| match error {
                Error::NotFound | Error::NotAuthorized => Error::Conflict,
                other => other,
            })?;
        self.verify_links(&client, &current.snapshot).await?;
        let transaction = client.transaction().await?;
        transaction
            .query_one(
                "SELECT pg_advisory_xact_lock(hashtextextended($1,42))",
                &[workspace],
            )
            .await?;
        transaction
            .query_one(
                "SELECT pg_advisory_xact_lock(hashtextextended($1,39))",
                &[workspace],
            )
            .await?;
        if let Some(row) = transaction
            .query_opt(
                "SELECT name=$4 AND revision=$5 FROM metric.retirements
             WHERE workspace=$1 AND actor=$2 AND request_key=$3",
                &[workspace, actor, &key, &name, &head],
            )
            .await?
        {
            return row
                .try_get::<_, bool>(0)?
                .then_some(())
                .ok_or(Error::Conflict);
        }
        let latest = transaction
            .query_one(
                "SELECT max(revision) FROM metric.revisions WHERE workspace=$1 AND name=$2",
                &[workspace, &name],
            )
            .await?;
        if latest.try_get::<_, i64>(0)? != head || self.retired(&transaction, &[name]).await? {
            return Err(Error::Conflict);
        }
        let pattern = json!([{"upstream":{"model":name}}]).to_string();
        let row = transaction
            .query_one(BLOCKERS, &[workspace, &name, &pattern])
            .await?;
        let publication = row.try_get(0)?;
        let dependency = row.try_get(1)?;
        let query = row.try_get(2)?;
        if publication || dependency || query {
            return Err(Error::RetirementBlocked {
                publication,
                dependency,
                query,
            });
        }
        transaction.execute(
            "INSERT INTO metric.retirements(workspace,name,revision,actor,request_key) VALUES($1,$2,$3,$4,$5)",
            &[workspace,&name,&head,actor,&key],
        ).await?;
        transaction.execute(
            "INSERT INTO metric.events(workspace,name,revision,actor,action,outcome) VALUES($1,$2,$3,$4,'retire','success')",
            &[workspace,&name,&head,actor],
        ).await?;
        transaction.commit().await?;
        Ok(())
    }
}
