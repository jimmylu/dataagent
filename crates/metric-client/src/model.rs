use serde_json::Value;

use crate::{Client, Endpoint, Failure, send};

pub enum CatalogRequest {
    Register(Write),
    /// 查询固定某个表版本的模型版本；`compare` 给出对照版本时附带差异与判定。
    Dependents {
        target: String,
        version: Option<i64>,
        compare: Option<i64>,
        model: Option<String>,
    },
    /// 外部目录实例的同步与只读描述。
    External {
        instance: String,
        request: ExternalRequest,
    },
    AuditList,
    Ddl {
        request: Vec<u8>,
        key: Option<String>,
    },
    Status {
        id: String,
    },
    Cancel {
        id: String,
    },
    Recover {
        id: String,
        request: Vec<u8>,
    },
    Revoke {
        name: String,
        request: Vec<u8>,
    },
    Create(Write),
    Save {
        name: String,
        input: Write,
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
        request: Vec<u8>,
    },
    Publish {
        name: String,
        input: Write,
    },
    Rollback {
        name: String,
        input: Write,
    },
    History {
        name: String,
    },
    Query {
        request: Vec<u8>,
        id: Option<String>,
    },
    List {
        after: Option<String>,
    },
}

pub struct Write {
    pub request: Vec<u8>,
    pub key: String,
}

pub enum ExternalRequest {
    /// 启动同步；同一键重放得到同一作业。
    Start {
        key: String,
    },
    Run {
        run: String,
    },
    Cancel {
        run: String,
    },
    Status,
    Events {
        after: Option<i64>,
        limit: Option<i64>,
    },
    /// 已提交且可见的外部描述；`snapshot` 用于在翻页期间固定同一次提交。
    Objects {
        after: Option<i64>,
        limit: Option<i64>,
        snapshot: Option<i64>,
    },
}

/// 本地校验后拼出外部目录入口的方法与地址；任何一项不合法都不发起请求。
fn external_url(
    origin: &str,
    instance: &str,
    request: &ExternalRequest,
) -> Result<(reqwest::Method, String), Failure> {
    use ExternalRequest as Request;
    use reqwest::Method;
    if !valid_name(instance) {
        return Err(Failure::Input);
    }
    let base = format!("{origin}/v1/catalog/external/{instance}");
    let run_url = |run: &str| {
        uuid::Uuid::parse_str(run)
            .is_ok_and(|id| id.to_string() == run)
            .then(|| format!("{base}/sync/{run}"))
            .ok_or(Failure::Input)
    };
    let paged = |tail: &str, pairs: &[(&str, Option<i64>)]| {
        let mut url = format!("{base}/{tail}");
        for (index, (key, value)) in pairs
            .iter()
            .filter_map(|(key, value)| Some((key, (*value)?)))
            .enumerate()
        {
            let floor = i64::from(*key == "limit");
            if value < floor || (*key == "limit" && value > 100) {
                return Err(Failure::Input);
            }
            url.push(if index == 0 { '?' } else { '&' });
            url.push_str(&format!("{key}={value}"));
        }
        Ok(url)
    };
    Ok(match request {
        Request::Start { key }
            if (1..=64).contains(&key.len())
                && key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')) =>
        {
            (Method::POST, format!("{base}/sync"))
        }
        Request::Run { run } => (Method::GET, run_url(run)?),
        Request::Cancel { run } => (Method::DELETE, run_url(run)?),
        Request::Status => (Method::GET, base),
        Request::Events { after, limit } => (
            Method::GET,
            paged("events", &[("after", *after), ("limit", *limit)])?,
        ),
        Request::Objects {
            after,
            limit,
            snapshot,
        } => (
            Method::GET,
            paged(
                "objects",
                &[
                    ("after", *after),
                    ("limit", *limit),
                    ("snapshot", *snapshot),
                ],
            )?,
        ),
        Request::Start { .. } => return Err(Failure::Input),
    })
}

pub(super) fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= 63
        && matches!(bytes.next(), Some(b'a'..=b'z' | b'_'))
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn valid_target(target: &str) -> bool {
    if uuid::Uuid::parse_str(target).is_ok_and(|id| !id.is_nil() && id.to_string() == target) {
        return true;
    }
    let parts: Vec<_> = target.split('.').collect();
    matches!(parts.len(), 1 | 3) && parts.into_iter().all(valid_name)
}

