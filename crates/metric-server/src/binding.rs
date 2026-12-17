use std::collections::BTreeMap;

use metric_db_host::{Host, Resolver};
use metric_doris::{BoundReader, Error, ItemsBinding, Limits, LocalReader, Model};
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
    let discovery = if let Some(source) = config.discovery {
        let address = resolver
            .resolve(&source.host)
            .await
            .map_err(|_| Error::Configuration)?;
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
    metric_api::managed_with_discovery(
        directory,
        config.workspace,
        config.source,
        config.source_version,
        readers,
        config.quota,
        discovery,
    )
    .await
    .map_err(|_| Error::Configuration)
}
