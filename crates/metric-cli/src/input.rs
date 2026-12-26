use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

use clap::Args;
use metric_client::MAX_REQUEST_BYTES;
use serde::Serialize;
use serde_json::{Value, json, value::RawValue};

#[derive(Args)]
pub struct Inputs {
    #[arg(long, conflicts_with_all = ["name", "metric_view", "catalog", "query"], help = "完整 JSON 请求路径，- 表示 stdin")]
    request: Option<PathBuf>,
    #[arg(long, required_unless_present = "request")]
    name: Option<String>,
    #[arg(long, required_unless_present = "request")]
    metric_view: Option<PathBuf>,
    #[arg(long, required_unless_present = "request")]
    catalog: Option<PathBuf>,
    #[arg(
        long,
        required_unless_present = "request",
        help = "消费查询路径，- 表示 stdin"
    )]
    query: Option<PathBuf>,
}

pub enum InputError {
    Io,
    Limit,
    Catalog,
    Arguments,
    Source,
}

pub fn read(path: &Path) -> Result<Vec<u8>, InputError> {
    if path == Path::new("-") {
        bounded(io::stdin().lock())
    } else {
        file(path)
    }
}

fn file(path: &Path) -> Result<Vec<u8>, InputError> {
    bounded(File::open(path).map_err(|_| InputError::Io)?)
}

fn bounded(input: impl Read) -> Result<Vec<u8>, InputError> {
    let mut bytes = Vec::new();
    input
        .take(MAX_REQUEST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| InputError::Io)?;
    check_size(bytes)
}

fn check_size(bytes: Vec<u8>) -> Result<Vec<u8>, InputError> {
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(InputError::Limit);
    }
    Ok(bytes)
}

#[derive(Serialize)]
struct Request<'a> {
    input_dialect: &'static str,
    semantic_profile: &'static str,
    metric_view: Value,
    catalog: &'a RawValue,
    query: String,
}

impl Inputs {
    pub fn load(self) -> Result<Vec<u8>, InputError> {
        if let Some(path) = self.request {
            return read(&path);
        }
        let (Some(name), Some(view), Some(catalog), Some(query)) =
            (self.name, self.metric_view, self.catalog, self.query)
        else {
            return Err(InputError::Arguments);
        };
        let definition = String::from_utf8(file(&view)?).map_err(|_| InputError::Io)?;
        let catalog = file(&catalog)?;
        let request = Request {
            input_dialect: "postgresql",
            semantic_profile: "metric_pg@1",
            metric_view: json!({ "name":name, "definition":definition }),
            catalog: serde_json::from_slice(&catalog).map_err(|_| InputError::Catalog)?,
            query: String::from_utf8(read(&query)?).map_err(|_| InputError::Io)?,
        };
        check_size(serde_json::to_vec(&request).map_err(|_| InputError::Arguments)?)
    }
}

/// 外部语义文档的格式，取值与服务端 `format` 字段一致。
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Dialect {
    #[value(name = "unity_metric_view")]
    UnityMetricView,
    #[value(name = "ossie")]
    Ossie,
}

#[derive(Args)]
pub struct Assess {
    #[arg(long, conflicts_with_all = ["format", "document", "catalog"], help = "完整 JSON 请求路径，- 表示 stdin")]
    request: Option<PathBuf>,
    #[arg(
        long,
        value_enum,
        required_unless_present = "request",
        help = "外部文档格式"
    )]
    format: Option<Dialect>,
    #[arg(
        long,
        required_unless_present = "request",
        help = "外部语义文档路径，- 表示 stdin"
    )]
    document: Option<PathBuf>,
    #[arg(long, help = "来源表 catalog 的 JSON 路径；省略时不做本地校验")]
    catalog: Option<PathBuf>,
}

#[derive(Serialize)]
struct Assessment<'a> {
    format: &'static str,
    document: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    catalog: Option<&'a RawValue>,
}

impl Assess {
    pub fn load(self) -> Result<Vec<u8>, InputError> {
        if let Some(path) = self.request {
            return read(&path);
        }
        let (Some(format), Some(document)) = (self.format, self.document) else {
            return Err(InputError::Arguments);
        };
        let document = String::from_utf8(read(&document)?).map_err(|_| InputError::Io)?;
        let catalog = self.catalog.as_deref().map(file).transpose()?;
        let request = Assessment {
            format: match format {
                Dialect::UnityMetricView => "unity_metric_view",
                Dialect::Ossie => "ossie",
            },
            document,
            catalog: catalog
                .as_deref()
                .map(serde_json::from_slice)
                .transpose()
                .map_err(|_| InputError::Catalog)?,
        };
        check_size(serde_json::to_vec(&request).map_err(|_| InputError::Arguments)?)
    }
}
