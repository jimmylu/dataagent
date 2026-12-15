use std::collections::BTreeMap;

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
}

pub fn reader() -> Result<BoundReader, Error> {
    let config = std::env::var("METRIC_DORIS_CONFIG").map_err(|_| Error::Configuration)?;
    let source: Source = serde_json::from_str(&config).map_err(|_| Error::Configuration)?;
    let password = std::env::var("METRIC_DORIS_PASSWORD").map_err(|_| Error::Configuration)?;
    bind(source, &password)
}

fn bind(source: Source, password: &str) -> Result<BoundReader, Error> {
    let limits = Limits {
        rows: source.max_rows,
        bytes: source.max_bytes,
        timeout_secs: source.timeout_secs,
    };
    LocalReader::new(source.port, password, limits)?.bind(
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
    quota: Option<usize>,
    workspace: String,
    source: String,
    source_version: i64,
    bindings: Vec<Binding>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    version: i64,
    reader: Source,
}

pub(super) async fn managed(directory: metric_catalog::Directory) -> Result<axum::Router, Error> {
    let raw = std::env::var("METRIC_MANAGED_CONFIG").map_err(|_| Error::Configuration)?;
    let config: Managed = serde_json::from_str(&raw).map_err(|_| Error::Configuration)?;
    let password = std::env::var("METRIC_DORIS_PASSWORD").map_err(|_| Error::Configuration)?;
    let mut readers = BTreeMap::new();
    for binding in config.bindings {
        let bytes = serde_json::to_vec(&binding.reader).map_err(|_| Error::Configuration)?;
        let reader = bind(binding.reader, &password)?;
        if readers.insert(binding.version, (reader, bytes)).is_some() {
            return Err(Error::Configuration);
        }
    }
    metric_api::managed_routes(
        directory,
        config.workspace,
        config.source,
        config.source_version,
        readers,
        config.quota,
    )
    .await
    .map_err(|_| Error::Configuration)
}
