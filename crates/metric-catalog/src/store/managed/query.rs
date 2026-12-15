use serde::Deserialize;
use tokio_postgres::IsolationLevel;

use super::{CompileRequest, Deployment, Error, Publication, Session, parse, valid_name};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    model: String,
    query_name: String,
    publication: Option<i64>,
}

pub struct Ticket {
    pub publication: Publication,
    pub name: String,
    pub request: CompileRequest,
}

impl Session {
    pub async fn admit(
        &self,
        deployment: &Deployment,
        id: &str,
        bytes: &[u8],
    ) -> Result<Ticket, Error> {
        self.authorize_managed(deployment)?;
        let grants = &self.principal.managed;
        if !grants.execute {
            return Err(Error::Forbidden);
        }
        let query: Query = parse(bytes)?;
        if !valid_name(&query.model)
            || !valid_name(&query.query_name)
            || query.publication.is_some_and(|value| value < 1)
        {
            return Err(Error::Invalid);
        }
        let mut client = self.directory.connect().await?;
        let transaction = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .start()
            .await?;
        let current = self
            .publication(&transaction, &query.model, None)
            .await?
            .ok_or(Error::NotFound)?;
        let publication = match query.publication {
            Some(number) if number != current.publication => {
                if !grants.historical {
                    return Err(Error::Forbidden);
                }
                let withdrawn = transaction
                    .query_opt(
                        "SELECT 1 FROM metric.publications WHERE workspace=$1 AND name=$2
                     AND publication=$3 AND rollback_to IS NOT NULL",
                        &[
                            &deployment.workspace,
                            &query.model,
                            &number.saturating_add(1),
                        ],
                    )
                    .await?;
                if withdrawn.is_some() {
                    return Err(Error::Forbidden);
                }
                self.publication(&transaction, &query.model, Some(number))
                    .await?
                    .ok_or(Error::NotFound)?
            }
            _ => current,
        };
        let snapshot = self
            .read(&transaction, &query.model, publication.revision)
            .await?
            .snapshot;
        self.verify_links(&transaction, &snapshot).await?;
        deployment.verify(
            &snapshot,
            publication.binding_version,
            Some(&publication.fingerprint),
        )?;
        let registered = snapshot.query(&query.query_name).ok_or(Error::NotFound)?;
        let request = snapshot.request(&registered.sql);
        let insert =
            "INSERT INTO metric.admissions(workspace,query_id,actor,name,publication,query_name)
            VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING";
        let inserted = transaction
            .execute(
                insert,
                &[
                    &deployment.workspace,
                    &id,
                    &self.principal.actor,
                    &query.model,
                    &publication.publication,
                    &query.query_name,
                ],
            )
            .await?;
        if inserted != 1 {
            return Err(Error::Conflict);
        }
        transaction.commit().await?;
        Ok(Ticket {
            publication,
            name: query.query_name,
            request,
        })
    }

    pub async fn complete(&self, id: &str, outcome: &str) -> Result<(), Error> {
        let client = self.directory.connect().await?;
        let insert = "INSERT INTO metric.completions(workspace,query_id,outcome)
            SELECT workspace,query_id,$4 FROM metric.admissions WHERE workspace=$1 AND query_id=$2 AND actor=$3";
        let inserted = client
            .execute(
                insert,
                &[
                    &self.principal.workspace,
                    &id,
                    &self.principal.actor,
                    &outcome,
                ],
            )
            .await?;
        if inserted != 1 {
            return Err(Error::Unavailable);
        }
        Ok(())
    }
}
