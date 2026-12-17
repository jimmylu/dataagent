//! H6002：外部目录传输规则。回环脚本服务核对实际发出的请求与各类响应的归类。

use std::collections::BTreeSet;
use std::io::Write;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use metric_catalog::provider::ProviderError;
use metric_db_host::Resolver;
use metric_providers::transport::{Credential, Endpoint, MAX_BODY_BYTES, Site, Transport};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use serde_json::json;

#[allow(dead_code)]
#[path = "../../test-support/http.rs"]
mod http;

use http::{Reply, Server};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const MARKER: &str = "leak-7c1d";
const CALL: Duration = Duration::from_secs(5);

fn hosts(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn basic() -> TestResult<Credential> {
    Ok(Credential::parse("Basic cmVhZGVyOng=")?)
}

fn local(server: &Server, base: &str) -> TestResult<Transport> {
    let text = format!("http://127.0.0.1:{}{base}", server.port());
    let endpoint = Endpoint::parse(&text, &hosts(&["127.0.0.1"]))?;
    Ok(Transport::new(
        &endpoint,
        Ipv4Addr::LOCALHOST,
        basic()?,
        &[],
    )?)
}

/// 带内部细节的错误体，核对它不会进入返回值。
fn failure(status: u16) -> Reply {
    Reply::json(
        status,
        &json!({"code":1002,"type":"RuntimeException","message":MARKER,"stack":[MARKER]}),
    )
}

fn padded(total: usize) -> Vec<u8> {
    let head = br#"{"code":0,"pad":""#;
    let tail = br#""}"#;
    let mut body = head.to_vec();
    body.resize(total - tail.len(), b'x');
    body.extend_from_slice(tail);
    body
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> TestResult<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("metric-providers-{}-{nanos}", std::process::id()));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 临时 P-256 证书：没有签发者时自签为 CA，否则由签发者签出服务端证书。
fn issue(directory: &Path, name: &str, issuer: Option<&str>, names: &str) -> TestResult {
    let mut request = Command::new("openssl");
    request.current_dir(directory).args([
        "req",
        "-newkey",
        "ec",
        "-pkeyopt",
        "ec_paramgen_curve:P-256",
        "-nodes",
        "-keyout",
        &format!("{name}.key"),
        "-subj",
        &format!("/CN={name}"),
    ]);
    if issuer.is_some() {
        request.args([
            "-new",
            "-out",
            &format!("{name}.csr"),
            "-addext",
            "basicConstraints=critical,CA:FALSE",
            "-addext",
            "keyUsage=critical,digitalSignature",
            "-addext",
            "extendedKeyUsage=serverAuth",
            "-addext",
            &format!("subjectAltName={names}"),
        ]);
    } else {
        request.args([
            "-x509",
            "-days",
            "1",
            "-out",
            &format!("{name}.pem"),
            "-addext",
            "basicConstraints=critical,CA:TRUE",
            "-addext",
            "keyUsage=critical,keyCertSign,cRLSign",
        ]);
    }
    let output = request.output()?;
    if !output.status.success() {
        return Err(format!("openssl req: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    if let Some(issuer) = issuer {
        let output = Command::new("openssl")
            .current_dir(directory)
            .args([
                "x509",
                "-req",
                "-in",
                &format!("{name}.csr"),
                "-days",
                "1",
                "-CA",
                &format!("{issuer}.pem"),
                "-CAkey",
                &format!("{issuer}.key"),
                "-CAcreateserial",
                "-copy_extensions",
                "copy",
                "-out",
                &format!("{name}.pem"),
            ])
            .output()?;
        if !output.status.success() {
            return Err(
                format!("openssl x509: {}", String::from_utf8_lossy(&output.stderr)).into(),
            );
        }
    }
    Ok(())
}

/// 只做服务端认证的 TLS 1.3 脚本服务。
fn secure(directory: &Path, name: &str) -> TestResult<Server> {
    let certificates = CertificateDer::pem_file_iter(directory.join(format!("{name}.pem")))?
        .collect::<Result<Vec<_>, _>>()?;
    let key = PrivateKeyDer::from_pem_file(directory.join(format!("{name}.key")))?;
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])?
    .with_no_client_auth()
    .with_single_cert(certificates, key)?;
    let config = Arc::new(config);
    Ok(Server::serve(
        |_| Reply::json(200, &json!({"code":0,"secure":true})),
        move |stream, handler, log| {
            let Ok(connection) = rustls::ServerConnection::new(config.clone()) else {
                return;
            };
            let mut tls = rustls::StreamOwned::new(connection, stream);
            let _ = http::respond(&mut tls, handler, log);
            tls.conn.send_close_notify();
            let _ = tls.flush();
        },
    )?)
}

#[tokio::test(flavor = "multi_thread")]
async fn transport_rules() -> TestResult {
    // 端点：形状、主机白名单、明文仅限回环地址字面量。
    let allowed = hosts(&["127.0.0.1", "gravitino.internal", "10.0.0.5", "203.0.113.5"]);
    for (text, canonical, https) in [
        ("http://127.0.0.1:8090", "http://127.0.0.1:8090", false),
        ("http://127.0.0.1:8090/", "http://127.0.0.1:8090", false),
        ("http://127.0.0.1", "http://127.0.0.1:80", false),
        (
            "http://127.0.0.1:8090/base/v1/",
            "http://127.0.0.1:8090/base/v1",
            false,
        ),
        (
            "https://gravitino.internal:8433",
            "https://gravitino.internal:8433",
            true,
        ),
        (
            "https://gravitino.internal",
            "https://gravitino.internal:443",
            true,
        ),
        (
            "https://GRAVITINO.internal:8433/lake-api",
            "https://gravitino.internal:8433/lake-api",
            true,
        ),
        ("https://10.0.0.5:8433", "https://10.0.0.5:8433", true),
        ("https://127.0.0.1:8433", "https://127.0.0.1:8433", true),
    ] {
        let endpoint = Endpoint::parse(text, &allowed).map_err(|_| format!("拒绝 {text}"))?;
        assert_eq!(endpoint.canonical(), canonical, "{text}");
        assert_eq!(endpoint.https(), https, "{text}");
    }
    for text in [
        "",
        "gravitino.internal:8433",
        "ftp://gravitino.internal",
        "HTTPS://gravitino.internal",
        "http://gravitino.internal:8090",
        "http://localhost:8090",
        "http://10.0.0.5:8090",
        "http://0x7f.1:8090",
        "http://127.1:8090",
        "http://[::1]:8090",
        "https://[::1]:8433",
        "https://other.internal:8433",
        "https://203.0.113.5:8433",
        "https://user@gravitino.internal",
        "https://user:secret@gravitino.internal",
        "https://gravitino.internal:0",
        "https://gravitino.internal:08433",
        "https://gravitino.internal:65536",
        "https://gravitino.internal:",
        "https://gravitino.internal:84 33",
        "https://gravitino.internal?x=1",
        "https://gravitino.internal/?x=1",
        "https://gravitino.internal/a?",
        "https://gravitino.internal/#f",
        "https://gravitino.internal/a/../b",
        "https://gravitino.internal/a/./b",
        "https://gravitino.internal/a//b",
        "https://gravitino.internal//",
        "https://gravitino.internal/a b",
        "https://gravitino.internal/a%2Fb",
        "https://gravitino.internal/a\\b",
        "https://gravitino.internal/\u{8868}",
        " https://gravitino.internal",
        "https://gravitino.internal\n",
    ] {
        assert!(Endpoint::parse(text, &allowed).is_err(), "接受了 {text:?}");
    }

    // 地址策略：默认只解析回环字面量，私网策略接受私网地址。
    let private = Endpoint::parse("https://10.0.0.5:8433", &allowed)?;
    let loopback = Endpoint::parse("http://127.0.0.1:8090", &allowed)?;
    let named = Endpoint::parse("https://gravitino.internal:8433", &allowed)?;
    assert!(private.resolve(&mut Resolver::default()).await.is_err());
    assert!(named.resolve(&mut Resolver::default()).await.is_err());
    assert_eq!(
        loopback.resolve(&mut Resolver::default()).await?,
        Ipv4Addr::LOCALHOST
    );
    assert_eq!(
        private.resolve(&mut Resolver::private()).await?,
        Ipv4Addr::new(10, 0, 0, 5)
    );

    // 凭据：只接受两种方案，有长度与字符限制。
    for text in [
        "Basic cmVhZGVyOng=",
        "Bearer abc.def-ghi",
        &format!("Bearer {}", "a".repeat(4089)),
    ] {
        assert!(Credential::parse(text).is_ok(), "{}", text.len());
    }
    for text in [
        "",
        "Basic",
        "Basic ",
        "Bearer ",
        "basic cmVhZGVyOng=",
        "Digest abc",
        "Token abc",
        "cmVhZGVyOng=",
        "Bearer a\nb",
        "Bearer a\u{0}b",
        "Bearer \u{8868}",
        &format!("Bearer {}", "a".repeat(4090)),
    ] {
        assert!(Credential::parse(text).is_err(), "接受了 {:?}", text.len());
    }
    assert!(!format!("{:?}", basic()?).contains("cmVhZGVyOng"));

    // 请求：只有 GET；头只有 Accept 与 Authorization（另有 HTTP 必需的 Host）；路径逐段编码。
    let server = Server::start(|_| Reply::json(200, &json!({"code":0,"value":7})))?;
    let transport = local(&server, "/base")?;
    let body = transport
        .get(
            &[
                "api",
                "metalakes",
                "lake",
                "a b",
                "x/y",
                "\u{8868}",
                "50%",
                "a?b#c",
            ],
            Site::Other,
            CALL,
        )
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(body, json!({"code":0,"value":7}));
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.method, "GET");
    assert_eq!(
        request.target,
        "/base/api/metalakes/lake/a%20b/x%2Fy/%E8%A1%A8/50%25/a%3Fb%23c"
    );
    let mut names: Vec<&str> = request
        .headers
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["accept", "authorization", "host"]);
    assert_eq!(
        request.header("accept"),
        Some("application/vnd.gravitino.v1+json")
    );
    assert_eq!(request.header("authorization"), Some("Basic cmVhZGVyOng="));
    assert_eq!(
        request.header("host"),
        Some(format!("127.0.0.1:{}", server.port()).as_str())
    );

    // 无法安全编码进路径的段不发请求。
    server.clear();
    for segments in [
        vec!["api", ""],
        vec!["api", "."],
        vec!["api", ".."],
        vec!["api", "a\nb"],
        vec!["api", "a\u{0}b"],
        vec![],
    ] {
        assert_eq!(
            transport.get(&segments, Site::Other, CALL).await,
            Err(ProviderError::Malformed),
            "{segments:?}"
        );
    }
    assert!(server.requests().is_empty());
    drop(server);

    // 状态码映射表，逐行；错误体里的标记不进入返回值。
    use ProviderError::{
        Auth, Malformed, NotFound, PermissionDenied, RateLimited, Transient, Unsupported,
    };
    let table: Vec<(Reply, Site, ProviderError)> = vec![
        (failure(401), Site::Other, Auth),
        (failure(401), Site::Detail, Auth),
        (failure(403), Site::Other, PermissionDenied),
        (failure(404), Site::Detail, NotFound),
        (failure(429), Site::Other, RateLimited(1)),
        (
            failure(429).header("Retry-After", "7"),
            Site::Other,
            RateLimited(7),
        ),
        (
            failure(429).header("Retry-After", "0"),
            Site::Other,
            RateLimited(0),
        ),
        (
            failure(429).header("Retry-After", "3600"),
            Site::Other,
            RateLimited(3600),
        ),
        (
            failure(429).header("Retry-After", "90000"),
            Site::Other,
            RateLimited(3600),
        ),
        (
            failure(429).header("Retry-After", "99999999999999999999"),
            Site::Other,
            RateLimited(1),
        ),
        (
            failure(429).header("Retry-After", "-5"),
            Site::Other,
            RateLimited(1),
        ),
        (
            failure(429).header("Retry-After", "1.5"),
            Site::Other,
            RateLimited(1),
        ),
        (
            failure(429).header("Retry-After", "Wed, 21 Oct 2026 07:28:00 GMT"),
            Site::Other,
            RateLimited(1),
        ),
        (failure(408), Site::Other, Transient),
        (failure(500), Site::Detail, Transient),
        (failure(502), Site::Other, Transient),
        (failure(503), Site::Other, Transient),
        (failure(504), Site::Other, Transient),
        (failure(501), Site::Detail, Malformed),
        (failure(501), Site::Other, Unsupported),
        (failure(400), Site::Detail, Malformed),
        (failure(400), Site::Other, Malformed),
        (
            failure(301).header("Location", "/elsewhere"),
            Site::Other,
            Malformed,
        ),
        (
            failure(302).header("Location", "/elsewhere"),
            Site::Other,
            Malformed,
        ),
        (
            failure(307).header("Location", "/elsewhere"),
            Site::Other,
            Malformed,
        ),
        (failure(201), Site::Other, Malformed),
        (Reply::new(204, ""), Site::Other, Malformed),
        (failure(409), Site::Other, Malformed),
        (failure(418), Site::Other, Malformed),
        (failure(505), Site::Other, Malformed),
        (Reply::new(200, "<html>ok</html>"), Site::Other, Malformed),
        (Reply::new(200, ""), Site::Other, Malformed),
        (Reply::new(200, "[]"), Site::Other, Malformed),
        (Reply::new(200, "7"), Site::Other, Malformed),
        (Reply::new(200, "{}"), Site::Other, Malformed),
        (Reply::new(200, r#"{"code":"0"}"#), Site::Other, Malformed),
        (Reply::new(200, r#"{"code":1}"#), Site::Other, Malformed),
        (
            Reply::new(200, r#"{"code":0}{"code":0}"#),
            Site::Other,
            Malformed,
        ),
        (failure(200), Site::Other, Malformed),
        (
            Reply::new(200, padded(MAX_BODY_BYTES + 1)),
            Site::Other,
            Malformed,
        ),
        (
            Reply::new(200, r#"{"code":0,"value":1}"#).cut(9),
            Site::Other,
            Transient,
        ),
    ];
    for (index, (reply, site, expected)) in table.into_iter().enumerate() {
        let status = reply.status;
        let server = Server::start(move |_| reply.clone())?;
        let outcome = local(&server, "")?.get(&["api", "x"], site, CALL).await;
        assert_eq!(outcome, Err(expected), "第 {index} 行，状态 {status}");
        assert!(!format!("{outcome:?}").contains(MARKER));
        let requests = server.requests();
        assert_eq!(requests.len(), 1, "第 {index} 行不应重试或跟随");
        assert_eq!(requests[0].target, "/api/x");
    }

    // 恰好 4 MiB 的正文可读。
    let server = Server::start(|_| Reply::new(200, padded(MAX_BODY_BYTES)))?;
    let body = local(&server, "")?
        .get(&["api", "x"], Site::Other, CALL)
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(
        body["pad"].as_str().map(str::len),
        Some(MAX_BODY_BYTES - 19)
    );
    drop(server);

    // 超时与连接失败都是暂时类；超时不等远端应答。
    let server =
        Server::start(|_| Reply::json(200, &json!({"code":0})).delay(Duration::from_secs(3)))?;
    let started = Instant::now();
    let outcome = local(&server, "")?
        .get(&["api", "x"], Site::Other, Duration::from_millis(300))
        .await;
    assert_eq!(outcome, Err(Transient));
    assert!(started.elapsed() < Duration::from_secs(2));
    drop(server);
    let closed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port();
    let endpoint = Endpoint::parse(&format!("http://127.0.0.1:{closed}"), &allowed)?;
    let transport = Transport::new(&endpoint, Ipv4Addr::LOCALHOST, basic()?, &[])?;
    assert_eq!(
        transport.get(&["api", "x"], Site::Other, CALL).await,
        Err(Transient)
    );

    // HTTPS：只信任配置的根；名称经固定地址连接，不做解析。
    let scratch = Scratch::new()?;
    let directory = scratch.0.as_path();
    issue(directory, "trusted", None, "")?;
    issue(directory, "foreign", None, "")?;
    issue(
        directory,
        "server",
        Some("trusted"),
        "DNS:localhost,DNS:gravitino.internal",
    )?;
    issue(
        directory,
        "intruder",
        Some("foreign"),
        "DNS:gravitino.internal",
    )?;
    let trusted = std::fs::read(directory.join("trusted.pem"))?;
    let foreign = std::fs::read(directory.join("foreign.pem"))?;
    let secure_at = |server: &Server, host: &str, roots: &[Vec<u8>]| -> TestResult<Transport> {
        let text = format!("https://{host}:{}", server.port());
        let endpoint = Endpoint::parse(&text, &hosts(&[host]))?;
        Ok(Transport::new(
            &endpoint,
            Ipv4Addr::LOCALHOST,
            basic()?,
            roots,
        )?)
    };
    let genuine = secure(directory, "server")?;
    let body = secure_at(
        &genuine,
        "gravitino.internal",
        std::slice::from_ref(&trusted),
    )?
    .get(&["api", "version"], Site::Other, CALL)
    .await
    .map_err(|error| format!("{error:?}"))?;
    assert_eq!(body, json!({"code":0,"secure":true}));
    let requests = genuine.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].target, "/api/version");
    assert_eq!(
        requests[0].header("authorization"),
        Some("Basic cmVhZGVyOng=")
    );
    // 两个根都给时，任一可信即可。
    assert!(
        secure_at(&genuine, "localhost", &[foreign.clone(), trusted.clone()])?
            .get(&["api", "version"], Site::Other, CALL)
            .await
            .is_ok()
    );
    genuine.clear();
    for (host, roots) in [
        // 证书由未配置的根签发。
        ("gravitino.internal", vec![foreign.clone()]),
        // 证书不含该主机名。
        ("other.internal", vec![trusted.clone()]),
        // 没有任何信任根。
        ("gravitino.internal", Vec::new()),
    ] {
        let outcome = secure_at(&genuine, host, &roots)?
            .get(&["api", "version"], Site::Other, CALL)
            .await;
        assert_eq!(outcome, Err(Auth), "{host}");
    }
    assert!(genuine.requests().is_empty(), "校验失败后不得发出请求");
    let intruder = secure(directory, "intruder")?;
    assert_eq!(
        secure_at(
            &intruder,
            "gravitino.internal",
            std::slice::from_ref(&trusted)
        )?
        .get(&["api", "version"], Site::Other, CALL)
        .await,
        Err(Auth)
    );
    assert!(intruder.requests().is_empty());
    // 无效的信任根在构造时拒绝；HTTPS 端点不接受明文服务。
    let endpoint = Endpoint::parse("https://gravitino.internal:8433", &allowed)?;
    assert!(
        Transport::new(
            &endpoint,
            Ipv4Addr::LOCALHOST,
            basic()?,
            &[b"not a certificate".to_vec()]
        )
        .is_err()
    );
    let plain = Server::start(|_| Reply::json(200, &json!({"code":0})))?;
    assert_eq!(
        secure_at(&plain, "gravitino.internal", std::slice::from_ref(&trusted))?
            .get(&["api", "version"], Site::Other, CALL)
            .await,
        Err(Transient)
    );
    assert!(plain.requests().is_empty());
    Ok(())
}
