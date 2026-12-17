//! 059 同步引擎在临时 PostgreSQL 上的验收（H5902—H5906）。
//! 只调用公开入口与脚本服务；另用库所有者连接观察、持锁与注入故障。

use std::fmt::Debug;
use std::net::TcpListener;
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};

use metric_catalog::provider::{BoxFuture, ProviderInstance};
use metric_catalog::{Directory, ExternalRef, Session, SyncEvent, SyncHook, SyncRun, Upgrade};
use serde_json::{Value, json};
use tokio::runtime::Runtime;
use tokio_postgres::types::FromSqlOwned;
use tokio_postgres::{Client, NoTls};

#[path = "provider_sync/commit.rs"]
mod commit;
#[path = "provider_sync/failure.rs"]
mod failure;
#[path = "provider_sync/paging.rs"]
mod paging;
#[path = "provider_sync/permission.rs"]
mod permission;
#[path = "provider_sync/resume.rs"]
mod resume;
#[allow(dead_code)]
#[path = "../../test-support/provider.rs"]
mod script;

use script::{Gate, Script};

/// 测试内的失败：任何可调试的错误都转成文本，由入口统一报告。
pub struct Failure(String);

impl<Cause: Debug> From<Cause> for Failure {
    #[track_caller]
    fn from(cause: Cause) -> Self {
        Self(format!("{cause:?} at {}", std::panic::Location::caller()))
    }
}

type TestResult<T = ()> = Result<T, Failure>;

fn finish(result: TestResult) {
    if let Err(Failure(message)) = result {
        panic!("{message}");
    }
}

/// 同步与审计。
const TOKEN: &str = "0123456789abcdef0123456789abcdef";
/// 同一工作区，只有同步。
const PEER: &str = "2123456789abcdef0123456789abcdef";
/// 同一工作区，只有审计。
const VIEWER: &str = "3123456789abcdef0123456789abcdef";
/// 同一工作区，没有受管授权。
const GUEST: &str = "4123456789abcdef0123456789abcdef";
/// 另一工作区，同步与审计。
const OTHER: &str = "1123456789abcdef0123456789abcdef";

const TABLES: [&str; 8] = [
    "sync_format",
    "provider_instances",
    "sync_runs",
    "sync_work",
    "sync_blocks",
    "external_observations",
    "external_refs",
    "sync_events",
];

fn runtime() -> TestResult<Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

/// 运行外部命令并取回标准输出与标准错误。
fn capture(program: &str, args: &[&str]) -> TestResult<String> {
    let output = Command::new(program).args(args).output()?;
    if !output.status.success() {
        return Err(Failure(format!("{program} {args:?}: {output:?}")));
    }
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Ok(text(&output.stdout) + &text(&output.stderr))
}

fn command(program: &str, args: &[&str]) -> TestResult {
    capture(program, args).map(drop)
}

