use metric_compiler::contract::Table;
use serde_json::json;
use tokio_postgres::Transaction;

use super::{Directory, Error, Snapshot, checksum};
use crate::domain::ObjectName;

#[derive(Debug, PartialEq, Eq)]
pub enum Upgrade {
    Checked,
    Applied,
    AlreadyApplied,
}

pub(super) fn fields(snapshot: &Snapshot) -> Result<String, Error> {
    for (source, table) in snapshot.sources.iter().zip(&snapshot.catalog.tables) {
        if source.relation.is_none() {
            ObjectName::legacy(&snapshot.workspace, &table.name)?;
        }
    }
    let model = snapshot.model()?;
    let graph = model.lineage().map_err(|_| Error::Model)?;
    let mut fields = Vec::new();
    for (role, names) in [
        ("dimension", model.dimension_names()),
        ("measure", model.measure_names()),
    ] {
        for (ordinal, name) in names.into_iter().enumerate() {
            let column = graph
                .fields
                .get(&format!("{role}/{name}"))
                .ok_or(Error::Model)?;
            fields.push(json!({"role":role,"ordinal":ordinal,"field":column}));
        }
    }
    serde_json::to_string(&fields).map_err(|_| Error::Unavailable)
}

pub(super) async fn index(
    transaction: &Transaction<'_>,
    snapshot: &Snapshot,
    revision: i64,
    fields: &str,
) -> Result<(), Error> {
    let workspace = &snapshot.workspace;
    let name = &snapshot.metric_view.name;
    transaction
        .execute(
            "INSERT INTO metric.object_fields
         SELECT workspace,object_id,version,upper(item->>'role'),(item->>'ordinal')::integer,
             item->'field'->>'name',item->'field'->>'type',(item->'field'->>'nullable')::boolean
         FROM metric.object_versions CROSS JOIN jsonb_array_elements($4::text::jsonb) item
         WHERE workspace=$1 AND name=$2 AND version=$3",
            &[workspace, name, &revision, &fields],
        )
        .await?;
    let count = transaction.execute(
        "WITH inputs AS (
             SELECT r.workspace,r.name,r.revision,ref,pos,ref->'upstream' AS parent,
                    r.snapshot::jsonb->'catalog'->'tables'->(pos::int-1) AS contract
             FROM metric.revisions r CROSS JOIN LATERAL
                 jsonb_array_elements(r.snapshot::jsonb->'sources') WITH ORDINALITY AS src(ref,pos)
             WHERE r.workspace=$1 AND r.name=$2 AND r.revision=$3
         ), edges AS (
             SELECT pos,'source' AS edge,v.object_id,v.version
             FROM inputs JOIN metric.source_versions s ON s.workspace=$1 AND s.source_id=ref->>'id'
                 AND s.version=(ref->>'version')::bigint AND s.table_contract::jsonb=contract
             JOIN metric.object_versions v ON v.workspace=$1 AND v.source_id=s.source_id AND v.version=s.version
             UNION ALL
             SELECT pos,'source',v.object_id,v.version FROM inputs
             JOIN metric.object_versions v ON v.workspace=$1 AND v.kind='TABLE'
                 AND v.object_id::text=ref->>'id' AND v.version=(ref->>'version')::bigint
             UNION ALL
             SELECT pos,'declared',v.object_id,v.version
             FROM inputs JOIN metric.revisions r ON r.workspace=$1 AND r.name=parent->>'model'
                 AND r.revision=(parent->>'revision')::bigint
             JOIN metric.object_versions v ON v.workspace=$1 AND v.name=r.name AND v.version=r.revision
             WHERE EXISTS (SELECT FROM jsonb_array_elements(r.snapshot::jsonb->'queries') registered
                 WHERE registered->>'name'=parent->>'query' AND registered->'schema'=contract->'columns')
         )
         INSERT INTO metric.dependencies(workspace,object_id,version,edge,ordinal,upstream_id,upstream_version)
         SELECT $1,model.object_id,$3,edge,pos-1,edges.object_id,edges.version
         FROM edges CROSS JOIN metric.object_versions model
         WHERE model.workspace=$1 AND model.name=$2 AND model.version=$3",
        &[workspace, name, &revision],
    ).await?;
    if count != (snapshot.sources.len() + snapshot.links().count()) as u64 {
        return Err(Error::Conflict);
    }
    Ok(())
}

impl Directory {
    pub(super) async fn check_registry(&self) -> Result<(), Error> {
        let client = self.connect().await?;
        client
            .batch_execute(
                "SELECT schema_id FROM metric.schemas LIMIT 0;
                 SELECT object_id FROM metric.objects LIMIT 0;
                 SELECT digest FROM metric.object_versions LIMIT 0;
                 SELECT field_name FROM metric.object_fields LIMIT 0;
                 SELECT upstream_id FROM metric.dependencies LIMIT 0;
                 SELECT object_id,source_object_id FROM metric.publications LIMIT 0",
            )
            .await?;
        Ok(())
    }

