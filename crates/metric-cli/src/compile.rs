use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::Args;
use metric_compiler::{
    CompileError, ErrorCode, Stage,
    contract::{
        Catalog, CompileRequest, CompileResponse, ErrorResponse, MAX_REQUEST_BYTES,
        MetricViewInput, SEMANTIC_PROFILE, check_request_size,
    },
};

#[derive(Args)]
pub struct Inputs {
    /// 完整JSON请求路径，- 表示stdin。
    #[arg(long, conflicts_with_all = ["name", "metric_view", "catalog", "query"])]
    request: Option<PathBuf>,
    /// 语义视图名称。
    #[arg(long, required_unless_present = "request")]
    name: Option<String>,
    /// YAML定义体路径。
    #[arg(long, required_unless_present = "request")]
    metric_view: Option<PathBuf>,
    /// JSON目录文档路径。
    #[arg(long, required_unless_present = "request")]
    catalog: Option<PathBuf>,
    /// 消费查询路径，- 表示stdin。
    #[arg(long, required_unless_present = "request")]
    query: Option<PathBuf>,
}

fn input_error(error: impl std::fmt::Display) -> CompileError {
    CompileError::new(
        ErrorCode::InputIoError,
        Stage::Request,
        "",
        error.to_string(),
    )
}

pub(crate) fn read(path: &Path, allow_stdin: bool) -> Result<Vec<u8>, CompileError> {
    let input: Box<dyn Read> = if allow_stdin && path == Path::new("-") {
        Box::new(io::stdin().lock())
    } else {
        Box::new(File::open(path).map_err(input_error)?)
    };
    let mut bytes = Vec::new();
    input
        .take(MAX_REQUEST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(input_error)?;
    check_request_size(bytes.len())?;
    Ok(bytes)
}

impl Inputs {
    pub(crate) fn load(self) -> Result<CompileRequest, CompileError> {
        if let Some(path) = self.request {
            return CompileRequest::from_json(&read(&path, true)?);
        }
        let (Some(name), Some(view), Some(catalog), Some(query)) =
            (self.name, self.metric_view, self.catalog, self.query)
        else {
            return Err(CompileError::new(
                ErrorCode::InvalidRequest,
                Stage::Request,
                "",
                "缺少编译参数",
            ));
        };
        let request = CompileRequest {
            input_dialect: "postgresql".into(),
            semantic_profile: SEMANTIC_PROFILE.into(),
            metric_view: MetricViewInput {
                name,
                definition: String::from_utf8(read(&view, false)?).map_err(input_error)?,
            },
            catalog: Catalog::from_json(&read(&catalog, false)?)?,
            query: String::from_utf8(read(&query, true)?).map_err(input_error)?,
        };
        let bytes = serde_json::to_vec(&request)
            .map_err(|error| CompileError::internal(error.to_string()))?;
        check_request_size(bytes.len())?;
        Ok(request)
    }
}

fn compile(inputs: Inputs) -> Result<CompileResponse, CompileError> {
    Ok(metric_compiler::compile(&inputs.load()?)?.response())
}

pub fn run(inputs: Inputs) -> io::Result<ExitCode> {
    write_result(compile(inputs), io::stdout().lock(), io::stderr().lock())
}

fn write_result(
    result: Result<CompileResponse, CompileError>,
    mut stdout: impl Write,
    mut stderr: impl Write,
) -> io::Result<ExitCode> {
    match result {
        Ok(response) => {
            writeln!(stdout, "{}", serde_json::to_string(&response)?)?;
            Ok(ExitCode::SUCCESS)
        }
        Err(error) => {
            let status = if error.code == ErrorCode::InternalError {
                ExitCode::FAILURE
            } else {
                ExitCode::from(2)
            };
            writeln!(
                stderr,
                "{}",
                serde_json::to_string(&ErrorResponse::from(error))?
            )?;
            Ok(status)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_failure_uses_stderr_and_exit_one() -> io::Result<()> {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let status = write_result(
            Err(CompileError::internal("/private/path")),
            &mut stdout,
            &mut stderr,
        )?;
        assert_eq!(status, ExitCode::from(1));
        assert!(stdout.is_empty());
        let body: serde_json::Value = serde_json::from_slice(&stderr)?;
        assert_eq!(body["error"]["code"], "INTERNAL_ERROR");
        assert_eq!(body["error"]["stage"], "internal");
        assert_eq!(body["error"]["path"], "");
        assert!(!body.to_string().contains("/private/path"));
        Ok(())
    }
}
