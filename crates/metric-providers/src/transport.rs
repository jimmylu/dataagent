//! 外部目录的只读传输层：端点校验、固定地址、时限、正文上限与错误归类。
//! 远端正文、头与地址不进入任何返回值。

use std::collections::BTreeSet;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use metric_catalog::provider::ProviderError;
use metric_db_host::{Host, Resolver};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderValue, RETRY_AFTER};
use reqwest::{Url, redirect};
use serde_json::Value;

/// 响应正文的字节上限。
pub const MAX_BODY_BYTES: usize = 4 << 20;
const MAX_CREDENTIAL_BYTES: usize = 4096;
const MAX_ENDPOINT_BYTES: usize = 2048;
const MAX_RETRY_AFTER: u16 = 3600;

/// 远端协议：决定 `Accept` 与成功应答的外形。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    /// 成功是 `code` 为 0 的 JSON 对象。
    Gravitino,
    /// 成功是任意 JSON 对象。
    Unity,
}

impl Wire {
    fn accept(self) -> &'static str {
        match self {
            Self::Gravitino => "application/vnd.gravitino.v1+json",
            Self::Unity => "application/json",
        }
    }

    fn succeeded(self, body: &Value) -> bool {
        body.is_object() && (self == Self::Unity || body["code"] == 0)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Invalid;

impl std::fmt::Display for Invalid {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("外部目录配置无效")
    }
}

impl std::error::Error for Invalid {}

/// 已校验的端点：`https://host[:port][/base]`，或回环地址字面量上的 `http://`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    https: bool,
    host: String,
    port: u16,
    /// 空，或以 `/` 开头且不以 `/` 结尾。
    base: String,
}

fn port(text: &str) -> Option<u16> {
    let plain = !text.is_empty()
        && text.len() <= 5
        && !text.starts_with('0')
        && text.bytes().all(|byte| byte.is_ascii_digit());
    if plain { text.parse().ok() } else { None }
}

fn base(path: &str) -> Option<String> {
    let path = path.strip_suffix('/').unwrap_or(path);
    if path.is_empty() {
        return Some(String::new());
    }
    let plain = |segment: &str| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && segment.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
            })
    };
    path.strip_prefix('/')?
        .split('/')
        .all(plain)
        .then(|| path.to_owned())
}

impl Endpoint {
    /// 不得带用户信息、查询串或片段；主机小写后必须在白名单内。
    pub fn parse(text: &str, allowed: &BTreeSet<String>) -> Result<Self, Invalid> {
        if text.len() > MAX_ENDPOINT_BYTES {
            return Err(Invalid);
        }
        let (https, rest) = match (text.strip_prefix("https://"), text.strip_prefix("http://")) {
            (Some(rest), _) => (true, rest),
            (None, Some(rest)) => (false, rest),
            (None, None) => return Err(Invalid),
        };
        let (authority, path) = match rest.find('/') {
            Some(at) => rest.split_at(at),
            None => (rest, ""),
        };
        let (name, port) = match authority.split_once(':') {
            Some((name, text)) => (name, port(text).ok_or(Invalid)?),
            None => (authority, if https { 443 } else { 80 }),
        };
        let name = name.to_ascii_lowercase();
        let host = Host::try_from(name.clone()).map_err(|_| Invalid)?;
        if !allowed.contains(&name) || !(https || host.loopback().is_some()) {
            return Err(Invalid);
        }
        Ok(Self {
            https,
            host: name,
            port,
            base: base(path).ok_or(Invalid)?,
        })
    }

    pub fn https(&self) -> bool {
        self.https
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    /// 规范文本：小写主机、显式端口、无尾部斜杠。
    pub fn canonical(&self) -> String {
        let scheme = if self.https { "https" } else { "http" };
        format!("{scheme}://{}:{}{}", self.host, self.port, self.base)
    }

    /// 按数据库地址策略解析一次；结果由调用方固定给传输层。
    pub async fn resolve(&self, resolver: &mut Resolver) -> Result<Ipv4Addr, Invalid> {
        let host = Host::try_from(self.host.clone()).map_err(|_| Invalid)?;
        resolver
            .resolve(&host)
            .await
            .map(|address| address.ip())
            .map_err(|_| Invalid)
    }
}

/// 完整的 `Authorization` 值。调试输出不含内容。
pub struct Credential(HeaderValue);

impl std::fmt::Debug for Credential {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Credential")
    }
}

impl Credential {
    /// 只接受 `Basic …` 与 `Bearer …`，至多 4096 字节的可见 ASCII。
    pub fn parse(text: &str) -> Result<Self, Invalid> {
        let secret = text
            .strip_prefix("Basic ")
            .or_else(|| text.strip_prefix("Bearer "))
            .ok_or(Invalid)?;
        let plain = !secret.is_empty()
            && text.len() <= MAX_CREDENTIAL_BYTES
            && text.bytes().all(|byte| (0x20..0x7f).contains(&byte));
        if !plain {
            return Err(Invalid);
        }
        let mut value = HeaderValue::from_str(text).map_err(|_| Invalid)?;
        value.set_sensitive(true);
        Ok(Self(value))
    }

