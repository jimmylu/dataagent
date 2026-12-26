use std::collections::BTreeMap;

use metric_db_host::{Host, Resolver};
use metric_doris::{
    BoundReader, Contract, Error, ItemsBinding, Limits, LocalReader, Model, RegisteredBinding,
};
use serde::Deserialize;

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Source {
    #[serde(default)]
    model: Model,
    port: u16,
    table: String,
    grain: Option<bool>,
    columns: BTreeMap<String, bool>,
    max_rows: usize,
    max_bytes: usize,
    timeout_secs: u16,
    #[serde(default, skip_serializing_if = "Host::is_default")]
    host: Host,
}

pub async fn reader(resolver: &mut Resolver) -> Result<BoundReader, Error> {
    let config = std::env::var("METRIC_DORIS_CONFIG").map_err(|_| Error::Configuration)?;
    let source: Source = serde_json::from_str(&config).map_err(|_| Error::Configuration)?;
    let credential =
        crate::secret::read("METRIC_DORIS_PASSWORD").map_err(|_| Error::Configuration)?;
    bind(source, &credential, resolver).await
}

async fn bind(
    source: Source,
    credential: &str,
    resolver: &mut Resolver,
) -> Result<BoundReader, Error> {
    let limits = Limits {
        rows: source.max_rows,
        bytes: source.max_bytes,
        timeout_secs: source.timeout_secs,
    };
    let address = resolver
        .resolve(&source.host)
        .await
        .map_err(|_| Error::Configuration)?;
    LocalReader::at(address, source.port, credential, limits)?.bind(
        source.model,
        ItemsBinding {
            table: source.table,
            grain: source.grain,
            columns: source.columns,
        },
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Managed {
    discovery: Option<Discovery>,
    quota: Option<usize>,
    workspace: String,
    source: String,
    source_version: i64,
    bindings: Vec<Binding>,
    #[serde(default)]
    registered: Vec<Registered>,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Registered {
    object_id: String,
    source_version: i64,
    version: i64,
    contract: Contract,
    policy: String,
    evidence: String,
    expires_at: i64,
    grain: Option<bool>,
    columns: BTreeMap<String, bool>,
    max_rows: usize,
    max_bytes: usize,
    timeout_secs: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Discovery {
    connection: String,
    #[serde(default)]
    host: Host,
    port: u16,
    paths: Vec<[String; 3]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    version: i64,
    reader: Source,
}

#[test]
fn reader_identity() -> Result<(), serde_json::Error> {
    let legacy = r#"{"model":"items","port":9030,"table":"sale","grain":true,"columns":{"a":true},"max_rows":10,"max_bytes":4096,"timeout_secs":3}"#;
    let mut value: serde_json::Value = serde_json::from_str(legacy)?;
    let canonical = |input: &serde_json::Value| {
        serde_json::to_string(&serde_json::from_value::<Source>(input.clone())?)
    };
    assert_eq!(canonical(&value)?, legacy);
    value["host"] = "127.0.0.1".into();
    assert_eq!(canonical(&value)?, legacy);
    value["host"] = "Doris-FE".into();
    let named = canonical(&value)?;
    assert_ne!(named, legacy);
    value["host"] = "doris-fe".into();
    assert_eq!(canonical(&value)?, named);
    value["host"] = "another-fe".into();
    assert_ne!(canonical(&value)?, named);
    value["host"] = "doris-fe".into();
    value["port"] = 9031.into();
    assert_ne!(canonical(&value)?, named);
    Ok(())
}

pub(super) async fn managed(
    directory: metric_catalog::Directory,
    resolver: &mut Resolver,
) -> Result<axum::Router, Error> {
    let raw = crate::secret::config("METRIC_MANAGED_CONFIG").map_err(|_| Error::Configuration)?;
    let config: Managed = serde_json::from_str(&raw).map_err(|_| Error::Configuration)?;
    let credential =
        crate::secret::read("METRIC_DORIS_PASSWORD").map_err(|_| Error::Configuration)?;
    let mut readers = BTreeMap::new();
    for binding in config.bindings {
        let bytes = serde_json::to_vec(&binding.reader).map_err(|_| Error::Configuration)?;
        let reader = bind(binding.reader, &credential, resolver).await?;
        if readers.insert(binding.version, (reader, bytes)).is_some() {
            return Err(Error::Configuration);
        }
    }
    let address = match &config.discovery {
        Some(source) => Some(
            resolver
                .resolve(&source.host)
                .await
                .map_err(|_| Error::Configuration)?,
        ),
        None => None,
    };
    let port = config.discovery.as_ref().map(|source| source.port);
    let discovery = if let Some(source) = config.discovery {
        let address = address.ok_or(Error::Configuration)?;
        Some(metric_api::Discovery {
            connection: source.connection,
            paths: source.paths,
            reader: LocalReader::at(
                address,
                source.port,
                &credential,
                Limits {
                    rows: 512,
                    bytes: 65536,
                    timeout_secs: 3,
                },
            )?,
        })
    } else {
        None
    };
    let mut registered = Vec::new();
    if !config.registered.is_empty() {
        let source = discovery.as_ref().ok_or(Error::Configuration)?;
        let address = address.ok_or(Error::Configuration)?;
        let port = port.ok_or(Error::Configuration)?;
        if config.registered.len() > 32 {
            return Err(Error::Configuration);
        }
        let mut entries = Vec::new();
        for item in &config.registered {
            entries.push(metric_catalog::RegisteredContract {
                object_id: item.object_id.clone(),
                source_version: item.source_version,
                contract: serde_json::to_value(&item.contract).map_err(|_| Error::Configuration)?,
            });
        }
        let source_ids = directory
            .check_registered(&config.workspace, &entries)
            .await
            .map_err(|_| Error::Configuration)?;
        for (item, source_id) in config.registered.iter().zip(source_ids) {
            if item.contract.connection != source.connection
                || !source.paths.contains(&item.contract.path)
            {
                return Err(Error::Configuration);
            }
            let reader = LocalReader::at(
                address,
                port,
                &credential,
                Limits {
                    rows: item.max_rows,
                    bytes: item.max_bytes,
                    timeout_secs: item.timeout_secs,
                },
            )?
            .bind_registered(RegisteredBinding {
                contract: item.contract.clone(),
                policy: item.policy.clone(),
                evidence: item.evidence.clone(),
                expires_at: item.expires_at,
                grain: item.grain,
                columns: item.columns.clone(),
            })?;
            registered.push(metric_api::RegisteredReader {
                object_id: item.object_id.clone(),
                source_version: item.source_version,
                source_id,
                version: item.version,
                reader,
                config: serde_json::to_vec(item).map_err(|_| Error::Configuration)?,
            });
        }
    }
    metric_api::managed_with_discovery(
        directory,
        metric_api::ManagedSetup {
            workspace: config.workspace,
            source: config.source,
            source_version: config.source_version,
            bindings: readers,
            registered,
            quota: config.quota,
            discovery,
        },
    )
    .await
    .map_err(|_| Error::Configuration)
}
