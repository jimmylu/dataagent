use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_postgres::GenericClient;

use super::{Digest, Directory, Error, MAX_REQUEST_BYTES, Session, Sha256, valid_key, valid_name};
use crate::{Deployment, parse_request};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    name: [String; 3],
    connection: String,
    path: [String; 3],
    expected_version: i64,
}

impl Directory {
    pub async fn check_discovery(&self) -> Result<(), Error> {
        if !self.registry {
            return Err(Error::Invalid);
        }
        self.connect()
            .await?
            .batch_execute(
                "SELECT workspace,actor,request_key,request_hash,source_id,version,observed_at
             FROM metric.table_observations LIMIT 0",
            )
            .await?;
        Ok(())
    }
}

/// 部署配置声明的登记来源；启动时与 PostgreSQL 观测逐项核对。
pub struct RegisteredContract {
    pub object_id: String,
    pub source_version: i64,
    pub contract: Value,
}

impl Directory {
    /// 校验每项登记来源的观测与合同，并返回目录中的来源主键。
    pub async fn check_registered(
        &self,
        workspace: &str,
        entries: &[RegisteredContract],
    ) -> Result<Vec<String>, Error> {
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let client = self.connect().await?;
        let format: i32 = client
            .query_one("SELECT version FROM metric.format", &[])
            .await?
            .try_get(0)?;
        if format != 5 {
            return Err(Error::Invalid);
        }
        let mut ids = Vec::new();
        for entry in entries {
            if !crate::valid_id(&entry.object_id) || entry.source_version < 1 {
                return Err(Error::Invalid);
            }
            let row = client
                .query_opt(
                    "SELECT v.source_id,s.table_contract,v.digest
                 FROM metric.object_versions v
                 JOIN metric.source_versions s USING(workspace,source_id,version)
                 JOIN metric.objects o USING(workspace,object_id)
                 WHERE v.workspace=$1 AND v.object_id=$2::text::uuid AND v.version=$3 AND o.kind='TABLE'",
                    &[&workspace, &entry.object_id, &entry.source_version],
                )
                .await?
                .ok_or(Error::Binding)?;
            let raw: &str = row.try_get(1)?;
            if row.try_get::<_, &[u8]>(2)? != &Sha256::digest(raw)[..] {
                return Err(Error::Unavailable);
            }
            let stored: Value = serde_json::from_str(raw).map_err(|_| Error::Unavailable)?;
            if stored != entry.contract {
                return Err(Error::Binding);
            }
            ids.push(row.try_get::<_, String>(0)?);
        }
        Ok(ids)
    }
}

impl Registration {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let input: Self = parse_request(bytes)?;
        if input.expected_version < 0
            || !valid_name(&input.connection)
            || !input
                .path
                .iter()
                .chain(&input.name)
                .all(|part| valid_name(part))
        {
            return Err(Error::Invalid);
        }
        if input.name[0] != "local" || input.name[1] != "default" {
            return Err(Error::Forbidden);
        }
        Ok(input)
    }

    pub fn path(&self) -> &[String; 3] {
        &self.path
    }

    pub fn connection(&self) -> &str {
        &self.connection
    }
}

impl Session {
    pub fn authorize_registration(&self, deployment: &Deployment) -> Result<(), Error> {
        if !self.in_workspace(deployment) {
            // 跨工作区访问对外仍按 404 返回，审计里必须记为 denied + authz。
            return Err(Error::NotAuthorized);
        }
        if !self.principal.managed.register || !self.directory.registry {
            return Err(Error::Forbidden);
        }
        Ok(())
    }

    async fn observation(
        &self,
        client: &impl GenericClient,
        key: &str,
        hash: &[u8],
    ) -> Result<Option<Value>, Error> {
        let row = client.query_opt(
            "SELECT request_hash,object_id::text,version,observed_at::text,table_contract,digest
             FROM metric.table_observations JOIN metric.source_versions USING(workspace,source_id,version)
             JOIN metric.object_versions USING(workspace,source_id,version)
             WHERE workspace=$1 AND table_observations.actor=$2 AND request_key=$3",
            &[&self.principal.workspace,&self.principal.actor,&key]
        ).await?;
        let Some(row) = row else { return Ok(None) };
        if row.try_get::<_, &[u8]>(0)? != hash {
            return Err(Error::Conflict);
        }
        let raw: &str = row.try_get(4)?;
        if row.try_get::<_, &[u8]>(5)? != &Sha256::digest(raw)[..] {
            return Err(Error::Unavailable);
        }
        let contract: Value = serde_json::from_str(raw).map_err(|_| Error::Unavailable)?;
        Ok(Some(
            json!({"object_id":row.try_get::<_,&str>(1)?,"version":row.try_get::<_,i64>(2)?,
            "observed_at":row.try_get::<_,&str>(3)?,"contract":contract,"status":"unbound"}),
        ))
    }