    /// 是否为 `Bearer` 方案。
    pub fn bearer(&self) -> bool {
        self.0.as_bytes().starts_with(b"Bearer ")
    }
}

/// 请求所处的位置：对象详情上的 501 与 400 只隔离该对象。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    Detail,
    Other,
}

pub struct Transport {
    http: reqwest::Client,
    origin: Url,
    credential: HeaderValue,
    wire: Wire,
}

impl Transport {
    /// `address` 是启动时解析好的地址，此后不再解析。`roots` 是 PEM 信任根。
    pub fn new(
        endpoint: &Endpoint,
        address: Ipv4Addr,
        credential: Credential,
        roots: &[Vec<u8>],
    ) -> Result<Self, Invalid> {
        let tls = metric_tls::trusting(roots).map_err(|_| Invalid)?;
        let http = reqwest::Client::builder()
            .tls_backend_preconfigured(tls)
            .https_only(endpoint.https)
            .no_proxy()
            .redirect(redirect::Policy::none())
            .resolve(&endpoint.host, SocketAddr::from((address, 0)))
            .build()
            .map_err(|_| Invalid)?;
        Ok(Self {
            http,
            origin: Url::parse(&endpoint.canonical()).map_err(|_| Invalid)?,
            credential: credential.0,
            wire: Wire::Gravitino,
        })
    }

    /// 改用另一种远端协议。
    #[must_use]
    pub fn wire(mut self, wire: Wire) -> Self {
        self.wire = wire;
        self
    }

    /// 不带查询参数的 [`Transport::query`]。
    pub async fn get(
        &self,
        segments: &[&str],
        site: Site,
        timeout: Duration,
    ) -> Result<Value, ProviderError> {
        self.query(segments, &[], site, timeout).await
    }

    /// 一次只读请求。成功必须是 200 且正文符合协议的成功外形。`pairs` 按给出的顺序
    /// 作为查询参数发出；键为空、键或值含控制字符时不发请求。
    pub async fn query(
        &self,
        segments: &[&str],
        pairs: &[(&str, &str)],
        site: Site,
        timeout: Duration,
    ) -> Result<Value, ProviderError> {
        let unsafe_segment = |segment: &&str| {
            segment.is_empty()
                || *segment == "."
                || *segment == ".."
                || segment.chars().any(char::is_control)
        };
        let unsafe_pair = |(key, value): &(&str, &str)| {
            key.is_empty() || key.chars().chain(value.chars()).any(char::is_control)
        };
        if segments.is_empty()
            || segments.iter().any(unsafe_segment)
            || pairs.iter().any(unsafe_pair)
        {
            return Err(ProviderError::Malformed);
        }
        let mut url = self.origin.clone();
        url.path_segments_mut()
            .map_err(|()| ProviderError::Malformed)?
            .pop_if_empty()
            .extend(segments);
        if !pairs.is_empty() {
            url.query_pairs_mut().extend_pairs(pairs);
        }
        let sent = self
            .http
            .get(url)
            .header(ACCEPT, self.wire.accept())
            .header(AUTHORIZATION, self.credential.clone())
            .timeout(timeout)
            .send()
            .await;
        let mut response = match sent {
            Ok(response) => response,
            Err(error) if metric_tls::certificate_rejected(&error) => {
                return Err(ProviderError::Auth);
            }
            Err(_) => return Err(ProviderError::Transient),
        };
        match response.status().as_u16() {
            200 => {}
            401 => return Err(ProviderError::Auth),
            403 => return Err(ProviderError::PermissionDenied),
            404 => return Err(ProviderError::NotFound),
            429 => {
                let seconds = response
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|value| value.to_str().ok())
                    .filter(|text| {
                        !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
                    })
                    .and_then(|text| text.parse::<u64>().ok())
                    .map_or(1, |seconds| {
                        u16::try_from(seconds).map_or(MAX_RETRY_AFTER, |s| s.min(MAX_RETRY_AFTER))
                    });
                return Err(ProviderError::RateLimited(seconds));
            }
            408 | 500 | 502 | 503 | 504 => return Err(ProviderError::Transient),
            501 if site == Site::Other => return Err(ProviderError::Unsupported),
            _ => return Err(ProviderError::Malformed),
        }
        if response
            .content_length()
            .is_some_and(|length| length > MAX_BODY_BYTES as u64)
        {
            return Err(ProviderError::Malformed);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| ProviderError::Transient)?
        {
            if chunk.len() > MAX_BODY_BYTES - bytes.len() {
                return Err(ProviderError::Malformed);
            }
            bytes.extend_from_slice(&chunk);
        }
        let body: Value = serde_json::from_slice(&bytes).map_err(|_| ProviderError::Malformed)?;
        if self.wire.succeeded(&body) {
            Ok(body)
        } else {
            Err(ProviderError::Malformed)
        }
    }
}
