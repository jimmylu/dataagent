//! 063：目录验收。需要外部环境的用例标注 `#[ignore]` 并写明依赖；边界用例在门禁内运行。
//!
//! 公共夹具自包含：临时 PostgreSQL、受管部署配置、升级工具与脚本化 Unity Catalog 服务。

use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

#[path = "acceptance/boundary.rs"]
mod boundary;
#[path = "acceptance/end_to_end.rs"]
mod end_to_end;
#[path = "acceptance/isolation.rs"]
mod isolation;
#[path = "acceptance/observability.rs"]
mod observability;
#[path = "acceptance/scale.rs"]
mod scale;
#[path = "acceptance/upgrade.rs"]
mod upgrade;

// 060 的外部目录验收已把同一份脚本化 Unity 服务与它的 HTTP 夹具作为模块加载；验收夹具自包含，
// 不依赖既有测试的模块可见性，所以这里再加载一次。
#[allow(dead_code, clippy::duplicate_mod)]
#[path = "../../../test-support/http.rs"]
mod http;
#[allow(dead_code, clippy::duplicate_mod)]
#[path = "../../../test-support/unity.rs"]
mod store;

use store::{Store, Unity, table, view};

const PEER: &str = "2123456789abcdef0123456789abcdef";

/// 脚本化 Unity Catalog 服务的固定身份。
const BEARER: &str = "Bearer uc-reader-token";
const METASTORE: &str = "f227aa1a-8ac8-4558-b359-5d9cfc8708f3";
const ORDERS: [(&str, &str, bool); 3] = [
    ("id", "bigint", false),
    ("region", "string", true),
    ("amount", "decimal(12,3)", true),
];

/// 只建集群的临时 PostgreSQL；`settings` 追加到 `pg_ctl -o`。
fn cluster_with(settings: &str) -> TestResult<(Cluster, u16)> {
    let directory = format!("/tmp/metric-{}", uuid::Uuid::new_v4());
    std::fs::create_dir(&directory)?;
    let cluster = Cluster(directory);
    let init = Command::new("initdb")
        .args([
            "-D",
            &cluster.0,
            "-U",
            "postgres",
            "--auth-local=trust",
            "--auth-host=scram-sha-256",
            "--no-locale",
            "-E",
            "UTF8",
        ])
        .output()?;
    assert!(init.status.success(), "{init:?}");
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let start = Command::new("pg_ctl")
        .args([
            "-D",
            &cluster.0,
            "-l",
            &format!("{}/log", cluster.0),
            "-o",
            &format!("-h 127.0.0.1 -p {port} -k {} {settings}", cluster.0),
            "-w",
            "start",
        ])
        .output()?;
    assert!(start.status.success(), "{start:?}");
    Ok((cluster, port))
}

