use std::collections::BTreeMap;
use std::io::{self, Write};
use std::process::ExitCode;

use clap::Args;
use metric_compiler::ErrorCode;
use metric_doris::{BoundReader, Error, ItemsBinding, Limits, LocalReader, Model, QueryResponse};
use serde::Deserialize;
use uuid::Uuid;

use crate::compile;

#[derive(Args)]
pub struct QueryArgs {
    #[arg(long, help = "受信数据源名称，目前仅支持 local")]
    source: String,
    #[command(flatten)]
    inputs: compile::Inputs,
}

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

pub async fn managed(directory: metric_catalog::Directory) -> Result<axum::Router, Error> {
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

struct Failure {
    code: &'static str,
    stage: &'static str,
    status: ExitCode,
}

impl Failure {
    fn rejected(code: &'static str, stage: &'static str) -> Self {
        Self {
            code,
            stage,
            status: ExitCode::from(2),
        }
    }

    fn failed(code: &'static str, stage: &'static str) -> Self {
        Self {
            code,
            stage,
            status: ExitCode::FAILURE,
        }
    }

    fn write(self, id: &str) -> io::Result<ExitCode> {
        let error = serde_json::json!({
            "query_id": id,
            "error": {"code": self.code, "stage": self.stage}
        });
        writeln!(io::stderr().lock(), "{error}")?;
        Ok(self.status)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let (code, stage) = error.classification();
        match error {
            Error::InvalidRequest | Error::Rejected(_) => Self::rejected(code, stage),
            _ => Self::failed(code, stage),
        }
    }
}

fn execute(inputs: QueryArgs, id: &str) -> Result<QueryResponse<'_>, Failure> {
    if inputs.source != "local" {
        return Err(Failure::rejected("UNKNOWN_SOURCE", "source"));
    }
    let request = inputs.inputs.load().map_err(|error| {
        if error.code == ErrorCode::InternalError {
            Failure::failed("INTERNAL_ERROR", "internal")
        } else {
            Failure::rejected(error.code.as_str(), error.stage.as_str())
        }
    })?;
    Ok(reader()?.execute(&request)?.response(id)?)
}

pub fn invalid_arguments() -> io::Result<ExitCode> {
    Failure::rejected("INVALID_ARGUMENTS", "request").write(&Uuid::new_v4().to_string())
}

pub fn run(inputs: QueryArgs) -> io::Result<ExitCode> {
    let id = Uuid::new_v4().to_string();
    match execute(inputs, &id) {
        Ok(response) => {
            writeln!(io::stdout().lock(), "{}", serde_json::to_string(&response)?)?;
            Ok(ExitCode::SUCCESS)
        }
        Err(error) => error.write(&id),
    }
}