/// 临时集群：非 root、回环随机端口，结束时停库并删除目录。
pub struct Fixture {
    root: String,
    port: u16,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = Command::new("pg_ctl")
            .args(["-D", &self.root, "-m", "immediate", "stop"])
            .output();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Fixture {
    /// 格式 5 的空库，尚未安装附加表。服务角色只有模式使用权与格式探测表读取权。
    fn base(settings: &str) -> TestResult<Self> {
        let root = format!("/tmp/metric-{}", uuid::Uuid::new_v4());
        std::fs::create_dir(&root)?;
        let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let fixture = Self { root, port };
        let root = fixture.root.as_str();
        command(
            "initdb",
            &[
                "-D",
                root,
                "-U",
                "postgres",
                "--auth-local=trust",
                "--auth-host=scram-sha-256",
                "--no-locale",
                "-E",
                "UTF8",
            ],
        )?;
        let options = format!("-h 127.0.0.1 -p {port} -k {root} {settings}");
        let log = format!("{root}/log");
        command(
            "pg_ctl",
            &["-D", root, "-l", &log, "-o", &options, "-w", "start"],
        )?;
        for file in ["schema", "managed", "governance", "upgrade-042"] {
            fixture.file(file)?;
        }
        fixture.sql(
            "CREATE ROLE catalog_test LOGIN PASSWORD 'temporary'; GRANT USAGE ON SCHEMA metric TO catalog_test; GRANT SELECT ON metric.format TO catalog_test",
        )?;
        fixture.sql("ALTER ROLE postgres PASSWORD 'temporary'")?;
        let owner = Directory::new(&fixture.config("postgres").to_string(), "temporary")?;
        let upgraded = runtime()?.block_on(async {
            let first = owner.upgrade_registry(true).await?;
            let second = owner.upgrade_registry(true).await?;
            TestResult::Ok((first, second))
        })?;
        assert_eq!(upgraded, (Upgrade::Applied, Upgrade::AlreadyApplied));
        Ok(fixture)
    }

    /// 所有者安装附加表并按表授权；不授予删除权，不依赖安装前的全表授权。
    fn install(&self) -> TestResult {
        self.file("external")?;
        self.sql(
            "GRANT SELECT ON metric.sync_format TO catalog_test;
             GRANT SELECT, INSERT ON metric.sync_events, metric.sync_blocks TO catalog_test;
             GRANT SELECT, INSERT, UPDATE ON metric.provider_instances, metric.sync_runs,
                 metric.sync_work, metric.external_observations, metric.external_refs
                 TO catalog_test",
        )
    }

    fn new() -> TestResult<Self> {
        let fixture = Self::base("")?;
        fixture.install()?;
        fixture.install()?;
        Ok(fixture)
    }

    fn psql(&self, mode: &str, input: &str) -> TestResult<String> {
        let port = self.port.to_string();
        capture(
            "psql",
            &[
                "-X",
                "-q",
                "-h",
                &self.root,
                "-p",
                &port,
                "-U",
                "postgres",
                "-d",
                "postgres",
                "-v",
                "ON_ERROR_STOP=1",
                mode,
                input,
            ],
        )
    }

    fn sql(&self, script: &str) -> TestResult {
        self.psql("-c", script).map(drop)
    }

    /// 执行本 crate 目录下的脚本，返回 psql 的输出（含 NOTICE）。
    fn script(&self, name: &str) -> TestResult<String> {
        let path = format!("{}/{name}.sql", env!("CARGO_MANIFEST_DIR"));
        self.psql("-f", &path)
    }

    fn file(&self, name: &str) -> TestResult {
        self.script(name).map(drop)
    }

    fn log(&self) -> TestResult<String> {
        Ok(std::fs::read_to_string(format!("{}/log", self.root))?)
    }

    /// 空来源的部署配置。
    fn config(&self, user: &str) -> Value {
        let access = json!({"models":[]});
        let identity = |workspace: &str, actor: &str, token: &str, managed: Value| {
            json!({"workspace":workspace,"actor":actor,"token":token,"write":false,
                "sources":[],"access":access,"managed":managed})
        };
        json!({
            "database":{"port":self.port,"user":user,"dbname":"postgres"},
            "sources":[],
            "identities":[
                identity("shop", "owner", TOKEN, json!({"sync":true,"audit":true})),
                identity("shop", "peer", PEER, json!({"sync":true})),
                identity("shop", "viewer", VIEWER, json!({"audit":true})),
                identity("shop", "guest", GUEST, json!({})),
                identity("other", "owner", OTHER, json!({"sync":true,"audit":true})),
            ]
        })
    }

    /// 受限服务角色的目录。每次调用相当于一个新进程：注册表为空。
    fn directory(&self) -> TestResult<Arc<Directory>> {
        Ok(Arc::new(Directory::new(
            &self.config("catalog_test").to_string(),
            "temporary",
        )?))
    }

    /// 库所有者的独立连接，经本地套接字，默认无超时。
    async fn owner(&self) -> TestResult<Client> {
        let target = format!(
            "host={} port={} user=postgres dbname=postgres",
            self.root, self.port
        );
        let (client, connection) = tokio_postgres::connect(&target, NoTls).await?;
        tokio::spawn(async move {
            let _ = connection.await;
        });
        Ok(client)
    }
}

/// 单值查询。
async fn value<Found: FromSqlOwned>(owner: &Client, sql: &str) -> TestResult<Found> {
    Ok(owner.query_one(sql, &[]).await?.try_get(0)?)
}

/// 附加表全部内容的摘要，用来证明一段时间内零写入。
async fn fingerprint(owner: &Client) -> TestResult<String> {
    let mut parts = Vec::new();
    for table in TABLES {
        let sql = format!(
            "SELECT md5(COALESCE(string_agg(t::text, '|' ORDER BY t::text), ''))
             FROM metric.{table} t"
        );
        parts.push(value::<String>(owner, &sql).await?);
    }
    Ok(parts.join(","))
}

/// 默认的小页实例配置；`max_retries` 为 0 使耗尽类场景不必等待退避。
fn instance(id: &str, mode: &str, scope: Value) -> Value {
    json!({"id":id,"kind":"script","scope":scope,"identity_mode":mode,"page_size":2,
        "max_retries":0,"credential_ref":"lab","tls_roots":["lab"],
        "allowed_hosts":["catalog.test"]})
}

async fn enroll(
    directory: &Directory,
    config: &Value,
    expected: i64,
    script: &Arc<Script>,
) -> TestResult<i64> {
    let parsed = ProviderInstance::parse(&config.to_string())?;
    Ok(directory
        .register_provider("shop", parsed, expected, script.clone())
        .await?)
}

/// 启动并等待终态。
async fn sync(session: &Session, instance: &str, key: &str) -> TestResult<SyncRun> {
    let started = session.start_sync(instance, key).await?;
    Ok(session.wait_sync(instance, &started.id).await?)
}

async fn completed(session: &Session, instance: &str, key: &str) -> TestResult<SyncRun> {
    let run = sync(session, instance, key).await?;
    assert_eq!(
        (run.state.as_str(), run.category.as_deref()),
        ("completed", None),
        "{instance}/{key}: {run:?}"
    );
    Ok(run)
}

async fn failed(
    session: &Session,
    instance: &str,
    key: &str,
    category: &str,
) -> TestResult<SyncRun> {
    let run = sync(session, instance, key).await?;
    assert_eq!(
        (run.state.as_str(), run.category.as_deref()),
        ("failed", Some(category)),
        "{instance}/{key}: {run:?}"
    );
    Ok(run)
}

/// 已提交索引的全部引用。
async fn refs(directory: &Directory, instance: &str) -> TestResult<Vec<ExternalRef>> {
    let mut found: Vec<ExternalRef> = Vec::new();
    loop {
        let after = found.last().map_or(0, |last| last.ref_no);
        let page = directory
            .external_refs("shop", instance, after, 1000)
            .await?;
        let last = page.len() < 1000;
        found.extend(page);
        if last {
            return Ok(found);
        }
    }
}

/// 该名称的当前引用（未被替换的那一条）。
fn named<'a>(refs: &'a [ExternalRef], name: &str) -> TestResult<&'a ExternalRef> {
    let mut matched = refs
        .iter()
        .filter(|item| item.name == name && !item.replaced);
    match (matched.next(), matched.next()) {
        (Some(found), None) => Ok(found),
        _ => Err(Failure(format!("reference {name}: {refs:?}"))),
    }
}

