use serde::Deserialize;
use tokio_postgres::IsolationLevel;

use super::{CompileRequest, Deployment, Error, Publication, Session, parse, valid_name};
use crate::domain::ObjectName;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registered {
    model: String,
    query_name: String,
    publication: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sql {
    sql: String,
}

pub struct Query {
    model: ObjectName,
    publication: Option<i64>,
    source: Source,
}

impl Query {
    pub fn model(&self) -> &ObjectName {
        &self.model
    }
}

enum Source {
    Registered(String),
    Sql(String),
}

pub struct Ticket {
    pub publication: Publication,
    pub name: Option<String>,
    pub dynamic_sql: bool,
    pub request: CompileRequest,
}

impl Session {
    pub fn authorize_query(&self, deployment: &Deployment, bytes: &[u8]) -> Result<Query, Error> {
        self.authorize_managed(deployment)?;
        let grants = &self.principal.managed;
        if !grants.execute {
            return Err(Error::Forbidden);
        }
        let query: Registered = parse(bytes)?;
        if !valid_name(&query.query_name) || query.publication.is_some_and(|value| value < 1) {
            return Err(Error::Invalid);
        }
        let model = ObjectName::legacy(&self.principal.workspace, &query.model)?;
        self.principal.model(model.local_name())?;
        Ok(Query {
            model,
            publication: query.publication,
            source: Source::Registered(query.query_name),
        })
    }

    pub fn authorize_sql(&self, deployment: &Deployment, bytes: &[u8]) -> Result<Query, Error> {
        self.authorize_managed(deployment)?;
        let grants = &self.principal.managed;
        if !grants.execute || !grants.sql {
            return Err(Error::Forbidden);
        }
        let Sql { sql } = parse(bytes)?;
        if sql.len() > metric_compiler::MAX_SQL_BYTES {
            return Err(Error::TooLarge);
        }
        let model = metric_compiler::query_model(&sql).map_err(|_| Error::InvalidSql)?;
        let model =
            ObjectName::legacy(&self.principal.workspace, &model).map_err(|_| Error::InvalidSql)?;
        self.principal.model(model.local_name())?;
        Ok(Query {
            model,
            publication: None,
            source: Source::Sql(sql),
        })
    }

    pub async fn admit(
        &self,
        deployment: &Deployment,
        id: &str,
        query: Query,
    ) -> Result<Ticket, Error> {
        self.authorize_managed(deployment)?;
        let grants = &self.principal.managed;
        if !grants.execute || (matches!(query.source, Source::Sql(_)) && !grants.sql) {
            return Err(Error::Forbidden);
        }
        if query.model.workspace() != self.principal.workspace {
            return Err(Error::NotFound);
        }
        let model = query.model.local_name();
        self.principal.model(model)?;
        let mut client = self.directory.connect().await?;
        client
            .query_one(
                "SELECT pg_advisory_lock_shared(hashtextextended($1,42))",
                &[&deployment.workspace],
            )
            .await?;
        let transaction = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .start()
            .await?;
        if self.retired(&transaction, &[model]).await? {
            return Err(Error::NotFound);
        }
        let current = self
            .publication(&transaction, model, None)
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
                        &[&deployment.workspace, &model, &number.saturating_add(1)],
                    )
                    .await?;
                if withdrawn.is_some() {
                    return Err(Error::Forbidden);
                }
                self.publication(&transaction, model, Some(number))
                    .await?
                    .ok_or(Error::NotFound)?
            }
            _ => current,
        };
        self.check_publication(&transaction, model, publication.publication)
            .await?;
        let snapshot = self
            .read(&transaction, model, publication.revision)
            .await?
            .snapshot;
        self.verify_links(&transaction, &snapshot).await?;
        deployment.verify(
            &snapshot,
            publication.binding_version,
            Some(&publication.fingerprint),
        )?;
        let (name, request) = match query.source {
            Source::Registered(name) => {
                let registered = snapshot.query(&name).ok_or(Error::NotFound)?;
                (Some(name), snapshot.request(&registered.sql))
            }
            Source::Sql(sql) => (None, snapshot.request(&sql)),
        };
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
                    &model,
                    &publication.publication,
                    &name.as_deref().unwrap_or("@sql"),
                ],
            )
            .await?;
        if inserted != 1 {
            return Err(Error::Conflict);
        }
        transaction.commit().await?;
        Ok(Ticket {
            publication,
            dynamic_sql: name.is_none() && grants.dynamic_sql,
            name,
            request,
        })
    }
}
