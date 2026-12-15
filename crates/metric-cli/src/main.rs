use std::{env, process::ExitCode};

use clap::{Parser, Subcommand};
use input::{InputError, Inputs};
use metric_client::{Client, Failure, QueryId};
use serde_json::{Value, json};

mod input;
mod model;

#[derive(Parser)]
#[command(
    name = "metric",
    version,
    about = "通过 METRIC_CATALOG_ADDR（回环 IP:端口或双向 TLS 的 https://主机:端口）维护、发布和消费语义模型"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "通过服务编译语义查询，输出 JSON")]
    Compile(Inputs),
    #[command(about = "请求服务执行只读查询")]
    Query {
        #[arg(long, help = "数据源名称，目前仅支持 local")]
        source: String,
        #[command(flatten)]
        inputs: Inputs,
    },
    #[command(flatten)]
    Catalog(model::Commands),
}

enum Error {
    Input(InputError),
    Client(Failure),
}

impl From<InputError> for Error {
    fn from(error: InputError) -> Self {
        Self::Input(error)
    }
}

impl From<Failure> for Error {
    fn from(error: Failure) -> Self {
        Self::Client(error)
    }
}

fn setting(name: &str) -> Result<String, Failure> {
    env::var(name).map_err(|_| Failure::Service)
}

fn client() -> Result<Client, Failure> {
    let address = setting("METRIC_CATALOG_ADDR")?;
    match (
        env::var_os("METRIC_CLIENT_CERT_FILE"),
        env::var_os("METRIC_CLIENT_KEY_FILE"),
        env::var_os("METRIC_SERVER_CA_FILE"),
    ) {
        (None, None, None) => Client::new(address.parse().map_err(|_| Failure::Service)?),
        (Some(cert), Some(key), Some(ca)) => {
            Client::https(&address, cert.as_ref(), key.as_ref(), ca.as_ref())
        }
        _ => Err(Failure::Service),
    }
}

async fn run(command: Command, id: Option<&QueryId>) -> Result<Value, Error> {
    Ok(match command {
        Command::Compile(inputs) => {
            let body = inputs.load()?;
            client()?.compile(body).await?
        }
        Command::Query { source, inputs } => {
            if source != "local" {
                return Err(InputError::Source.into());
            }
            let body = inputs.load()?;
            client()?
                .query(
                    id.ok_or(InputError::Arguments)?,
                    body,
                    &setting("METRIC_QUERY_TOKEN")?,
                )
                .await?
        }
        Command::Catalog(command) => {
            client()?
                .catalog(command.load()?, &setting("METRIC_CATALOG_TOKEN")?)
                .await?
        }
    })
}

fn report(error: Error, id: Option<&QueryId>, catalog: bool) -> ExitCode {
    let (status, detail) = match error {
        Error::Client(Failure::Rejected { status, detail }) => {
            (if status < 500 { 2 } else { 1 }, detail)
        }
        Error::Client(Failure::Service) => {
            let code = if catalog {
                "CATALOG_UNAVAILABLE"
            } else {
                "SERVICE_UNAVAILABLE"
            };
            (1, json!({"code":code}))
        }
        Error::Client(Failure::Input) => (2, json!({"code":"INVALID_REQUEST"})),
        Error::Input(_) if catalog => (2, json!({"code":"INVALID_REQUEST"})),
        Error::Input(input) => {
            let (code, stage, path) = match input {
                InputError::Source => ("UNKNOWN_SOURCE", "source", ""),
                InputError::Io => ("INPUT_IO_ERROR", "request", ""),
                InputError::Limit => ("RESOURCE_LIMIT", "request", ""),
                InputError::Catalog => ("INVALID_REQUEST", "request", "/catalog"),
                InputError::Arguments => ("INVALID_ARGUMENTS", "request", ""),
            };
            let mut detail = json!({"code":code,"stage":stage});
            if id.is_none() {
                detail["path"] = json!(path);
            }
            (2, detail)
        }
    };
    let mut body = json!({"error":detail});
    if let Some(id) = id {
        body["query_id"] = json!(id.to_string());
    }
    eprintln!("{body}");
    ExitCode::from(status)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let name = env::args_os().nth(1);
    let name = name.as_deref().and_then(|arg| arg.to_str());
    let id = (name == Some("query")).then(QueryId::generate);
    let catalog = matches!(name, Some("model" | "audit" | "ddl"));
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) if error.use_stderr() => {
            return report(InputError::Arguments.into(), id.as_ref(), catalog);
        }
        Err(error) => error.exit(),
    };
    match run(cli.command, id.as_ref()).await {
        Ok(body) => {
            println!("{body}");
            ExitCode::SUCCESS
        }
        Err(error) => report(error, id.as_ref(), catalog),
    }
}
