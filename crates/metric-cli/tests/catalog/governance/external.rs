//! 060：外部目录入口的端到端验收。真实 `metric-server`、真实 PostgreSQL、CLI 全链路。

use super::*;

#[allow(dead_code)]
#[path = "../../../../test-support/http.rs"]
mod http;
#[allow(dead_code)]
#[path = "../../../../test-support/gravitino.rs"]
mod lake;
#[allow(dead_code)]
#[path = "../../../../test-support/unity.rs"]
mod store;
#[path = "external/unity.rs"]
mod unity;

use lake::{Gravitino, Lake};
use mysql::prelude::Queryable;
use mysql::{Conn, OptsBuilder, Row};

const SYNCER: &str = "3123456789abcdef0123456789abcdef";
const CREDENTIAL: &str = "Basic cmVhZGVyOng=";
const TABLES: [&str; 5] = ["Mixed-Name", "customers", "items", "order lines", "orders"];

/// 格式 5 的目录库，已安装外部同步表并按表授权。
fn prepared() -> TestResult<Fixture> {
    let mut fixture = registry::setup()?;
    registry::upgrade(&fixture, "--apply", "upgraded")?;
    fixture.run("GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
    fixture.run(&std::fs::read_to_string("../metric-catalog/external.sql")?)?;
    fixture.run(
        "GRANT SELECT ON metric.sync_format TO catalog_test;
         GRANT SELECT, INSERT ON metric.sync_events, metric.sync_blocks TO catalog_test;
         GRANT SELECT, INSERT, UPDATE ON metric.provider_instances, metric.sync_runs,
             metric.sync_work, metric.external_observations, metric.external_refs
             TO catalog_test",
    )?;
    let access = json!({"models":["inventory_metrics"],"read":true,"discover":true});
    fixture.config["identities"] = json!([
        {"workspace":"shop","actor":"owner","token":TOKEN,"write":true,"sources":["stock"],
         "access":access,
         "managed":{"execute":true,"audit":true,"sync":true,"external":true}},
        {"workspace":"shop","actor":"peer","token":PEER,"write":false,"sources":["stock"],
         "access":{"models":["inventory_metrics"]},"managed":{"execute":true}},
        {"workspace":"shop","actor":"syncer","token":SYNCER,"write":false,"sources":["stock"],
         "access":{"models":["inventory_metrics"]},"managed":{"sync":true}},
        {"workspace":"other","actor":"owner","token":OTHER,"write":true,"sources":["stock"],
         "access":access,
         "managed":{"audit":true,"sync":true,"external":true}}
    ]);
    Ok(fixture)
}

fn remote() -> TestResult<Gravitino> {
    let mut lake = Lake::new("lake");
    lake.table(
        "doris_lab",
        "sales",
        "orders",
        &[
            ("id", json!("long")),
            ("amount", json!("decimal(12,3)")),
            ("placed", json!("timestamp(6)")),
        ],
    );
    for name in ["customers", "items", "Mixed-Name", "order lines"] {
        lake.table(
            "doris_lab",
            "sales",
            name,
            &[("id", json!("long")), ("label", json!("varchar(32)"))],
        );
    }
    lake.table("doris_lab", "private", "salaries", &[("id", json!("long"))]);
    lake.authorization = Some(CREDENTIAL.to_owned());
    Ok(Gravitino::start(lake)?)
}

fn providers(remote: &Gravitino, metalake: &str, generation: i64) -> Value {
    json!({"providers":[{
        "workspace":"shop","endpoint":remote.endpoint(),"metalake":metalake,
        "generation":generation,
        "instance":{"id":"lake","kind":"gravitino","scope":[["doris_lab","sales"]],
            "identity_mode":"name","credential_ref":"lake-reader",
            "tls_roots":["corp-ca"],"allowed_hosts":["127.0.0.1"]}
    }]})
}

fn launch(fixture: &Fixture, providers: Option<&Value>) -> TestResult<Server> {
    launch_as(fixture, providers, CREDENTIAL)
}

fn launch_as(fixture: &Fixture, providers: Option<&Value>, credential: &str) -> TestResult<Server> {
    let mut command = server_command();
    command
        .env_remove("METRIC_PROVIDERS_CONFIG")
        .env_remove("METRIC_PROVIDERS_CONFIG_FILE");
    if let Some(providers) = providers {
        command
            .env("METRIC_PROVIDERS_CONFIG", providers.to_string())
            .env("METRIC_PROVIDER_CREDENTIAL_LAKE_READER", credential)
            .env(
                "METRIC_PROVIDER_ROOT_CORP_CA_FILE",
                "../metric-providers/tests/fixtures/test-root.pem",
            );
    }
    start_with(
        command,
        Some(&fixture.config),
        Some((&fixture.managed, "temporary")),
    )
}

fn catalog(server: &Server, token: &str, args: &[&str]) -> TestResult<Output> {
    invoke(&server.1, token, "catalog", args, &Value::Null)
}

/// 直接发 HTTP，返回状态码与正文，用于核对服务端的参数校验。
fn raw(server: &Server, method: &str, target: &str, headers: &str) -> TestResult<(u16, Value)> {
    let mut stream = TcpStream::connect(&server.1)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    write!(
        stream,
        "{method} {target} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {TOKEN}\r\n{headers}Connection: close\r\n\r\n"
    )?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    let status = response
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or("status")?;
    let body = response.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    Ok((status, serde_json::from_str(body).unwrap_or(Value::Null)))
}

/// 轮询到作业离开 `running`。
fn settled(server: &Server, run: &str) -> TestResult<Value> {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let body = success(catalog(
            server,
            TOKEN,
            &["sync", "status", "lake", "--run", run],
        )?)?;
        if body["run"]["state"] != "running" {
            return Ok(body["run"].clone());
        }
        assert!(Instant::now() < deadline, "同步未在时限内结束：{body}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn external_entries() -> TestResult {
    let fixture = prepared()?;
    let remote = remote()?;

    // 未配置实例：原有目录入口不变，外部入口对任何实例名都是 404。
    let server = launch(&fixture, None)?;
    assert_eq!(
        success(call(&server.1, TOKEN, &["list"], &Value::Null)?)?["models"],
        json!([])
    );
    for args in [
        &["sync", "status", "lake"][..],
        &["sync", "start", "lake", "--key", "first"],
        &["external", "lake"],
    ] {
        rejected(catalog(&server, TOKEN, args)?, 2, "NOT_FOUND")?;
    }
    drop(server);
    assert!(remote.calls().is_empty());

    // 首次登记的预期代次必须是 0；无效配置同样拒绝启动，且不回显配置。
    assert!(launch(&fixture, Some(&providers(&remote, "lake", 3))).is_err());
    let mut broken = providers(&remote, "lake", 0);
    broken["providers"][0]["instance"]["kind"] = json!("unity");
    assert!(launch(&fixture, Some(&broken)).is_err());
    let mut command = server_command();
    command.env(
        "METRIC_PROVIDERS_CONFIG",
        providers(&remote, "lake", 0).to_string(),
    );
    let refused = start_with(command, Some(&fixture.config), None)
        .err()
        .ok_or("仅目录模式不接受外部目录配置")?
        .to_string();
    assert!(refused.contains("METRIC_PROVIDERS_CONFIG"), "{refused}");
    assert!(!refused.contains("doris_lab"));

    let server = launch(&fixture, Some(&providers(&remote, "lake", 0)))?;
    let status = success(catalog(&server, TOKEN, &["sync", "status", "lake"])?)?;
    assert_eq!(
        (&status["state"], &status["generation"], &status["last"]),
        (&json!("never_synced"), &json!(1), &Value::Null)
    );
    let before = success(catalog(&server, TOKEN, &["external", "lake"])?)?;
    assert_eq!(
        before,
        json!({"state":"never_synced","snapshot":0,"objects":[],"next":null})
    );

    // 启动同步：返回作业号；轮询到完成。
    let start = ["sync", "start", "lake", "--key", "first"];
    let started = success(catalog(&server, TOKEN, &start)?)?;
    let run = started["run"]["id"].as_str().ok_or("run id")?.to_owned();
    assert!(Uuid::parse_str(&run).is_ok());
    assert_eq!(started["run"]["seq"], 1);
    let finished = settled(&server, &run)?;
    // 运行中的同键重放按 059 E11 是 409；结束后重放返回原作业，不重跑。
    let replayed = success(catalog(&server, TOKEN, &start)?)?;
    assert_eq!(replayed["run"], finished);
    assert_eq!(
        (&finished["state"], &finished["category"], &finished["mode"]),
        (&json!("completed"), &Value::Null, &json!("full"))
    );
    assert_eq!(finished["objects"], 5);
    assert!(finished["finished_at"].is_string());
    let status = success(catalog(&server, TOKEN, &["sync", "status", "lake"])?)?;
    assert_eq!(status["state"], "fresh");
    assert_eq!(status["last"]["id"], run.as_str());
    assert_eq!(status["running"], Value::Null);
    // 已结束的作业取消后返回原结果。
    let cancelled = success(catalog(&server, TOKEN, &["sync", "cancel", "lake", &run])?)?;
    assert_eq!(cancelled["run"]["state"], "completed");
    // 远端只收到范围内的只读请求。
    let calls = remote.calls();
    assert!(calls.iter().all(|(method, _)| method == "GET"));
    assert!(calls.iter().all(|(_, target)| !target.contains("private")));
    assert!(
        calls
            .iter()
            .any(|(_, target)| target.ends_with("/tables/order%20lines"))
    );

    // 审计：只有动作、结果、类别与计数；翻页参数生效。
    let events = success(catalog(&server, TOKEN, &["sync", "events", "lake"])?)?;
    let listed = events["events"].as_array().ok_or("events")?;
    assert!(listed.len() >= 2, "{events}");
    assert!(listed.iter().all(|event| event["actor"].is_string()
        && event["action"].is_string()
        && event["outcome"].is_string()
        && event["seq"].is_i64()));
    assert!(!events.to_string().contains("orders"));
    let first_seq = listed[0]["seq"].as_i64().ok_or("seq")?;
    let tail = success(catalog(
        &server,
        TOKEN,
        &[
            "sync",
            "events",
            "lake",
            "--after",
            &first_seq.to_string(),
            "--limit",
            "1",
        ],
    )?)?;
    assert_eq!(tail["events"].as_array().map(Vec::len), Some(1));
    assert_eq!(tail["events"][0], listed[1]);

    // 外部描述：按引用号分页读到全部可见表及字段。
    let mut names = Vec::new();
    let mut objects = Vec::new();
    let mut after = 0;
    let mut snapshot = None;
    for _ in 0..8 {
        let after_text = after.to_string();
        let mut args = vec!["external", "lake", "--limit", "2", "--after", &after_text];
        let snapshot_text = snapshot.map(|value: i64| value.to_string());
        if let Some(text) = &snapshot_text {
            args.extend(["--snapshot", text]);
        }
        let page = success(catalog(&server, TOKEN, &args)?)?;
        assert_eq!(page["state"], "fresh");
        let current = page["snapshot"].as_i64().ok_or("snapshot")?;
        assert_eq!(snapshot.unwrap_or(current), current);
        snapshot = Some(current);
        let items = page["objects"].as_array().ok_or("objects")?;
        assert!(items.len() <= 2);
        for item in items {
            names.push(item["name"].as_str().ok_or("name")?.to_owned());
            objects.push(item.clone());
        }
        match page["next"].as_i64() {
            Some(next) => {
                assert!(next > after);
                after = next;
            }
            None => break,
        }
    }
    names.sort();
    assert_eq!(names, TABLES);
    let snapshot = snapshot.ok_or("snapshot")?;
    assert_eq!(snapshot, 1);
    let orders = objects
        .iter()
        .find(|item| item["name"] == "orders")
        .ok_or("orders")?;
    assert_eq!(orders["namespace"], json!(["doris_lab", "sales"]));
    assert_eq!(orders["kind"], "table");
    assert_eq!(orders["unknown"], json!([]));
    assert!(orders["ref"].is_i64() && orders["observed_at"].is_string());
    assert_eq!(
        orders["fields"],
        json!([
            {"name":"id","type":"long","nullable":true,"position":1},
            {"name":"amount","type":"decimal(12,3)","nullable":true,"position":2},
            {"name":"placed","type":"timestamp(6)","nullable":true,"position":3}
        ])
    );
    let keys: Vec<&str> = orders
        .as_object()
        .map(|entries| entries.keys().map(String::as_str).collect())
        .unwrap_or_default();
    assert_eq!(
        keys,
        [
            "fields",
            "kind",
            "name",
            "namespace",
            "observed_at",
            "ref",
            "unknown"
        ]
    );
    let whole = success(catalog(&server, TOKEN, &["external", "lake"])?)?;
    assert_eq!(whole["objects"].as_array().map(Vec::len), Some(5));
    assert_eq!(whole["next"], Value::Null);
    rejected(
        catalog(&server, TOKEN, &["external", "lake", "--snapshot", "2"])?,
        2,
        "CONFLICT",
    )?;

    // 授权：三项权限各自独立；跨工作区与未登记实例是 404。
    let run_args = ["sync", "status", "lake", "--run", run.as_str()];
    for args in [
        &start[..],
        &run_args,
        &["sync", "cancel", "lake", run.as_str()],
        &["sync", "status", "lake"],
        &["sync", "events", "lake"],
        &["external", "lake"],
    ] {
        rejected(catalog(&server, PEER, args)?, 2, "FORBIDDEN")?;
        rejected(catalog(&server, OTHER, args)?, 2, "NOT_FOUND")?;
    }
    assert_eq!(
        success(catalog(&server, SYNCER, &["sync", "status", "lake"])?)?["state"],
        "fresh"
    );
    rejected(
        catalog(&server, SYNCER, &["sync", "events", "lake"])?,
        2,
        "FORBIDDEN",
    )?;
    rejected(
        catalog(&server, SYNCER, &["external", "lake"])?,
        2,
        "FORBIDDEN",
    )?;
    // 作业只对发起者可见。
    rejected(catalog(&server, SYNCER, &run_args)?, 2, "NOT_FOUND")?;
    for args in [
        &["sync", "status", "absent"][..],
        &["sync", "start", "absent", "--key", "k"],
        &["sync", "events", "absent"],
        &["external", "absent"],
        &[
            "sync",
            "status",
            "lake",
            "--run",
            "8c7f2a52-6d0f-4b6e-9b55-0d7f3a4f9a11",
        ],
    ] {
        rejected(catalog(&server, TOKEN, args)?, 2, "NOT_FOUND")?;
    }

    // 非法参数：CLI 本地拒绝，不发请求；服务端同样拒绝。
    for args in [
        &["sync", "start", "Lake", "--key", "k"][..],
        &["sync", "start", "lake", "--key", "bad key"],
        &["sync", "start", "lake"],
        &["sync", "status", "lake", "--run", "not-a-uuid"],
        &["sync", "cancel", "lake", "../x"],
        &["sync", "events", "lake", "--limit", "0"],
        &["sync", "events", "lake", "--limit", "101"],
        &["sync", "events", "lake", "--after", "-1"],
        &["external", "lake", "--limit", "0"],
        &["external", "lake", "--limit", "101"],
        &["external", "lake", "--after", "-1"],
        &["external", "lake", "--snapshot", "-1"],
        &["external", "../lake"],
    ] {
        let output = invoke("127.0.0.1:1", TOKEN, "catalog", args, &Value::Null)?;
        rejected(output, 2, "INVALID_REQUEST")?;
    }
    let invalid = json!({"error":{"code":"INVALID_REQUEST"}});
    for (method, target, headers) in [
        ("GET", "/v1/catalog/external/lake/objects?limit=abc", ""),
        ("GET", "/v1/catalog/external/lake/objects?limit=0", ""),
        ("GET", "/v1/catalog/external/lake/objects?limit=101", ""),
        (
            "GET",
            "/v1/catalog/external/lake/objects?limit=1&limit=2",
            "",
        ),
        ("GET", "/v1/catalog/external/lake/objects?cursor=1", ""),
        ("GET", "/v1/catalog/external/lake/objects?after=-1", ""),
        ("GET", "/v1/catalog/external/lake/events?snapshot=1", ""),
        ("GET", "/v1/catalog/external/lake/events?limit=101", ""),
        ("GET", "/v1/catalog/external/lake?after=1", ""),
        ("GET", "/v1/catalog/external/Lake", ""),
        ("GET", "/v1/catalog/external/lake/sync/not-a-uuid?x=1", ""),
        (
            "POST",
            "/v1/catalog/external/lake/sync",
            "Content-Length: 0\r\n",
        ),
        (
            "POST",
            "/v1/catalog/external/lake/sync",
            "Idempotency-Key: bad key\r\nContent-Length: 0\r\n",
        ),
        (
            "POST",
            "/v1/catalog/external/lake/sync?force=1",
            "Idempotency-Key: second\r\nContent-Length: 0\r\n",
        ),
    ] {
        assert_eq!(
            raw(&server, method, target, headers)?,
            (400, invalid.clone()),
            "{method} {target}"
        );
    }
    let (status, body) = raw(
        &server,
        "POST",
        "/v1/catalog/external/lake/sync",
        "Idempotency-Key: first\r\nContent-Length: 0\r\n",
    )?;
    assert_eq!(
        (status, body["run"]["id"].as_str()),
        (202, Some(run.as_str()))
    );
    let (status, _) = raw(
        &server,
        "GET",
        "/v1/catalog/external/lake/objects?limit=1",
        "",
    )?;
    assert_eq!(status, 200);

    // 远端拒绝凭据：作业以 auth 失败，实例不可信，外部描述不再给出。
    remote.edit(|lake| lake.authorization = Some("Basic someone-else".to_owned()));
    let denied = success(catalog(
        &server,
        TOKEN,
        &["sync", "start", "lake", "--key", "second"],
    )?)?;
    let denied_run = denied["run"]["id"].as_str().ok_or("run id")?.to_owned();
    assert_ne!(denied_run, run);
    let failed = settled(&server, &denied_run)?;
    assert_eq!(
        (&failed["state"], &failed["category"]),
        (&json!("failed"), &json!("auth"))
    );
    let status = success(catalog(&server, TOKEN, &["sync", "status", "lake"])?)?;
    assert_eq!(status["state"], "untrusted");
    assert_eq!(status["failures"]["auth"], 1);
    let hidden = success(catalog(&server, TOKEN, &["external", "lake"])?)?;
    assert_eq!(
        hidden,
        json!({"state":"untrusted","snapshot":1,"objects":[],"next":null})
    );
    assert!(!hidden.to_string().contains("orders"));
    drop(server);

    // 重启：配置未变时忽略预期代次；端点绑定变化必须给出当前代次，随后代次加一。
    remote.edit(|lake| lake.authorization = Some(CREDENTIAL.to_owned()));
    let server = launch(&fixture, Some(&providers(&remote, "lake", 0)))?;
    let status = success(catalog(&server, TOKEN, &["sync", "status", "lake"])?)?;
    assert_eq!(
        (&status["generation"], &status["state"]),
        (&json!(1), &json!("untrusted"))
    );
    drop(server);
    assert!(launch(&fixture, Some(&providers(&remote, "lake2", 0))).is_err());
    remote.edit(|lake| lake.metalake = "lake2".to_owned());
    let server = launch(&fixture, Some(&providers(&remote, "lake2", 1)))?;
    let status = success(catalog(&server, TOKEN, &["sync", "status", "lake"])?)?;
    assert_eq!(status["generation"], 2);
    let moved = success(catalog(&server, TOKEN, &["external", "lake"])?)?;
    assert_eq!(moved["objects"], json!([]), "换绑后旧描述立即阻断");
    let again = success(catalog(
        &server,
        TOKEN,
        &["sync", "start", "lake", "--key", "third"],
    )?)?;
    let third = settled(&server, again["run"]["id"].as_str().ok_or("run id")?)?;
    assert_eq!(third["state"], "completed");
    let restored = success(catalog(&server, TOKEN, &["external", "lake"])?)?;
    assert_eq!(restored["state"], "fresh");
    assert_eq!(restored["objects"].as_array().map(Vec::len), Some(5));
    Ok(())
}

const DORIS_IMAGE: &str = "apache/doris:all-in-one-4.1.3";
const DORIS_BUILD: &str = "doris-4.1.3-rc02-7126cf65d96";
const GRAVITINO_IMAGE: &str = "apache/gravitino:2.0.0";
const ACCEPT: &str = "Accept: application/vnd.gravitino.v1+json";

fn docker(args: &[&str]) -> TestResult<String> {
    let output = Command::new("docker").args(args).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// 一次性的 Doris 与 Gravitino，同处一个隔离网络；结束时连同网络一并删除。
struct Lab {
    network: String,
    containers: Vec<String>,
}

impl Drop for Lab {
    fn drop(&mut self) {
        for container in &self.containers {
            if let Err(error) = docker(&["rm", "-f", "-v", container]) {
                eprintln!("container cleanup failed: {error}");
            }
        }
        if let Err(error) = docker(&["network", "rm", &self.network]) {
            eprintln!("network cleanup failed: {error}");
        }
    }
}

impl Lab {
    fn new() -> TestResult<Self> {
        let network = format!("metric-live-{}", Uuid::new_v4().simple());
        docker(&["network", "create", &network])?;
        Ok(Self {
            network,
            containers: Vec::new(),
        })
    }

    /// 启动容器并返回 `port` 在回环上的映射端口。
    fn run(&mut self, image: &str, port: &str, extra: &[&str]) -> TestResult<u16> {
        let publish = format!("127.0.0.1::{port}");
        let mut args = vec!["run", "--pull=never", "-d", "--network", &self.network];
        args.extend(extra);
        args.extend(["-p", &publish, image]);
        let container = docker(&args)?;
        self.containers.push(container.clone());
        let address = docker(&["port", &container, &format!("{port}/tcp")])?;
        Ok(address
            .strip_prefix("127.0.0.1:")
            .ok_or("expected loopback")?
            .parse()?)
    }
}

/// 标准 Base64；只用来拼测试账号的 Basic 凭据（Gravitino simple 认证不核对口令）。
fn basic(user: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let plain = format!("{user}:x");
    let mut text = String::from("Basic ");
    for chunk in plain.as_bytes().chunks(3) {
        let word = chunk.iter().enumerate().fold(0u32, |word, (at, byte)| {
            word | u32::from(*byte) << (16 - 8 * at)
        });
        for at in 0..4 {
            if at <= chunk.len() {
                text.push(char::from(TABLE[(word >> (18 - 6 * at) & 63) as usize]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// 以测试账号直接调用 Gravitino 管理接口，只用于搭建与改动被测环境。
fn admin(
    port: u16,
    user: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> TestResult<(u16, Value)> {
    let url = format!("http://127.0.0.1:{port}/api/{path}");
    let credential = format!("{user}:x");
    let mut command = Command::new("curl");
    command.args([
        "-s",
        "-m",
        "120",
        "-X",
        method,
        "-u",
        &credential,
        "-H",
        ACCEPT,
    ]);
    if let Some(body) = body {
        command
            .args(["-H", "Content-Type: application/json", "-d"])
            .arg(body.to_string());
    }
    let output = command.args(["-w", "\n%{http_code}", &url]).output()?;
    let text = String::from_utf8(output.stdout)?;
    let (body, status) = text.rsplit_once('\n').ok_or("curl output")?;
    Ok((
        status.parse()?,
        serde_json::from_str(body).unwrap_or(Value::Null),
    ))
}

fn created(port: u16, method: &str, path: &str, body: &Value) -> TestResult {
    let (status, reply) = admin(port, "admin", method, path, Some(body))?;
    assert_eq!(
        (status, &reply["code"]),
        (200, &json!(0)),
        "{path}: {reply}"
    );
    Ok(())
}

fn doris(port: u16) -> TestResult<Conn> {
    let options = OptsBuilder::new()
        .ip_or_hostname(Some("127.0.0.1"))
        .tcp_port(port)
        .prefer_socket(false)
        .user(Some("root"))
        .tcp_connect_timeout(Some(Duration::from_secs(2)))
        .read_timeout(Some(Duration::from_secs(20)))
        .write_timeout(Some(Duration::from_secs(5)));
    let deadline = Instant::now() + Duration::from_secs(180);
    while Instant::now() < deadline {
        if let Ok(mut connection) = Conn::new(options.clone())
            && let Ok(Some(backend)) = connection.query_first::<Row, _>("SHOW BACKENDS")
            && cluster::text(&backend, "Alive")? == "true"
            && cluster::text(&backend, "TotalCapacity")?
                .split_whitespace()
                .next()
                .and_then(|capacity| capacity.parse::<f64>().ok())
                .is_some_and(|capacity| capacity > 0.0)
        {
            assert_eq!(cluster::text(&backend, "Version")?, DORIS_BUILD);
            return Ok(connection);
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    Err("Doris readiness deadline exceeded".into())
}

/// 启动一次同步并等到结束，返回作业摘要。
fn synced(server: &Server, key: &str) -> TestResult<Value> {
    let started = success(catalog(
        server,
        TOKEN,
        &["sync", "start", "lake", "--key", key],
    )?)?;
    settled(server, started["run"]["id"].as_str().ok_or("run id")?)
}

fn visible(server: &Server) -> TestResult<(Value, Vec<String>)> {
    let page = success(catalog(server, TOKEN, &["external", "lake"])?)?;
    assert_eq!(page["next"], Value::Null);
    let names = page["objects"]
        .as_array()
        .ok_or("objects")?
        .iter()
        .filter_map(|item| item["name"].as_str().map(str::to_owned))
        .collect();
    Ok((page, names))
}

/// 逐列对照 Doris `DESC`：名称、顺序、可空性必须一致；返回类型对不上的列名。
fn mismatched(connection: &mut Conn, page: &Value, table: &str) -> TestResult<Vec<String>> {
    let object = page["objects"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["name"] == table))
        .ok_or("table")?;
    assert_eq!(object["namespace"], json!(["doris_lab", "lab"]));
    assert_eq!(
        (&object["kind"], &object["unknown"]),
        (&json!("table"), &json!([]))
    );
    let fields = object["fields"].as_array().ok_or("fields")?;
    let described: Vec<Row> = connection.query(format!("DESC lab.`{table}`"))?;
    assert_eq!(fields.len(), described.len(), "{table}");
    let mut different = Vec::new();
    for (index, (field, row)) in fields.iter().zip(&described).enumerate() {
        let name = cluster::text(row, "Field")?;
        assert_eq!(field["name"], name.as_str());
        assert_eq!(field["position"], index + 1);
        assert_eq!(
            field["nullable"],
            cluster::text(row, "Null")? == "Yes",
            "{table}.{name}"
        );
        let native = field["type"].as_str().ok_or("type")?;
        let expected = metric_providers::gravitino::types::doris_type(native);
        if expected.as_deref() != Some(cluster::text(row, "Type")?.as_str()) {
            different.push(name);
        }
    }
    Ok(different)
}

const LIVE_TABLES: &str = "
CREATE DATABASE lab;
CREATE TABLE lab.types (
  k BIGINT NOT NULL, c_bool BOOLEAN NULL, c_tiny TINYINT NULL, c_small SMALLINT NULL,
  c_int INT NULL, c_big BIGINT NULL, c_large LARGEINT NULL, c_float FLOAT NULL,
  c_double DOUBLE NULL, c_dec DECIMAL(12,3) NULL, c_dec38 DECIMAL(38,10) NOT NULL,
  c_date DATE NULL, c_dt DATETIME NULL, c_dt3 DATETIME(3) NULL, c_dt6 DATETIME(6) NOT NULL,
  c_char CHAR(8) NULL, c_varchar VARCHAR(32) NULL, c_string STRING NULL, c_json JSON NULL,
  c_variant VARIANT NULL, c_ipv4 IPV4 NULL, c_ipv6 IPV6 NULL, c_array ARRAY<INT> NULL,
  c_map MAP<STRING,INT> NULL, c_struct STRUCT<a:INT,b:STRING> NULL
) DUPLICATE KEY(k) DISTRIBUTED BY HASH(k) BUCKETS 1 PROPERTIES ('replication_num'='1');
CREATE TABLE lab.agg (k BIGINT NOT NULL, c_hll HLL HLL_UNION, c_bitmap BITMAP BITMAP_UNION,
  c_sum BIGINT SUM NULL)
  AGGREGATE KEY(k) DISTRIBUTED BY HASH(k) BUCKETS 1 PROPERTIES ('replication_num'='1');
CREATE TABLE lab.uniq (k BIGINT NOT NULL, v DECIMAL(12,3) NULL)
  UNIQUE KEY(k) DISTRIBUTED BY HASH(k) BUCKETS 1 PROPERTIES ('replication_num'='1');
CREATE TABLE lab.ngram (k BIGINT NOT NULL, s VARCHAR(64) NULL,
  INDEX idx_s (s) USING NGRAM_BF PROPERTIES('gram_size'='3','bf_size'='256'))
  DUPLICATE KEY(k) DISTRIBUTED BY HASH(k) BUCKETS 1 PROPERTIES ('replication_num'='1');
CREATE TABLE lab.`Mixed-Name` (k BIGINT NOT NULL, `Sel ect` INT NULL)
  DUPLICATE KEY(k) DISTRIBUTED BY HASH(k) BUCKETS 1 PROPERTIES ('replication_num'='1');
CREATE VIEW lab.v_types AS SELECT k, c_dec FROM lab.types";

#[test]
#[ignore = "requires Docker images and temporary PostgreSQL"]
fn gravitino_live() -> TestResult {
    let fixture = prepared()?;
    let mut lab = Lab::new()?;
    let backend = lab.run(DORIS_IMAGE, "9030", &["--network-alias", "doris"])?;
    let port = lab.run(
        GRAVITINO_IMAGE,
        "8090",
        &[
            "-e",
            "GRAVITINO_AUTHORIZATION_ENABLE=true",
            "-e",
            "GRAVITINO_AUTHORIZATION_SERVICE_ADMINS=admin",
        ],
    )?;
    let mut connection = doris(backend)?;
    for statement in LIVE_TABLES.split(';') {
        connection.query_drop(statement)?;
    }
    let deadline = Instant::now() + Duration::from_secs(180);
    let version = loop {
        if let Ok((200, reply)) = admin(port, "admin", "GET", "version", None) {
            break reply["version"]["version"].clone();
        }
        assert!(
            Instant::now() < deadline,
            "Gravitino readiness deadline exceeded"
        );
        std::thread::sleep(Duration::from_secs(2));
    };
    assert_eq!(version, "2.0.0");
    println!("gravitino={version} doris={DORIS_BUILD}");

    // 搭建：Metalake、Doris 目录、只读用户与两个角色（基础范围加 types；uniq 单列以便撤销）。
    created(
        port,
        "POST",
        "metalakes",
        &json!({"name":"lake","comment":"","properties":{}}),
    )?;
    created(
        port,
        "POST",
        "metalakes/lake/catalogs",
        &json!({"name":"doris_lab","type":"RELATIONAL","provider":"jdbc-doris","comment":"",
            "properties":{"jdbc-url":"jdbc:mysql://doris:9030",
                "jdbc-driver":"com.mysql.cj.jdbc.Driver","jdbc-user":"root",
                "jdbc-password":""}}),
    )?;
    created(
        port,
        "POST",
        "metalakes/lake/users",
        &json!({"name":"reader"}),
    )?;
    let allow = |name: &str| json!([{"name":name,"condition":"ALLOW"}]);
    created(
        port,
        "POST",
        "metalakes/lake/roles",
        &json!({"name":"lab_base","properties":{},"securableObjects":[
            {"fullName":"doris_lab","type":"CATALOG","privileges":allow("USE_CATALOG")},
            {"fullName":"doris_lab.lab","type":"SCHEMA","privileges":allow("USE_SCHEMA")},
            {"fullName":"doris_lab.lab.types","type":"TABLE","privileges":allow("SELECT_TABLE")}
        ]}),
    )?;
    created(
        port,
        "POST",
        "metalakes/lake/roles",
        &json!({"name":"lab_uniq","properties":{},"securableObjects":[
            {"fullName":"doris_lab.lab.uniq","type":"TABLE","privileges":allow("SELECT_TABLE")}
        ]}),
    )?;
    let grants = "metalakes/lake/permissions/users/reader";
    created(
        port,
        "PUT",
        &format!("{grants}/grant"),
        &json!({"roleNames":["lab_base","lab_uniq"]}),
    )?;

    let config = json!({"providers":[{
        "workspace":"shop","endpoint":format!("http://127.0.0.1:{port}"),"metalake":"lake",
        "generation":0,
        "instance":{"id":"lake","kind":"gravitino","scope":[["doris_lab","lab"]],
            "identity_mode":"name","credential_ref":"lake-reader","tls_roots":["corp-ca"],
            "allowed_hosts":["127.0.0.1"],"call_timeout":5,"max_retries":0}
    }]});

    // 管理员全量：视图不在列表里；NGRAM_BF 表的详情远端不支持，只隔离这一张。
    let server = launch_as(&fixture, Some(&config), &basic("admin"))?;
    let run = synced(&server, "admin")?;
    assert_eq!(
        (&run["state"], &run["category"]),
        (&json!("completed"), &Value::Null),
        "{run}"
    );
    let (page, names) = visible(&server)?;
    assert_eq!(page["state"], "fresh");
    assert_eq!(names, ["Mixed-Name", "agg", "types", "uniq"]);
    // 五张表都读了详情；被隔离的那张留在索引里但不可见，名称不出现在任何输出中。
    println!("admin run: {run}");
    assert_eq!((&run["objects"], &run["details"]), (&json!(5), &json!(5)));
    assert!(!page.to_string().contains("ngram"));
    // 逐列对照 DESC；类型对不上的列正是已知差异，不多不少。
    assert_eq!(
        mismatched(&mut connection, &page, "types")?,
        [
            "c_variant",
            "c_ipv4",
            "c_ipv6",
            "c_array",
            "c_map",
            "c_struct"
        ]
    );
    assert_eq!(
        mismatched(&mut connection, &page, "agg")?,
        ["c_hll", "c_bitmap"]
    );
    assert_eq!(mismatched(&mut connection, &page, "uniq")?, [""; 0]);
    assert_eq!(mismatched(&mut connection, &page, "Mixed-Name")?, [""; 0]);

    // 后端不可达：作业失败，实例仍可信，旧索引原样保留。
    let doris_container = lab.containers[0].clone();
    docker(&["pause", &doris_container])?;
    let run = synced(&server, "paused")?;
    docker(&["unpause", &doris_container])?;
    println!("run with Doris paused: {run}");
    assert_eq!(run["state"], "failed");
    assert!(
        matches!(run["category"].as_str(), Some("transient" | "timeout")),
        "{run}"
    );
    let (page, names) = visible(&server)?;
    assert_eq!(page["state"], "stale");
    assert_eq!(names, ["Mixed-Name", "agg", "types", "uniq"]);
    drop(server);
    let tables = "metalakes/lake/catalogs/doris_lab/schemas/lab/tables";
    let deadline = Instant::now() + Duration::from_secs(120);
    while !matches!(admin(port, "admin", "GET", tables, None), Ok((200, _))) {
        assert!(Instant::now() < deadline, "Gravitino 未恢复");
        std::thread::sleep(Duration::from_secs(2));
    }

    // 只读身份：换凭据不换别名，配置摘要不变；只看得到被授权的表。
    let server = launch_as(&fixture, Some(&config), &basic("reader"))?;
    let run = synced(&server, "reader")?;
    assert_eq!(run["state"], "completed", "{run}");
    let (page, names) = visible(&server)?;
    assert_eq!(names, ["types", "uniq"]);
    assert!(!page.to_string().contains("agg"));

    // 撤权后再同步：该表不再可见。
    created(
        port,
        "PUT",
        &format!("{grants}/revoke"),
        &json!({"roleNames":["lab_uniq"]}),
    )?;
    let run = synced(&server, "revoked")?;
    assert_eq!(run["state"], "completed", "{run}");
    assert_eq!(visible(&server)?.1, ["types"]);
    drop(server);

    // 非成员：同步失败，实例不可信，外部描述全部不给出。
    let server = launch_as(&fixture, Some(&config), &basic("ghost"))?;
    let run = synced(&server, "ghost")?;
    println!("run as non-member: {run}");
    assert_eq!(
        (&run["state"], &run["category"]),
        (&json!("failed"), &json!("permission_denied"))
    );
    let status = success(catalog(&server, TOKEN, &["sync", "status", "lake"])?)?;
    assert_eq!(status["state"], "untrusted");
    let (page, names) = visible(&server)?;
    assert_eq!(
        (page["state"].as_str(), names.len()),
        (Some("untrusted"), 0)
    );
    Ok(())
}