/// 定位格式 5 升级工具：`METRIC_TEST_UPGRADE_BIN` 优先，否则从工作区构建。
fn upgrade_tool() -> PathBuf {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY
        .get_or_init(|| {
            if let Some(binary) = std::env::var_os("METRIC_TEST_UPGRADE_BIN") {
                return binary.into();
            }
            let output = Command::new(env!("CARGO"))
                .args([
                    "build",
                    "--locked",
                    "-p",
                    "metric-catalog",
                    "--example",
                    "catalog_upgrade",
                    "--message-format=json-render-diagnostics",
                ])
                .stderr(Stdio::inherit())
                .output()
                .unwrap_or_else(|error| panic!("cargo build: {error}"));
            assert!(output.status.success());
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .find_map(|item| {
                    if item["target"]["name"] == "catalog_upgrade" {
                        item["executable"].as_str().map(PathBuf::from)
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| panic!("missing catalog_upgrade"))
        })
        .clone()
}

struct Fixture {
    cluster: Cluster,
    port: u16,
    config: Value,
    managed: Value,
    draft: Value,
    reader: String,
}

impl Fixture {
    /// 格式 4 的受管目录库，读取账号指向 `backend` 端口。
    ///
    /// `database()` 已建好目录结构和服务角色，这里只补升级工具要用的口令。
    fn new(backend: u16) -> TestResult<Self> {
        let (cluster, port) = database()?;
        let fixture = Self::with(cluster, port, backend)?;
        fixture.owner()?;
        for file in ["managed", "governance", "upgrade-042"] {
            fixture.run(&std::fs::read_to_string(format!(
                "../metric-catalog/{file}.sql"
            ))?)?;
        }
        Ok(fixture)
    }

    /// 在空集群上建目录结构、服务角色与升级工具需要的超级用户口令。
    fn install(&self) -> TestResult {
        self.run(&std::fs::read_to_string("../metric-catalog/schema.sql")?)?;
        self.roles()
    }

    /// 升级工具用超级用户连接，给它设口令。
    fn owner(&self) -> TestResult {
        self.run("ALTER ROLE postgres PASSWORD 'temporary'")
    }

    /// 服务角色与升级工具的连接角色。
    fn roles(&self) -> TestResult {
        self.run(
            "CREATE ROLE catalog_test LOGIN PASSWORD 'temporary';
             GRANT USAGE ON SCHEMA metric TO catalog_test;
             GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test;
             ALTER ROLE postgres PASSWORD 'temporary'",
        )
    }

    /// 在已有集群上组装部署配置。
    fn with(cluster: Cluster, port: u16, backend: u16) -> TestResult<Self> {
        let input: Value = serde_json::from_slice(oracle::closing::REQUEST)?;
        let table = &input["catalog"]["tables"][0];
        let access = json!({"models":["inventory_metrics"],"read":true,"discover":true});
        let config = json!({
            "database":{"port":port,"user":"catalog_test","dbname":"postgres"},
            "sources":[{"workspace":"shop","id":"stock","version":1,"table":table},
                       {"workspace":"other","id":"stock","version":1,"table":table}],
            "identities":[
                {"workspace":"shop","actor":"owner","token":TOKEN,"write":true,"sources":["stock"],"access":access,
                 "managed":{"execute":true,"publish":true,"rollback":true,"historical":true,"cancel_others":true,"audit":true,"recover":true,"revoke":true,"retire":true,"sync":true,"external":true}},
                {"workspace":"other","actor":"owner","token":OTHER,"write":true,"sources":["stock"],"access":access,
                 "managed":{"execute":true,"audit":true}},
                {"workspace":"shop","actor":"peer","token":PEER,"write":false,"sources":["stock"],
                 "access":{"models":["inventory_metrics"]},"managed":{"execute":true}}]
        });
        let reader = format!(
            r#"{{"model":"inventory_snapshots","port":{backend},"table":"stock_detail","grain":true,"columns":{{"amount":true,"approved":true,"quantity":true,"region":true,"snapshot_day":true,"warehouse":true}},"max_rows":20,"max_bytes":4096,"timeout_secs":15}}"#
        );
        let managed = json!({"workspace":"shop","source":"stock","source_version":1,"quota":1,
            "bindings":[{"version":7,"reader":serde_json::from_str::<Value>(&reader)?}]});
        let draft = json!({"name":"inventory_metrics","definition":input["metric_view"]["definition"],
            "expected_head":0,"sources":[{"id":"stock","version":1}],
            "queries":[{"name":"regional","sql":input["query"]}]});
        Ok(Self {
            cluster,
            port,
            config,
            managed,
            draft,
            reader,
        })
    }

    fn run(&self, script: &str) -> TestResult {
        sql(&self.cluster, &self.port.to_string(), script)
    }

    /// `psql -At` 的输出，去掉首尾空白。
    fn query(&self, script: &str) -> TestResult<String> {
        let output = Command::new("psql")
            .args(["-X", "-At", "-h", &self.cluster.0, "-p"])
            .arg(self.port.to_string())
            .args([
                "-U",
                "postgres",
                "-d",
                "postgres",
                "-v",
                "ON_ERROR_STOP=1",
                "-c",
            ])
            .arg(script)
            .output()?;
        assert!(output.status.success(), "{output:?}");
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    }

    fn start(&self) -> TestResult<Server> {
        self.start_as("temporary")
    }

    /// 以给定的后端读取口令启动受管服务。
    fn start_as(&self, secret: &str) -> TestResult<Server> {
        start(Some(&self.config), Some((&self.managed, secret)))
    }

    /// 用升级工具操作配置指向的库，返回是否成功与标准输出。
    fn upgrade(&self, tool: &std::path::Path, mode: &str) -> TestResult<(bool, String)> {
        let mut config = self.config.clone();
        config["database"]["user"] = json!("postgres");
        let result = Command::new(tool)
            .arg(mode)
            .env("METRIC_CATALOG_CONFIG", config.to_string())
            .env("METRIC_CATALOG_PASSWORD", "temporary")
            .output()?;
        Ok((
            result.status.success(),
            String::from_utf8_lossy(&result.stdout).trim().to_owned(),
        ))
    }

    /// 升到格式 5 并授权服务角色。
    fn format5(&self) -> TestResult {
        let (ok, said) = self.upgrade(&upgrade_tool(), "--apply")?;
        assert!(ok && said == "upgraded", "{said}");
        self.run("GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO catalog_test")?;
        Ok(())
    }

    /// 安装外部同步表并授权服务角色。
    fn external(&self) -> TestResult {
        self.run(&std::fs::read_to_string("../metric-catalog/external.sql")?)?;
        self.run(
            "GRANT SELECT ON metric.sync_format TO catalog_test;
             GRANT SELECT, INSERT ON metric.sync_events, metric.sync_blocks TO catalog_test;
             GRANT SELECT, INSERT, UPDATE ON metric.provider_instances, metric.sync_runs,
                 metric.sync_work, metric.external_observations, metric.external_refs
                 TO catalog_test",
        )?;
        Ok(())
    }
}

fn audit(server: &Server, token: &str) -> TestResult<Output> {
    Ok(metric()
        .args(["audit", "list"])
        .env("METRIC_CATALOG_ADDR", &server.1)
        .env("METRIC_CATALOG_TOKEN", token)
        .output()?)
}

/// 直接发一个 HTTP 请求，返回状态码、正文与往返耗时。
fn http(
    server: &Server,
    token: &str,
    method: &str,
    target: &str,
    headers: &str,
    body: Option<&str>,
) -> TestResult<(u16, Value, Duration)> {
    let started = Instant::now();
    let mut stream = TcpStream::connect(&server.1)?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let payload = body.unwrap_or_default();
    write!(
        stream,
        "{method} {target} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\n{headers}Connection: close\r\nContent-Length: {}\r\n\r\n{payload}",
        payload.len()
    )?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    let elapsed = started.elapsed();
    let status = response
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or("status")?;
    let body = response.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    Ok((
        status,
        serde_json::from_str(body).unwrap_or(Value::Null),
        elapsed,
    ))
}

/// 最近秩百分位。
fn percentile(samples: &mut [Duration], percent: usize) -> Duration {
    samples.sort();
    let index = (samples.len() * percent)
        .div_ceil(100)
        .saturating_sub(1)
        .min(samples.len() - 1);
    samples[index]
}

/// 脚本化 Unity Catalog 的世界：两张表与一个视图。
fn world() -> Store {
    let mut store = Store::new(METASTORE);
    store.put(table(
        ["lab", "sales", "orders"],
        "EXTERNAL",
        "id-orders",
        100,
        &ORDERS,
    ));
    store.put(table(
        ["lab", "sales", "stock"],
        "MANAGED",
        "id-stock",
        101,
        &ORDERS[..1],
    ));
    let source = ["lab.sales.orders"];
    store.put(view(
        ["lab", "sales", "v_orders"],
        "VIEW",
        "id-v-orders",
        102,
        &ORDERS[..1],
        "SELECT id FROM lab.sales.orders",
        &source,
    ));
    store.authorization = Some(BEARER.to_owned());
    store
}

/// 外部目录实例的部署配置。
fn providers(endpoint: &str) -> Value {
    json!({"providers":[{
        "workspace":"shop","endpoint":endpoint,"metastore":METASTORE,"generation":0,
        "instance":{"id":"uc","kind":"unity","scope":[["lab","sales"]],"identity_mode":"stable_id",
            "credential_ref":"uc-reader","tls_roots":["corp-ca"],"allowed_hosts":["127.0.0.1"],
            "call_timeout":5,"max_retries":0}}]})
}

/// 以给定的外部目录配置启动受管服务。
fn launch(fixture: &Fixture, providers: Option<&Value>) -> TestResult<Server> {
    let mut command = server_command();
    command
        .env_remove("METRIC_PROVIDERS_CONFIG")
        .env_remove("METRIC_PROVIDERS_CONFIG_FILE");
    if let Some(providers) = providers {
        command
            .env("METRIC_PROVIDERS_CONFIG", providers.to_string())
            .env("METRIC_PROVIDER_CREDENTIAL_UC_READER", BEARER)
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

/// 启动一次同步并轮询到作业离开 `running`。
fn synced(server: &Server, key: &str) -> TestResult<Value> {
    let started = success(catalog(
        server,
        TOKEN,
        &["sync", "start", "uc", "--key", key],
    )?)?;
    let run = started["run"]["id"].as_str().ok_or("run id")?.to_owned();
    settled(server, &run)
}

/// 轮询到指定作业离开 `running`。
fn settled(server: &Server, run: &str) -> TestResult<Value> {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let body = success(catalog(
            server,
            TOKEN,
            &["sync", "status", "uc", "--run", run],
        )?)?;
        if body["run"]["state"] != "running" {
            return Ok(body["run"].clone());
        }
        assert!(Instant::now() < deadline, "同步未在时限内结束：{body}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// 逐页读出实例的全部外部描述，返回实例状态、快照号与按名称排序的对象。
fn described(server: &Server) -> TestResult<(String, i64, Vec<Value>)> {
    let mut objects = Vec::new();
    let mut after = 0;
    let mut snapshot: Option<i64> = None;
    loop {
        let after_text = after.to_string();
        let mut args = vec!["external", "uc", "--limit", "100", "--after", &after_text];
        let snapshot_text = snapshot.map(|value| value.to_string());
        if let Some(text) = &snapshot_text {
            args.extend(["--snapshot", text]);
        }
        let page = success(catalog(server, TOKEN, &args)?)?;
        snapshot = page["snapshot"].as_i64();
        objects.extend(page["objects"].as_array().ok_or("objects")?.iter().cloned());
        match page["next"].as_i64() {
            Some(next) => {
                assert!(next > after);
                after = next;
            }
            None => {
                objects.sort_by_key(|item| item["name"].as_str().map(str::to_owned));
                let state = page["state"].as_str().ok_or("state")?.to_owned();
                return Ok((state, snapshot.ok_or("snapshot")?, objects));
            }
        }
    }
}

fn names(objects: &[Value]) -> Vec<&str> {
    objects
        .iter()
        .filter_map(|item| item["name"].as_str())
        .collect()
}

/// 转发到脚本服务的回环代理；置位后暂停把对象列表阶段的远端应答转给客户端，
/// 用于让同步停在对象列表调用中。
struct Proxy {
    port: u16,
    held: Arc<AtomicBool>,
    refuse: Arc<AtomicBool>,
}

impl Proxy {
    fn start(target: u16) -> TestResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let held = Arc::new(AtomicBool::new(false));
        let flag = held.clone();
        let refuse = Arc::new(AtomicBool::new(false));
        let closed = refuse.clone();
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                if closed.load(Ordering::SeqCst) {
                    drop(client);
                    continue;
                }
                let Ok(remote) = TcpStream::connect(("127.0.0.1", target)) else {
                    continue;
                };
                let (Ok(mut request), Ok(mut response)) = (client.try_clone(), client.try_clone())
                else {
                    continue;
                };
                let (Ok(mut upstream), Ok(mut downstream)) =
                    (remote.try_clone(), remote.try_clone())
                else {
                    continue;
                };
                // 请求照常转发并记下这条连接是否请求过对象列表。
                let listing = Arc::new(AtomicBool::new(false));
                let seen = listing.clone();
                std::thread::spawn(move || {
                    let mut buffer = [0u8; 8192];
                    loop {
                        let read = match request.read(&mut buffer) {
                            Ok(0) | Err(_) => break,
                            Ok(read) => read,
                        };
                        if !seen.load(Ordering::SeqCst)
                            && buffer[..read]
                                .windows(8)
                                .any(|window| window == b"/tables?")
                        {
                            seen.store(true, Ordering::SeqCst);
                        }
                        if upstream.write_all(&buffer[..read]).is_err() {
                            break;
                        }
                    }
                });
                let flag = flag.clone();
                std::thread::spawn(move || {
                    let mut buffer = [0u8; 8192];
                    loop {
                        let read = match downstream.read(&mut buffer) {
                            Ok(0) | Err(_) => break,
                            Ok(read) => read,
                        };
                        while listing.load(Ordering::SeqCst) && flag.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        if response.write_all(&buffer[..read]).is_err() {
                            break;
                        }
                    }
                });
            }
        });
        Ok(Self { port, held, refuse })
    }

    fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn hold(&self, held: bool) {
        self.held.store(held, Ordering::SeqCst);
    }

    /// 置位后新连接立即断开，模拟外部目录不可用。
    fn refuse(&self, refuse: bool) {
        self.refuse.store(refuse, Ordering::SeqCst);
    }
}
