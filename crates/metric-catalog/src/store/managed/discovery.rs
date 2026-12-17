use serde_json::{Value, json};
use tokio_postgres::IsolationLevel;

use super::{Deployment, Error, Session, Snapshot, valid_name};
use crate::MAX_REQUEST_BYTES;

const PUBLISHED: &str = "
    WITH current_release AS (
        SELECT DISTINCT ON (name) * FROM metric.publications
        WHERE workspace=$1 AND name=ANY($2) AND name>$3
        ORDER BY name,publication DESC
    )
    SELECT r.revision,r.created_at::text,r.snapshot,r.checksum,r.actor,
        p.name,p.publication,p.binding_version,b.fingerprint
    FROM current_release p
    JOIN metric.revisions r USING (workspace,name,revision)
    JOIN metric.bindings b ON (p.workspace,p.source_id,p.source_version,p.binding_version)
        =(b.workspace,b.source_id,b.source_version,b.version)
    WHERE p.source_id=$4 AND p.source_version=$5
    AND NOT EXISTS (SELECT 1 FROM metric.retirements t WHERE t.workspace=p.workspace AND t.name=p.name)
    AND NOT EXISTS (SELECT 1 FROM metric.events e WHERE e.workspace=p.workspace AND e.name=p.name
        AND e.publication=p.publication AND e.action='revoke' AND e.outcome='accepted')
    ORDER BY p.name LIMIT 20";

impl Session {
    pub fn capabilities(&self, deployment: &Deployment) -> Result<Value, Error> {
        let access = self.principal.access.as_ref().ok_or(Error::Forbidden)?;
        match self.authorize_managed(deployment) {
            Err(Error::Forbidden) if self.directory.registry && !access.objects.is_empty() => {
                return Ok(json!({"workspace":deployment.workspace,"discover":false,
                    "read":false,"execute":false,"sql":false}));
            }
            result => result?,
        }
        let grants = &self.principal.managed;
        Ok(
            json!({"workspace":deployment.workspace,"discover":access.discover,
            "read":access.read,"execute":grants.execute,"sql":grants.execute && grants.sql}),
        )
    }

    pub async fn published(
        &self,
        deployment: &Deployment,
        name: Option<&str>,
        after: Option<&str>,
    ) -> Result<Value, Error> {
        self.authorize_managed(deployment)?;
        let access = self.principal.access.as_ref().ok_or(Error::Forbidden)?;
        if !self.principal.managed.execute || (name.is_none() && !access.discover) {
            return Err(Error::Forbidden);
        }
        if name.into_iter().chain(after).any(|item| !valid_name(item))
            || (name.is_some() && after.is_some())
        {
            return Err(Error::Invalid);
        }
        let names = if let Some(model) = name {
            self.principal.model(model)?;
            vec![model.to_owned()]
        } else {
            access.models.clone()
        };
        let mut client = self.directory.connect().await?;
        let transaction = client
            .build_transaction()
            .read_only(true)
            .isolation_level(IsolationLevel::RepeatableRead)
            .start()
            .await?;
        let mut models = Vec::new();
        let mut cursor = after.unwrap_or_default().to_owned();
        while models.len() < 100 {
            let rows = transaction
                .query(
                    PUBLISHED,
                    &[
                        &deployment.workspace,
                        &names,
                        &cursor,
                        &deployment.source,
                        &deployment.source_version,
                    ],
                )
                .await?;
            if rows.is_empty() {
                break;
            }
            for row in rows {
                cursor = row.try_get(5)?;
                let publication: i64 = row.try_get(6)?;
                let binding = row.try_get(7)?;
                let fingerprint: Vec<u8> = row.try_get(8)?;
                let verified = async {
                    let revision = self.restore(&cursor, row).await?;
                    deployment.verify(&revision.snapshot, binding, Some(&fingerprint))?;
                    self.verify_links(&transaction, &revision.snapshot).await?;
                    Ok(revision)
                }
                .await;
                let revision = match verified {
                    Err(Error::Binding | Error::Forbidden) if name.is_none() => continue,
                    result => result?,
                };
                let mut model = json!({"name":cursor,"publication":publication});
                if name.is_some() {
                    model["revision"] = json!(revision.revision);
                    let read = access.read;
                    let permit = self
                        .directory
                        .planners
                        .clone()
                        .try_acquire_owned()
                        .map_err(|_| Error::Unavailable)?;
                    return tokio::task::spawn_blocking(move || {
                        let _permit = permit;
                        describe(model, revision.snapshot, read)
                    })
                    .await
                    .map_err(|_| Error::Unavailable)?;
                }
                models.push(model);
                if models.len() == 100 {
                    break;
                }
            }
        }
        if name.is_some() {
            return Err(Error::NotFound);
        }
        Ok(json!({"models":models}))
    }
}

fn describe(mut detail: Value, snapshot: Snapshot, read: bool) -> Result<Value, Error> {
    if read {
        let model = snapshot.model()?;
        detail["dimensions"] = json!(model.dimension_names());
        detail["measures"] = json!(model.measure_names());
    }
    detail["queries"] = Value::Array(
        snapshot
            .queries
            .iter()
            .map(|query| {
                let mut item = json!({"name":query.name});
                if read {
                    item["sql"] = json!(query.sql);
                }
                item
            })
            .collect(),
    );
    if serde_json::to_vec(&detail)
        .map_err(|_| Error::Unavailable)?
        .len()
        > MAX_REQUEST_BYTES
    {
        return Err(Error::TooLarge);
    }
    Ok(detail)
}