/// 本地校验后拼出依赖查询地址；任何一项不合法都不发起请求。
fn dependents_url(
    origin: &str,
    target: &str,
    version: Option<i64>,
    compare: Option<i64>,
    model: Option<&str>,
) -> Result<String, Failure> {
    if !valid_target(target)
        || [version, compare]
            .into_iter()
            .flatten()
            .any(|number| number < 1)
        || (compare.is_some() && compare == version)
        || model.is_some_and(|name| !valid_name(name))
    {
        return Err(Failure::Input);
    }
    let mut url = format!("{origin}/v1/catalog/objects/{target}/dependents");
    let pairs = [
        ("version", version.map(|number| number.to_string())),
        ("compare", compare.map(|number| number.to_string())),
        ("model", model.map(str::to_owned)),
    ];
    for (index, (key, value)) in pairs
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)))
        .enumerate()
    {
        url.push(if index == 0 { '?' } else { '&' });
        url.push_str(key);
        url.push('=');
        url.push_str(&value);
    }
    Ok(url)
}

impl Client {
    pub async fn catalog(&self, command: CatalogRequest, token: &str) -> Result<Value, Failure> {
        use CatalogRequest as Command;
        let origin = &self.origin;
        let client = &self.http;
        let url = format!("{origin}/v1/assets/models");
        let query_url = |raw: &str| {
            if !uuid::Uuid::parse_str(raw).is_ok_and(|id| {
                id.to_string() == raw
                    && id.get_version_num() == 4
                    && id.get_variant() == uuid::Variant::RFC4122
            }) {
                return Err(Failure::Input);
            }
            Ok(format!("{origin}/v1/assets/queries/{raw}"))
        };
        let write = |url: String, input: Write| {
            self.post(url, input.request)
                .map(|builder| builder.header("Idempotency-Key", input.key))
        };
        let builder = match command {
            Command::Register(input) => write(format!("{origin}/v1/catalog/tables"), input)?,
            Command::Dependents {
                target,
                version,
                compare,
                model,
            } => client.get(dependents_url(
                origin,
                &target,
                version,
                compare,
                model.as_deref(),
            )?),
            Command::External { instance, request } => {
                let (method, url) = external_url(origin, &instance, &request)?;
                let builder = client.request(method, url);
                match request {
                    ExternalRequest::Start { key } => builder.header("Idempotency-Key", key),
                    _ => builder,
                }
            }
            Command::AuditList => client.get(format!("{origin}/v1/assets/audit")),
            Command::Ddl { request, key } => {
                let builder = self.post(format!("{origin}/v1/assets/ddl"), request)?;
                match key {
                    Some(key) => builder.header("Idempotency-Key", key),
                    None => builder,
                }
            }
            Command::Status { id } => client.get(query_url(&id)?),
            Command::Cancel { id } => client.delete(query_url(&id)?),
            Command::Recover { id, request } => {
                self.post(format!("{}/recover", query_url(&id)?), request)?
            }
            Command::Revoke { name, request } if valid_name(&name) => {
                self.post(format!("{url}/{name}/revoke"), request)?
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
                self.post(query_url(&raw)?, request)?
            }
            Command::Show { name, revision } if valid_name(&name) && revision > 0 => {
                client.get(format!("{url}/{name}/revisions/{revision}"))
            }
            Command::Lineage { name, revision } if valid_name(&name) && revision > 0 => {
                client.get(format!("{url}/{name}/revisions/{revision}/lineage"))
            }
            Command::Check { name, request } if valid_name(&name) => {
                self.post(format!("{url}/{name}/check"), request)?
            }
            Command::List { after: Some(after) } if valid_name(&after) => {
                client.get(format!("{url}?after={after}"))
            }
            Command::List { after: None } => client.get(url),
            _ => return Err(Failure::Input),
        };
        send(builder.bearer_auth(token), Endpoint::Catalog).await
    }
}

pub(super) fn error_fields(code: &str, error: &Value, detail: &mut Value) {
    if code == "INVALID_DDL" && error["offset"].is_u64() {
        detail["offset"] = error["offset"].clone();
    }
    if code == "RETIREMENT_BLOCKED"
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
}