/// 状态、原因、可见性的简写，按名称排序。
fn summary(refs: &[ExternalRef]) -> Vec<(String, String, bool)> {
    let mut rows: Vec<_> = refs
        .iter()
        .filter(|item| !item.replaced)
        .map(|item| (item.name.clone(), item.state.clone(), item.visible))
        .collect();
    rows.sort();
    rows
}

fn row(name: &str, state: &str, visible: bool) -> (String, String, bool) {
    (name.to_owned(), state.to_owned(), visible)
}

/// 写入点钩子：记录到达的位置，并在指定位置的第 n 次到达时停住。
#[derive(Default)]
pub struct Hook {
    stops: Mutex<Vec<(String, usize, Arc<Gate>)>>,
    seen: Mutex<Vec<String>>,
}

impl Hook {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// 在 `point` 的第 `nth` 次到达（从 1 起）时停住，直到屏障放行。
    fn stop(&self, point: &str, nth: usize) -> Arc<Gate> {
        let gate = Gate::new();
        self.stops
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((point.to_owned(), nth, Arc::clone(&gate)));
        gate
    }

    fn count(&self, point: &str) -> usize {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|seen| *seen == point)
            .count()
    }

    async fn wait(&self, point: &str, count: usize) {
        while self.count(point) < count {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }
}

impl SyncHook for Hook {
    fn reached<'a>(&'a self, point: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.seen
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(point.to_owned());
            let gate = {
                let mut stops = self.stops.lock().unwrap_or_else(PoisonError::into_inner);
                let mut hit = None;
                for (index, (name, left, _)) in stops.iter_mut().enumerate() {
                    if name == point {
                        *left -= 1;
                        if *left == 0 {
                            hit = Some(index);
                        }
                        break;
                    }
                }
                hit.map(|index| stops.remove(index).2)
            };
            if let Some(gate) = gate {
                gate.hold().await;
            }
        })
    }
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn sync_paging() {
    finish(paging::run());
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn sync_partial_failure() {
    finish(failure::run());
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn sync_permission_change() {
    finish(permission::run());
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn sync_resume() {
    finish(resume::run());
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn sync_commit() {
    finish(commit::run());
}