    pub async fn upgrade_registry(&self, apply: bool) -> Result<Upgrade, Error> {
        if self
            .identities
            .values()
            .any(|principal| principal.access.is_none())
        {
            return Err(Error::Invalid);
        }
        let mut client = self.connect().await?;
        let transaction = client.transaction().await?;
        transaction
            .batch_execute(
                "SET LOCAL statement_timeout='5min';
                 SELECT pg_advisory_xact_lock(41001);
                 LOCK TABLE metric.format IN ACCESS EXCLUSIVE MODE",
            )
            .await?;
        let format = transaction
            .query_one("SELECT version FROM metric.format", &[])
            .await?
            .try_get::<_, i32>(0)?;
        match format {
            5 => {
                transaction.rollback().await?;
                self.check_registry().await?;
                return Ok(Upgrade::AlreadyApplied);
            }
            4 => {}
            _ => return Err(Error::Invalid),
        }
        transaction.batch_execute(
            "LOCK TABLE metric.revisions,metric.source_versions,metric.bindings,metric.publications,
                 metric.admissions,metric.completions,metric.events,metric.retirements IN ACCESS EXCLUSIVE MODE",
        ).await?;
        if transaction.query_opt(
            "SELECT FROM metric.query_state WHERE state IN ('admitted','running','cancelling','pending_review') LIMIT 1",
            &[],
        ).await?.is_some() {
            return Err(Error::Conflict);
        }
        if transaction
            .query_opt(
                "SELECT FROM metric.revisions r CROSS JOIN LATERAL
                jsonb_array_elements(r.snapshot::jsonb->'sources') ref
             WHERE NOT EXISTS (SELECT FROM metric.source_versions s
                WHERE s.workspace=r.workspace AND s.source_id=ref->>'id'
                    AND s.version=(ref->>'version')::bigint) LIMIT 1",
                &[],
            )
            .await?
            .is_some()
        {
            return Err(Error::Conflict);
        }
        self.import_sources(&transaction).await?;
        transaction
            .batch_execute(include_str!("../../registry.sql"))
            .await?;
        for principal in self.identities.values() {
            transaction
                .execute(
                    "INSERT INTO metric.catalogs VALUES ($1,'local') ON CONFLICT DO NOTHING",
                    &[&principal.workspace],
                )
                .await?;
            transaction
                .execute(
                    "INSERT INTO metric.schemas(workspace,catalog_name,schema_name)
                 VALUES ($1,'local','default') ON CONFLICT DO NOTHING",
                    &[&principal.workspace],
                )
                .await?;
        }
        rebuild(&transaction).await?;
        transaction
            .batch_execute(include_str!("../../registry-history.sql"))
            .await?;
        if apply {
            transaction.commit().await?;
            Ok(Upgrade::Applied)
        } else {
            transaction.rollback().await?;
            Ok(Upgrade::Checked)
        }
    }

    async fn import_sources(&self, transaction: &Transaction<'_>) -> Result<(), Error> {
        for ((workspace, id, version), table) in &self.sources {
            let contract = serde_json::to_string(table).map_err(|_| Error::Invalid)?;
            transaction
                .execute(
                    "INSERT INTO metric.source_versions(workspace,source_id,version,table_contract)
                 VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
                    &[workspace, id, version, &contract],
                )
                .await?;
        }
        transaction
            .batch_execute("DECLARE contracts CURSOR FOR SELECT * FROM metric.source_versions")
            .await?;
        loop {
            let rows = transaction.query("FETCH 32 FROM contracts", &[]).await?;
            if rows.is_empty() {
                break;
            }
            for row in rows {
                let key: (String, String, i64) =
                    (row.try_get(0)?, row.try_get(1)?, row.try_get(2)?);
                let raw: &str = row.try_get(3)?;
                let table: Table = serde_json::from_str(raw).map_err(|_| Error::Invalid)?;
                ObjectName::legacy(&key.0, &table.name)?;
                metric_compiler::validate_table(&table).map_err(|_| Error::Model)?;
                if let Some(expected) = self.sources.get(&key)
                    && serde_json::to_string(expected).map_err(|_| Error::Invalid)? != raw
                {
                    return Err(Error::Conflict);
                }
            }
        }
        transaction.batch_execute("CLOSE contracts").await?;
        Ok(())
    }
}

async fn rebuild(transaction: &Transaction<'_>) -> Result<(), Error> {
    transaction.batch_execute(
        "DECLARE history CURSOR FOR SELECT workspace,name,revision,actor,snapshot,checksum FROM metric.revisions",
    ).await?;
    loop {
        let rows = transaction.query("FETCH 16 FROM history", &[]).await?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            let revision = row.try_get(2)?;
            let (snapshot, fields) = tokio::task::spawn_blocking(move || {
                let text: &str = row.try_get(4)?;
                let mut snapshot: Snapshot =
                    serde_json::from_str(text).map_err(|_| Error::Invalid)?;
                if checksum(revision, text) != row.try_get::<_, &[u8]>(5)?
                    || snapshot.workspace != row.try_get::<_, &str>(0)?
                    || snapshot.metric_view.name != row.try_get::<_, &str>(1)?
                    || snapshot.actor != row.try_get::<_, &str>(3)?
                {
                    return Err(Error::Conflict);
                }
                snapshot.validate()?;
                if serde_json::to_string(&snapshot).map_err(|_| Error::Invalid)? != text {
                    return Err(Error::Conflict);
                }
                let fields = fields(&snapshot)?;
                Ok((snapshot, fields))
            })
            .await
            .map_err(|_| Error::Unavailable)??;
            index(transaction, &snapshot, revision, &fields).await?;
        }
    }
    transaction.batch_execute("CLOSE history").await?;
    Ok(())
}