    pub async fn register_table(
        &self,
        deployment: &Deployment,
        key: &str,
        input: Registration,
        collect: impl AsyncFnOnce() -> Result<Value, Error>,
    ) -> Result<Value, Error> {
        self.authorize_registration(deployment)?;
        if !valid_key(key) {
            return Err(Error::Invalid);
        }
        let hash = Sha256::digest(serde_json::to_vec(&input).map_err(|_| Error::Invalid)?);
        let mut client = self.directory.connect().await?;
        if let Some(result) = self.observation(&client, key, &hash).await? {
            return Ok(result);
        }
        let mut metadata = collect().await?;
        let name = &input.name[2];
        metadata["name"] = json!(name);
        metadata["connection"] = json!(input.connection);
        metadata["path"] = json!(input.path);
        let raw = serde_json::to_string(&metadata).map_err(|_| Error::Unavailable)?;
        if raw.len() > MAX_REQUEST_BYTES - 512 {
            return Err(Error::TooLarge);
        }
        let workspace = &self.principal.workspace;
        let actor = &self.principal.actor;
        let transaction = client.transaction().await?;
        transaction
            .query_one(
                "SELECT pg_advisory_xact_lock(hashtextextended($1,39))",
                &[workspace],
            )
            .await?;
        self.authorize_registration(deployment)?;
        if let Some(result) = self.observation(&transaction, key, &hash).await? {
            return Ok(result);
        }
        let current = transaction
            .query_opt(
                "SELECT source_id,version,table_contract,digest FROM metric.objects
             JOIN metric.object_versions USING(workspace,object_id)
             LEFT JOIN metric.source_versions USING(workspace,source_id,version)
             WHERE workspace=$1 AND local_name=$2 ORDER BY version DESC LIMIT 1",
                &[workspace, name],
            )
            .await?;
        let (source, version, append) = match current {
            Some(row) => {
                let version: i64 = row.try_get(1)?;
                if version != input.expected_version {
                    return Err(Error::Conflict);
                }
                let source: String = row
                    .try_get::<_, Option<String>>(0)?
                    .ok_or(Error::Conflict)?;
                let previous: &str = row.try_get(2)?;
                if row.try_get::<_, &[u8]>(3)? != &Sha256::digest(previous)[..] {
                    return Err(Error::Unavailable);
                }
                let previous_body: Value =
                    serde_json::from_str(previous).map_err(|_| Error::Unavailable)?;
                if ["connection", "path", "database_id", "table_id"]
                    .iter()
                    .any(|field| previous_body[*field] != metadata[*field])
                {
                    return Err(Error::Conflict);
                }
                let changed = previous != raw;
                (
                    source,
                    version
                        .checked_add(i64::from(changed))
                        .ok_or(Error::Conflict)?,
                    changed,
                )
            }
            None if input.expected_version == 0 => {
                let source: String = transaction
                    .query_one(
                        "SELECT 'doris_' || replace(gen_random_uuid()::text,'-','')",
                        &[],
                    )
                    .await?
                    .try_get(0)?;
                (source, 1, true)
            }
            None => return Err(Error::Conflict),
        };
        if append {
            transaction.execute(
                "INSERT INTO metric.source_versions(workspace,source_id,version,table_contract) VALUES ($1,$2,$3,$4)",
                &[workspace,&source,&version,&raw]
            ).await?;
        }
        transaction.execute(
            "INSERT INTO metric.table_observations(workspace,actor,request_key,request_hash,source_id,version)
             VALUES($1,$2,$3,$4,$5,$6)",
            &[workspace,actor,&key,&&hash[..],&source,&version]
        ).await?;
        transaction
            .execute(
                "INSERT INTO metric.events(workspace,actor,action,outcome,source_id,source_version)
             VALUES($1,$2,'register','accepted',$3,$4)",
                &[workspace, actor, &source, &version],
            )
            .await?;
        let result = self
            .observation(&transaction, key, &hash)
            .await?
            .ok_or(Error::Unavailable)?;
        transaction.commit().await?;
        Ok(result)
    }
}
