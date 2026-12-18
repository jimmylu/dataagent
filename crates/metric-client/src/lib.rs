//! 回环 HTTP 与双向 TLS 服务的异步客户端。
use std::{net::SocketAddr, path::Path, time::Duration};

use metric_tls::Credentials;
use reqwest::{RequestBuilder, redirect};
use serde_json::{Value, json};
use uuid::Uuid;

pub mod console;
mod model;
pub use model::{CatalogRequest, ExternalRequest, Write};

pub const MAX_REQUEST_BYTES: usize = 256 * 1024;
const MAX_RESPONSE_BYTES: usize = MAX_REQUEST_BYTES + 1024;

#[derive(Debug)]
pub enum Failure {
    Input,
    Service,
    Rejected { status: u16, detail: Value },
}

impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input => formatter.write_str("invalid request"),
            Self::Service => formatter.write_str("service unavailable"),
            Self::Rejected { status, .. } => write!(formatter, "HTTP {status}"),
        }
    }
}

impl std::error::Error for Failure {}

pub struct Client {
    http: reqwest::Client,
    origin: String,
}

pub struct QueryId(Uuid);

impl QueryId {
    pub fn generate() -> Self {
        Self(Uuid::new_v4())
    }
}

impl std::fmt::Display for QueryId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl Client {
    pub fn new(address: SocketAddr) -> Result<Self, Failure> {
        if !address.ip().is_loopback() || address.port() == 0 {
            return Err(Failure::Service);
        }
        Self::build(format!("http://{address}"), None)
    }

    pub fn https(origin: &str, cert: &Path, key: &Path, ca: &Path) -> Result<Self, Failure> {
        let authority = origin.strip_prefix("https://").ok_or(Failure::Service)?;
        let url = reqwest::Url::parse(origin).map_err(|_| Failure::Service)?;
        let host = url.host_str().ok_or(Failure::Service)?;
        let port = url.port_or_known_default().ok_or(Failure::Service)?;
        if port == 0 || !authority.eq_ignore_ascii_case(&format!("{host}:{port}")) {
            return Err(Failure::Service);
        }
        let credentials = Credentials::load(cert, key, ca).map_err(|_| Failure::Service)?;
        Self::build(origin.to_owned(), Some(credentials))
    }

    fn build(origin: String, credentials: Option<Credentials>) -> Result<Self, Failure> {
        let https = credentials.is_some();
        let tls = metric_tls::client(credentials).map_err(|_| Failure::Service)?;
        let http = reqwest::Client::builder()
            .tls_backend_preconfigured(tls)
            .https_only(https)
            .no_proxy()
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|_| Failure::Service)?;
        Ok(Self { http, origin })
    }

    fn post(&self, url: String, body: Vec<u8>) -> Result<RequestBuilder, Failure> {
        if body.len() > MAX_REQUEST_BYTES {
            return Err(Failure::Input);
        }
        Ok(self
            .http
            .post(url)
            .header("Content-Type", "application/json")
            .body(body))
    }

    pub async fn compile(&self, body: Vec<u8>) -> Result<Value, Failure> {
        let request = self.post(format!("{}/v1/compile", self.origin), body)?;
        send(request, Endpoint::Compile).await
    }

    /// 评估外部语义文档。成功应答含 `verdict`；判定为 `rejected` 也是成功。
    pub async fn assess(&self, body: Vec<u8>) -> Result<Value, Failure> {
        let request = self.post(format!("{}/v1/interop/assess", self.origin), body)?;
        send(request, Endpoint::Assess).await
    }

    pub async fn query(&self, id: &QueryId, body: Vec<u8>, token: &str) -> Result<Value, Failure> {
        let url = format!("{}/v1/query/local/{id}", self.origin);
        send(
            self.post(url, body)?.bearer_auth(token),
            Endpoint::Query(id),
        )
        .await
    }
}

enum Endpoint<'a> {
    Compile,
    Assess,
    Query(&'a QueryId),
    Catalog,
    Console,
}

