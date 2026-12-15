use std::{net::SocketAddr, path::PathBuf, process::ExitCode, time::Duration};

use clap::{Args, Subcommand};
use metric_catalog::valid_name;
use metric_compiler::contract::MAX_REQUEST_BYTES;
use reqwest::{Client, redirect};
use serde_json::Value;

#[derive(Subcommand)]
pub enum Audit {
    List,
}

#[derive(Subcommand)]
pub enum Command {
    #[command(skip)]
    AuditList,
    #[command(skip)]
    Ddl(DdlArgs),
    Status {
        id: String,
    },
    Cancel {
        id: String,
    },
    Recover {
        id: String,
        #[arg(long)]
        request: PathBuf,
    },
    Revoke {
        name: String,
        #[arg(long)]
        request: PathBuf,
    },
    Create(WriteArgs),
    Save {
        name: String,
        #[command(flatten)]
        input: WriteArgs,
    },
    Show {
        name: String,
        revision: i64,
    },
    Lineage {
        name: String,
        revision: i64,
    },
    Check {
        name: String,
        #[arg(long)]
        request: PathBuf,
    },
    Publish {
        name: String,
        #[command(flatten)]
        input: WriteArgs,
    },
    Rollback {
        name: String,
        #[command(flatten)]
        input: WriteArgs,
    },
    History {
        name: String,
    },
    Query {
        #[arg(long)]
        request: PathBuf,
        #[arg(long)]
        id: Option<String>,
    },
    List {
        #[arg(long)]
        after: Option<String>,
    },
}

#[derive(Args)]
pub struct DdlArgs {
    #[arg(long)]
    request: PathBuf,
    #[arg(long)]
    key: Option<String>,
}

#[derive(Args)]
pub struct WriteArgs {
    #[arg(long)]
    request: PathBuf,
    #[arg(long)]
    key: String,
}

enum Failure {
    Input,
    Service,
}

async fn request(command: Command) -> Result<(u16, Value), Failure> {
    let address = std::env::var("METRIC_CATALOG_ADDR")
        .ok()
        .and_then(|raw| raw.parse::<SocketAddr>().ok())
        .filter(|address| address.ip().is_loopback() && address.port() != 0)
        .ok_or(Failure::Service)?;
    let token = std::env::var("METRIC_CATALOG_TOKEN").map_err(|_| Failure::Service)?;
    let client = Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| Failure::Service)?;
    let url = format!("http://{address}/v1/assets/models");
    let query_url = |raw: &str| {
        if !uuid::Uuid::parse_str(raw).is_ok_and(|id| {
            id.to_string() == raw
                && id.get_version_num() == 4
                && id.get_variant() == uuid::Variant::RFC4122
        }) {
            return Err(Failure::Input);
        }
        Ok(format!("http://{address}/v1/assets/queries/{raw}"))
    };
    let post = |url: String, request: PathBuf| {
        let body = crate::compile::read(&request, true).map_err(|_| Failure::Input)?;
        Ok(client
            .post(url)
            .header("Content-Type", "application/json")
            .body(body))
    };
    let write = |url: String, input: WriteArgs| {
        let body = crate::compile::read(&input.request, true).map_err(|_| Failure::Input)?;
        Ok(client
            .post(url)
            .header("Content-Type", "application/json")
            .header("Idempotency-Key", input.key)
            .body(body))
    };
    let builder = match command {
        Command::AuditList => client.get(format!("http://{address}/v1/assets/audit")),
        Command::Ddl(input) => {
            let builder = post(format!("http://{address}/v1/assets/ddl"), input.request)?;
            match input.key {
                Some(key) => builder.header("Idempotency-Key", key),
                None => builder,
            }
        }
        Command::Status { id } => client.get(query_url(&id)?),
        Command::Cancel { id } => client.delete(query_url(&id)?),
        Command::Recover { id, request } => post(format!("{}/recover", query_url(&id)?), request)?,
        Command::Revoke { name, request } if valid_name(&name) => {
            post(format!("{url}/{name}/revoke"), request)?
        }
        Command::Create(input) => write(url, input)?,
        Command::Save { name, input } if valid_name(&name) => {
            write(format!("{url}/{name}/revisions"), input)?
        }
        Command::Publish { name, input } if valid_name(&name) => {
            write(format!("{url}/{name}/publications"), input)?
        }
        Command::Rollback { name, input } if valid_name(&name) => {
            write(format!("{url}/{name}/rollback"), input)?
        }
        Command::History { name } if valid_name(&name) => {
            client.get(format!("{url}/{name}/publications"))
        }
        Command::Query { request, id } => {
            let raw = id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            post(query_url(&raw)?, request)?
        }
        Command::Show { name, revision } if valid_name(&name) && revision > 0 => {
            client.get(format!("{url}/{name}/revisions/{revision}"))
        }
        Command::Lineage { name, revision } if valid_name(&name) && revision > 0 => {
            client.get(format!("{url}/{name}/revisions/{revision}/lineage"))
        }
        Command::Check { name, request } if valid_name(&name) => {
            let body = crate::compile::read(&request, true).map_err(|_| Failure::Input)?;
            client
                .post(format!("{url}/{name}/check"))
                .header("Content-Type", "application/json")
                .body(body)
        }
        Command::List { after: Some(after) } if valid_name(&after) => {
            client.get(format!("{url}?after={after}"))
        }
        Command::List { after: None } => client.get(url),
        _ => return Err(Failure::Input),
    };
    let mut response = builder
        .bearer_auth(token)
        .send()
        .await
        .map_err(|_| Failure::Service)?;
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Failure::Service)? {
        if chunk.len() > MAX_REQUEST_BYTES + 1024 - bytes.len() {
            return Err(Failure::Service);
        }
        bytes.extend_from_slice(&chunk);
    }
    let value = serde_json::from_slice(&bytes).map_err(|_| Failure::Service)?;
    Ok((status, value))
}

pub fn invalid_arguments() -> ExitCode {
    eprintln!(r#"{{"error":{{"code":"INVALID_REQUEST"}}}}"#);
    ExitCode::from(2)
}

pub async fn run(command: Command) -> ExitCode {
    match request(command).await {
        Ok((200..=202, body)) => {
            println!("{body}");
            ExitCode::SUCCESS
        }
        Ok((status, body)) if (400..600).contains(&status) && body["error"]["code"].is_string() => {
            let error = &body["error"];
            let mut detail = serde_json::json!({"code":error["code"]});
            if error["code"] == "INVALID_DDL" && error["offset"].is_u64() {
                detail["offset"] = error["offset"].clone();
            }
            if error["code"] == "RETIREMENT_BLOCKED"
                && let Some(labels) = error["blockers"].as_array()
            {
                detail["blockers"] = Value::Array(
                    labels
                        .iter()
                        .filter(|label| {
                            matches!(label.as_str(), Some("publication" | "dependency" | "query"))
                        })
                        .cloned()
                        .collect(),
                );
            }
            eprintln!("{}", serde_json::json!({"error":detail}));
            ExitCode::from(if status < 500 { 2 } else { 1 })
        }
        Err(Failure::Input) => invalid_arguments(),
        _ => {
            eprintln!(r#"{{"error":{{"code":"CATALOG_UNAVAILABLE"}}}}"#);
            ExitCode::FAILURE
        }
    }
}
