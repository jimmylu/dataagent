use serde::Deserialize;
use tokio_postgres::{IsolationLevel, Transaction};

use super::{CompileRequest, Deployment, Error, Publication, Session, parse, valid_name};
use crate::domain::{Namespace, ObjectName};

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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopedSql {
    sql: String,
    #[serde(deserialize_with = "metric_compiler::contract::object")]
    namespace: Defaults,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Defaults {
    catalog: Option<String>,
    schema: Option<String>,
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
    Scoped(String),
}

pub struct Ticket {
    pub publication: Publication,
    pub name: Option<String>,
    pub dynamic_sql: bool,
    pub request: CompileRequest,
    /// 当前发布的全部登记查询；登记来源的临时 SQL 必须匹配其中之一。
    pub registered: Vec<CompileRequest>,
}

impl Session {
    pub fn authorize_scoped_sql(
        &self,
        deployment: &Deployment,
        bytes: &[u8],
    ) -> Result<Query, Error> {
        self.authorize_managed(deployment)?;
        let grants = &self.principal.managed;
        if !grants.execute || !grants.sql {
            return Err(Error::Forbidden);
        }
        let ScopedSql { sql, namespace } = parse(bytes)?;
        if sql.len() > metric_compiler::MAX_SQL_BYTES {
            return Err(Error::TooLarge);
        }
        let mut context = Namespace::new(&self.principal.workspace)?;
        if let Some(catalog) = &namespace.catalog {
            context.select_catalog(catalog)?;
        }
        if let Some(schema) = &namespace.schema {
            context.select_schema(schema)?;
        }
        let (parts, normalized) =
            metric_compiler::catalog_query(&sql).map_err(|_| Error::InvalidSql)?;
        let parts = parts.iter().map(String::as_str).collect::<Vec<_>>();
        let model = context.resolve(&parts)?;
        let source = if self.directory.registry {
            Source::Scoped(normalized)
        } else {
            if parts.len() != 1 || model.catalog() != "local" || model.schema() != "default" {
                return Err(Error::NotFound);
            }
            self.principal.model(model.local_name())?;
            Source::Sql(sql)
        };
        Ok(Query {
            model,
            publication: None,
            source,
        })
    }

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

    async fn storage_name(
        &self,
        transaction: &Transaction<'_>,
        name: &ObjectName,
    ) -> Result<String, Error> {
        if !self.directory.registry {
            return Err(Error::NotFound);
        }
        let sql = format!(
            "SELECT obj.legacy_key FROM {} obj JOIN metric.schemas ns USING(workspace,schema_id)
             WHERE obj.workspace=$1 AND ns.catalog_name=$2 AND ns.schema_name=$3
               AND obj.local_name=$4 AND obj.kind='METRIC_VIEW'",
            self.directory.named_objects()
        );
        let row = transaction
            .query_opt(
                &sql,
                &[
                    &name.workspace(),
                    &name.catalog(),
                    &name.schema(),
                    &name.local_name(),
                ],
            )
            .await?
            .ok_or(Error::NotFound)?;
        Ok(row.try_get(0)?)
    }

    pub async fn admit(
        &self,
        deployment: &Deployment,
        id: &str,
        query: Query,
    ) -> Result<Ticket, Error> {
        self.authorize_managed(deployment)?;
        let grants = &self.principal.managed;
        if !grants.execute || (!matches!(query.source, Source::Registered(_)) && !grants.sql) {
            return Err(Error::Forbidden);
        }
        if query.model.workspace() != self.principal.workspace {
            // 跨工作区访问对外仍按 404 返回，审计里必须记为 denied + authz。
            return Err(Error::NotAuthorized);
        }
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
        let storage_name = if matches!(query.source, Source::Scoped(_)) {
            Some(self.storage_name(&transaction, &query.model).await?)
        } else {
            None
        };
        let model = storage_name.as_deref().unwrap_or(query.model.local_name());
        self.principal.model(model)?;
        if self.retired(&transaction, &[model]).await? {
            // 资源确实存在但已退役：对外仍 404，审计里记为 invalid_state。
            return Err(Error::Retired);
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
        let (binding, _) = deployment.verify(
            &snapshot,
            publication.binding_version,
            Some(&publication.fingerprint),
        )?;
        self.authorize_source(binding)?;
        let (name, request) = match query.source {
            Source::Registered(name) => {
                let registered = snapshot.query(&name).ok_or(Error::NotFound)?;
                (Some(name), snapshot.request(&registered.sql))
            }
            Source::Sql(sql) => (None, snapshot.request(&sql)),
            Source::Scoped(sql) => {
                let mut request = snapshot.request(&sql);
                request.metric_view.name = query.model.local_name().to_owned();
                (None, request)
            }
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
        let registered = snapshot
            .queries
            .iter()
            .map(|query| snapshot.request(&query.sql))
            .collect();
        Ok(Ticket {
            publication,
            dynamic_sql: name.is_none() && grants.dynamic_sql,
            name,
            request,
            registered,
        })
    }
}