impl Endpoint<'_> {
    fn validate(&self, status: u16, body: Value) -> Result<Value, Failure> {
        if !body.is_object() {
            return Err(Failure::Service);
        }
        if (400..600).contains(&status) {
            let error = &body["error"];
            let code = error["code"].as_str().ok_or(Failure::Service)?;
            let mut detail = json!({"code":code});
            match self {
                Self::Compile | Self::Assess if status < 500 => {
                    for field in ["stage", "path", "message"] {
                        if error[field].is_string() {
                            detail[field] = error[field].clone();
                        }
                    }
                }
                Self::Compile | Self::Assess if code == "INTERNAL_ERROR" => {
                    detail = json!({"code":code,"stage":"internal","path":"","message":"编译器内部错误"});
                }
                Self::Query(id) => {
                    if !body["query_id"].is_null() && body["query_id"] != id.to_string() {
                        return Err(Failure::Service);
                    }
                    if error["stage"].is_string() {
                        detail["stage"] = error["stage"].clone();
                    }
                }
                Self::Catalog => model::error_fields(code, error, &mut detail),
                _ => {}
            }
            return Err(Failure::Rejected { status, detail });
        }
        let valid = match self {
            Self::Compile => status == 200 && body["output_schema"].is_array(),
            Self::Assess => {
                status == 200 && body["verdict"].is_string() && body["findings"].is_array()
            }
            Self::Query(id) => {
                status == 200
                    && body["query_id"] == id.to_string()
                    && body["schema"].is_array()
                    && body["rows"].is_array()
            }
            Self::Catalog => (200..=202).contains(&status),
            Self::Console => status == 200,
        };
        if !valid || body.get("error").is_some() {
            return Err(Failure::Service);
        }
        Ok(body)
    }
}

async fn send(request: RequestBuilder, endpoint: Endpoint<'_>) -> Result<Value, Failure> {
    let mut response = request.send().await.map_err(|_| Failure::Service)?;
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Failure::Service)? {
        if chunk.len() > MAX_RESPONSE_BYTES - bytes.len() {
            return Err(Failure::Service);
        }
        bytes.extend_from_slice(&chunk);
    }
    if matches!(endpoint, Endpoint::Console) && bytes.len() > MAX_REQUEST_BYTES {
        return Err(Failure::Service);
    }
    endpoint.validate(
        status,
        serde_json::from_slice(&bytes).map_err(|_| Failure::Service)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// H6207 的 SDK 部分：评估应答按自己的外形校验，错误沿用编译入口的字段。
    #[test]
    fn assess_responses_are_validated() {
        let body = json!({"verdict":"rejected","findings":[],"draft":null});
        assert!(matches!(Endpoint::Assess.validate(200, body.clone()), Ok(value) if value == body));
        for (status, body) in [
            (200, json!({"output_schema":[]})),
            (200, json!({"verdict":"rejected"})),
            (200, json!({"verdict":"rejected","findings":[],"error":{}})),
            (201, body),
            (422, json!({"error":{"stage":"definition"}})),
        ] {
            assert!(matches!(
                Endpoint::Assess.validate(status, body),
                Err(Failure::Service)
            ));
        }
        let body = json!({"error":{"code":"INVALID_DEFINITION","stage":"definition","path":"/document","message":"m","extra":1}});
        let result = Endpoint::Assess.validate(422, body);
        assert!(
            matches!(result, Err(Failure::Rejected { status: 422, detail })
            if detail == json!({"code":"INVALID_DEFINITION","stage":"definition","path":"/document","message":"m"}))
        );
        let body = json!({"error":{"code":"INTERNAL_ERROR","message":"/private/path"}});
        let result = Endpoint::Assess.validate(500, body);
        assert!(
            matches!(result, Err(Failure::Rejected { status: 500, detail })
            if detail == json!({"code":"INTERNAL_ERROR","stage":"internal","path":"","message":"编译器内部错误"}))
        );
    }

    #[test]
    fn internal_failure_hides_private_details() {
        let body = json!({"error":{"code":"INTERNAL_ERROR","message":"/private/path"}});
        let result = Endpoint::Compile.validate(500, body);
        assert!(
            matches!(result, Err(Failure::Rejected { status: 500, detail })
            if detail == json!({"code":"INTERNAL_ERROR","stage":"internal","path":"","message":"编译器内部错误"}))
        );
    }
}
