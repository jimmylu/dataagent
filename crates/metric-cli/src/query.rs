use std::collections::BTreeMap;
use std::io::{self, Write};
use std::process::ExitCode;

use clap::Args;
use metric_compiler::ErrorCode;
use metric_compiler::backend::Reason;
use metric_compiler::contract::Column;
use metric_doris::{BoundReader, Error, ItemsBinding, Limits, LocalReader};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::compile;

#[derive(Args)]
pub struct QueryArgs {
    #[arg(long, help = "受信数据源名称，目前仅支持 local")]
    source: String,
    #[command(flatten)]
    inputs: compile::Inputs,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    port: u16,
    table: String,
    grain: Option<bool>,
    columns: BTreeMap<String, bool>,
    max_rows: usize,
    max_bytes: usize,
    timeout_secs: u16,
}

fn reader() -> Result<BoundReader, Error> {
    let config = std::env::var("METRIC_DORIS_CONFIG").map_err(|_| Error::Configuration)?;
    let source: Source = serde_json::from_str(&config).map_err(|_| Error::Configuration)?;
    let password = std::env::var("METRIC_DORIS_PASSWORD").map_err(|_| Error::Configuration)?;
    let limits = Limits {
        rows: source.max_rows,
        bytes: source.max_bytes,
        timeout_secs: source.timeout_secs,
    };
    LocalReader::new(source.port, &password, limits)?.bind_items(ItemsBinding {
        table: source.table,
        grain: source.grain,
        columns: source.columns,
    })
}

#[derive(Serialize)]
struct Response<'id> {
    query_id: &'id str,
    schema: Vec<Column>,
    rows: Vec<Vec<Option<String>>>,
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
        let code = match error {
            Error::Configuration => return Self::failed("SOURCE_CONFIGURATION", "source"),
            Error::InvalidRequest => return Self::rejected("INVALID_REQUEST", "compile"),
            Error::Rejected(reason) => {
                let code = match reason {
                    Reason::DataLoss => "DATA_LOSS",
                    Reason::MissingSourceFact => "MISSING_SOURCE_FACT",
                    Reason::ReadBlocked => "READ_BLOCKED",
                    Reason::UnknownBuild => "UNKNOWN_BUILD",
                    Reason::UnverifiedCombination => "UNVERIFIED_COMBINATION",
                    _ => "POLICY_BLOCKED",
                };
                return Self::rejected(code, "policy");
            }
            Error::Connection => "CONNECTION_FAILED",
            Error::Session => "SESSION_FAILED",
            Error::UnsupportedType => "UNSUPPORTED_TYPE",
            Error::Query => "QUERY_FAILED",
            Error::Timeout => "TIMEOUT",
            Error::Overflow => "OVERFLOW",
            Error::DivideByZero => "DIVIDE_BY_ZERO",
            Error::Schema => "SCHEMA_MISMATCH",
            Error::Value => "INVALID_VALUE",
            Error::RowLimit => "ROW_LIMIT",
            Error::ByteLimit => "BYTE_LIMIT",
        };
        Self::failed(code, "execute")
    }
}

fn execute(inputs: QueryArgs, id: &str) -> Result<Response<'_>, Failure> {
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
    let result = reader()?.execute(&request)?;
    let rows = result.text_rows()?;
    Ok(Response {
        query_id: id,
        schema: result.schema,
        rows,
    })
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
