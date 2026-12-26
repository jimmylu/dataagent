//! H6303：目录规模。结构性断言与实测数字分开；耗时与内存只打印，不设阈值。

use super::*;
use std::cell::Cell;
use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::sync::atomic::AtomicUsize;

const TABLES: i64 = 10_000;
const COLUMNS: i64 = 50;
const MODELS: i64 = 1_000;
const COLD: usize = 10;
const WARM: usize = 200;
const JSON: &str = "Content-Type: application/json\r\n";

/// 一次可重复计时的请求：名称与闭包。
type Operation = (
    &'static str,
    Box<dyn Fn(&Server, &str) -> TestResult<(u16, Value, Duration)>>,
);

/// 只接受连接并立即关闭的后端桩，统计连接次数。
struct Stub(Arc<AtomicUsize>);

impl Stub {
    fn start() -> TestResult<(Self, u16)> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let count = Arc::new(AtomicUsize::new(0));
        let shared = count.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                shared.fetch_add(1, Ordering::SeqCst);
                drop(stream);
            }
        });
        Ok((Self(count), port))
    }

    fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

/// 临时 PostgreSQL 的语句日志：按标记切出一次请求的窗口，统计其中的语句数。
struct Journal {
    path: PathBuf,
    offset: Cell<u64>,
}

impl Journal {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: Cell::new(0),
        }
    }

    /// 写一条带唯一标记的语句，作为窗口的起点或终点。
    fn mark(&self, fixture: &Fixture) -> TestResult<String> {
        let mark = format!("metric-mark-{}", uuid::Uuid::new_v4());
        fixture.query(&format!("SELECT '{mark}'"))?;
        Ok(mark)
    }

    /// 两个标记之间 `log_min_duration_statement` 记下的语句数。
    fn count(&self, from: &str, to: &str) -> TestResult<usize> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let mut file = File::open(&self.path)?;
            file.seek(SeekFrom::Start(self.offset.get()))?;
            let mut text = String::new();
            file.read_to_string(&mut text)?;
            if let Some(end) = text.find(to) {
                let start = text.find(from).ok_or("起点标记不在上一个窗口之后")?;
                assert!(start < end);
                let window = &text[start..end];
                self.offset.set(self.offset.get() + end as u64);
                return Ok(window
                    .lines()
                    .filter(|line| line.contains("LOG:  duration:"))
                    .count());
            }
            assert!(Instant::now() < deadline, "终点标记没有写入日志");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// 一次请求的往返耗时与数据库语句数。
fn measured(
    journal: &Journal,
    fixture: &Fixture,
    request: impl FnOnce() -> TestResult<(u16, Value, Duration)>,
) -> TestResult<(u16, Value, Duration, usize)> {
    let from = journal.mark(fixture)?;
    let (status, body, elapsed) = request()?;
    let to = journal.mark(fixture)?;
    let statements = journal.count(&from, &to)?;
    Ok((status, body, elapsed, statements))
}

/// 以配置文件启动受管服务；可见性清单超过环境变量上限，只能走文件。
fn launch_file(fixture: &Fixture, path: &std::path::Path) -> TestResult<Server> {
    let mut command = server_command();
    command
        .env_remove("METRIC_CATALOG_CONFIG")
        .arg("--enable-catalog")
        .env("METRIC_CATALOG_CONFIG_FILE", path)
        .env("METRIC_CATALOG_PASSWORD", "temporary")
        .arg("--enable-managed")
        .env("METRIC_MANAGED_CONFIG", fixture.managed.to_string())
        .env("METRIC_DORIS_PASSWORD", "temporary");
    Server::start(&mut command)
}

/// 服务进程的常驻内存，单位 KiB。
fn memory(server: &Server) -> TestResult<u64> {
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &server.0.id().to_string()])
        .output()?;
    Ok(String::from_utf8(output.stdout)?.trim().parse()?)
}

fn millis(samples: &mut [Duration], percent: usize) -> f64 {
    percentile(samples, percent).as_secs_f64() * 1000.0
}

/// 翻到列表末页，返回末页的请求地址。
///
/// 游标按身份只保留最近 128 条、最长 5 分钟，服务重启后全部失效，
/// 所以每次测量末页之前都重新翻页。
fn last_page(server: &Server) -> TestResult<String> {
    let mut cursor: Option<String> = None;
    loop {
        let target = match &cursor {
            Some(cursor) => format!("/v1/catalog/objects?limit=100&cursor={cursor}"),
            None => "/v1/catalog/objects?limit=100".to_owned(),
        };
        let (status, page, _) = http(server, TOKEN, "GET", &target, "", None)?;
        assert_eq!(status, 200, "{page}");
        match page["next_cursor"].as_str() {
            Some(next) => cursor = Some(next.to_owned()),
            None => return Ok(target),
        }
    }
}

#[test]
#[ignore = "requires temporary PostgreSQL with statement logging"]
fn catalog_scale() -> TestResult {
    let (stub, backend) = Stub::start()?;
    let (cluster, port) =
        cluster_with("-c log_min_duration_statement=0 -c log_parameter_max_length=0")?;
    let mut fixture = Fixture::with(cluster, port, backend)?;
    fixture.install()?;
    for file in ["managed", "governance", "upgrade-042"] {
        fixture.run(&std::fs::read_to_string(format!(
            "../metric-catalog/{file}.sql"
        ))?)?;
    }
    fixture.format5()?;

    // 1 万张表、每表 50 列：写入来源版本，由触发器建对象、版本与字段。
    let started = Instant::now();
    fixture.run(&format!(
        "INSERT INTO metric.source_versions
         SELECT 'shop','t'||lpad(n::text,5,'0'),1,
           jsonb_build_object('name','table_'||lpad(n::text,5,'0'),'columns',(
             SELECT jsonb_agg(jsonb_build_object('name','c'||lpad(c::text,2,'0'),
               'type','int64','nullable',c%2=0) ORDER BY c)
             FROM generate_series(1,{COLUMNS}) c))::text
         FROM generate_series(1,{TABLES}) n"
    ))?;
    println!("scale tables inserted in {:?}", started.elapsed());
    let tables: Vec<String> = fixture
        .query(
            "SELECT object_id FROM metric.objects
             WHERE workspace='shop' AND kind='TABLE' AND local_name LIKE 'table_%'
             ORDER BY local_name",
        )?
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(tables.len(), TABLES as usize);
    let stock = fixture.query(
        "SELECT object_id FROM metric.objects WHERE workspace='shop' AND kind='TABLE' AND legacy_key='stock'",
    )?;

    // 1 千个模型：都建在受管部署的普通来源上，经 HTTP 逐个创建。
    // 另建一个标准模型：它的登记查询在读取器的已批准计划里，准入测量用它。
    let names: Vec<String> = (1..=MODELS)
        .map(|number| format!("model_{number:04}"))
        .chain(["inventory_metrics".to_owned()])
        .collect();
    fixture.config["identities"][0]["access"]["models"] = json!(names);
    fixture.config["identities"][0]["managed"]["sql"] = json!(true);
    fixture.config["identities"][0]["managed"]["dynamic_sql"] = json!(true);
    // 模型定义引用部署里普通来源的逻辑表名，物理表名由受管配置给出。
    let table = fixture.config["sources"][0]["table"]["name"]
        .as_str()
        .ok_or("source table")?
        .to_owned();
    let server = fixture.start()?;
    let started = Instant::now();
    let mut slowest = Duration::ZERO;
    for name in &names {
        let body = if name == "inventory_metrics" {
            fixture.draft.clone()
        } else {
            json!({
                "name": name,
                "expected_head": 0,
                "definition": format!("version: 0.1\nsource: {table}\nmeasures: [{{name: total, expr: SUM(quantity)}}, {{name: entries, expr: COUNT(*)}}]\n"),
                "sources": [{"id": "stock", "version": 1}],
                "queries": [{"name": "total", "sql": format!("SELECT MEASURE(total) AS total, MEASURE(entries) AS entries FROM {name}")}]
            })
        };
        let began = Instant::now();
        let (status, reply, _) = http(
            &server,
            TOKEN,
            "POST",
            "/v1/assets/models",
            &format!("Idempotency-Key: {name}\r\n{JSON}"),
            Some(&body.to_string()),
        )?;
        assert_eq!(status, 201, "{name}: {reply}");
        slowest = slowest.max(began.elapsed());
    }
    println!(
        "scale models created in {:?}, slowest single create {:?}",
        started.elapsed(),
        slowest
    );
    drop(server);
    let models: Vec<String> = fixture
        .query(
            "SELECT object_id FROM metric.objects
             WHERE workspace='shop' AND kind='METRIC_VIEW' ORDER BY local_name",
        )?
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(models.len(), MODELS as usize + 1);
    fixture.run(&format!(
        "INSERT INTO metric.bindings VALUES ('shop','stock',1,7,sha256(convert_to('metric-doris/040/{}','UTF8')));
         INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,actor,reviewed,removed_queries,request_key,request_hash)
         SELECT 'shop','model_'||lpad(n::text,4,'0'),1,1,'stock',1,7,'owner',false,'{{}}','release'||n,sha256('test')
         FROM generate_series(1,{MODELS}) n;
         INSERT INTO metric.publications(workspace,name,publication,revision,source_id,source_version,binding_version,actor,reviewed,removed_queries,request_key,request_hash)
         VALUES ('shop','inventory_metrics',1,1,'stock',1,7,'owner',false,'{{}}','release0',sha256('test'))",
        fixture.reader
    ))?;
    assert_eq!(
        fixture.query(
            "SELECT (SELECT count(*) FROM metric.object_fields f JOIN metric.objects o USING(workspace,object_id)
                     WHERE o.local_name LIKE 'table_%' AND f.role='COLUMN')
                 || ' ' || (SELECT count(*) FROM metric.publications)"
        )?,
        format!("{} {}", TABLES * COLUMNS, MODELS + 1)
    );

    // 可见性清单：所有者看全部，少量资产账号只看三个对象。
    let mut grants: Vec<Value> = tables
        .iter()
        .map(|id| json!({"id": id, "discover": true}))
        .collect();
    for index in [0, TABLES as usize - 1] {
        grants[index]["describe"] = json!(true);
    }
    grants.push(json!({"id": stock, "discover": true, "describe": true}));
    grants.extend(models.iter().map(|id| json!({"id": id, "discover": true})));
    fixture.config["identities"][0]["access"]["objects"] = json!(grants);
    fixture.config["identities"][2]["access"]["objects"] = json!([
        {"id": tables[0], "discover": true},
        {"id": models[1], "discover": true},
        {"id": models[2], "discover": true}
    ]);
    let path = PathBuf::from(format!("{}/catalog.json", fixture.cluster.0));
    std::fs::write(&path, fixture.config.to_string())?;
    let bytes = std::fs::metadata(&path)?.len();
    assert!(bytes <= 1024 * 1024, "配置文件 {bytes} 字节超过上限");
    println!("scale config bytes={bytes}");

    let journal = Journal::new(PathBuf::from(format!("{}/log", fixture.cluster.0)));
    let server = launch_file(&fixture, &path)?;

    // 走完所有者可见的全部对象，记住末页游标。
    let mut cursor: Option<String> = None;
    let mut seen = Vec::new();
    loop {
        let target = match &cursor {
            Some(cursor) => format!("/v1/catalog/objects?limit=100&cursor={cursor}"),
            None => "/v1/catalog/objects?limit=100".to_owned(),
        };
        let (status, page, _) = http(&server, TOKEN, "GET", &target, "", None)?;
        assert_eq!(status, 200, "{page}");
        for object in page["objects"].as_array().ok_or("objects")? {
            seen.push(object["name"].as_str().ok_or("name")?.to_owned());
        }
        match page["next_cursor"].as_str() {
            Some(next) => cursor = Some(next.to_owned()),
            None => break,
        }
    }
    assert_eq!(seen.len(), TABLES as usize + MODELS as usize + 2);
    // 列表按名称排序：标准模型在最前，1 万张表在最后。
    assert_eq!(
        seen.first().map(String::as_str),
        Some("local.default.inventory_metrics")
    );
    assert_eq!(
        seen.last().map(String::as_str),
        Some(format!("local.default.table_{TABLES:05}").as_str())
    );
    let (status, page, _) = http(
        &server,
        PEER,
        "GET",
        "/v1/catalog/objects?limit=100",
        "",
        None,
    )?;
    assert_eq!(status, 200, "{page}");
    let peer: Vec<&str> = page["objects"]
        .as_array()
        .ok_or("objects")?
        .iter()
        .filter_map(|object| object["name"].as_str())
        .collect();
    assert_eq!(
        peer,
        [
            "local.default.model_0001",
            "local.default.model_0002",
            "local.default.table_00001"
        ]
    );
    assert_eq!(page["next_cursor"], Value::Null);

    let detail = format!("/v1/catalog/objects/{}", tables[0]);
    let dependents = format!("/v1/catalog/objects/{stock}/dependents");
    let narrowed = format!("{dependents}?model=model_0001");
    let (status, body, _) = http(&server, TOKEN, "GET", &detail, "", None)?;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["fields"].as_array().ok_or("fields")?.len(),
        COLUMNS as usize
    );
    let (status, body, _) = http(&server, TOKEN, "GET", &dependents, "", None)?;
    assert_eq!(body["error"]["code"], "RESOURCE_LIMIT", "{status} {body}");
    let (status, body, _) = http(&server, TOKEN, "GET", &narrowed, "", None)?;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["dependents"].as_array().ok_or("dependents")?.len(), 1);

    // 第二个参数是末页请求地址，只有 `list_last` 用到。
    let operations: Vec<Operation> = vec![
        (
            "list_first",
            Box::new(|server, _| {
                http(
                    server,
                    TOKEN,
                    "GET",
                    "/v1/catalog/objects?limit=100",
                    "",
                    None,
                )
            }),
        ),
        (
            "list_last",
            Box::new(|server, target| http(server, TOKEN, "GET", target, "", None)),
        ),
        (
            "detail",
            Box::new(move |server, _| http(server, TOKEN, "GET", &detail, "", None)),
        ),
        (
            "dependents",
            Box::new(move |server, _| http(server, TOKEN, "GET", &narrowed, "", None)),
        ),
        (
            "admit_model",
            Box::new(|server, _| {
                let id = uuid::Uuid::new_v4();
                http(
                    server,
                    TOKEN,
                    "POST",
                    &format!("/v1/assets/queries/{id}"),
                    JSON,
                    Some(r#"{"model":"inventory_metrics","query_name":"regional"}"#),
                )
            }),
        ),
        (
            "admit_sql",
            Box::new(|server, _| {
                let id = uuid::Uuid::new_v4();
                http(
                    server,
                    TOKEN,
                    "POST",
                    &format!("/v1/assets/sql/{id}"),
                    JSON,
                    Some(
                        r#"{"sql":"SELECT region, MEASURE(stock) AS units FROM inventory_metrics GROUP BY region"}"#,
                    ),
                )
            }),
        ),
    ];
    let target_of = |name: &str, server: &Server| -> TestResult<String> {
        if name == "list_last" {
            last_page(server)
        } else {
            Ok(String::new())
        }
    };

    // 读操作预热连接池；读阶段不得向后端发任何连接。
    for (name, run) in &operations[..4] {
        let target = target_of(name, &server)?;
        for _ in 0..16 {
            let (status, body, _) = run(&server, &target)?;
            assert_eq!(status, 200, "{body}");
        }
    }
    assert_eq!(stub.count(), 0, "目录读取不应连接后端");

    // 结构性断言：列表的语句数与页长无关。
    let mut counts = Vec::new();
    for target in [
        "/v1/catalog/objects?limit=1".to_owned(),
        "/v1/catalog/objects?limit=100".to_owned(),
        last_page(&server)?,
    ] {
        let (status, body, _, statements) = measured(&journal, &fixture, || {
            http(&server, TOKEN, "GET", &target, "", None)
        })?;
        assert_eq!(status, 200, "{body}");
        counts.push(statements);
    }
    assert_eq!(
        counts[0], counts[1],
        "页长 1 与 100 的语句数不同：{counts:?}"
    );
    assert_eq!(counts[1], counts[2], "首页与末页的语句数不同：{counts:?}");
    println!(
        "scale list statements limit1={} limit100={} last={}",
        counts[0], counts[1], counts[2]
    );

    // 准入：后端桩立即断开，准入行仍应写入。
    let mut peak = memory(&server)?;
    for (name, run) in &operations {
        let target = target_of(name, &server)?;
        let mut samples = Vec::new();
        let mut statements = Vec::new();
        let mut status = 0;
        let mut code = Value::Null;
        for _ in 0..WARM {
            let (found, body, elapsed, count) =
                measured(&journal, &fixture, || run(&server, &target))?;
            status = found;
            if body["error"]["code"] != Value::Null {
                code = body["error"]["code"].clone();
            }
            samples.push(elapsed);
            statements.push(count);
        }
        peak = peak.max(memory(&server)?);
        statements.sort_unstable();
        println!(
            "scale {name} warm p50_ms={:.2} p95_ms={:.2} p99_ms={:.2} statements={}..{} status={status} code={code}",
            millis(&mut samples, 50),
            millis(&mut samples, 95),
            millis(&mut samples, 99),
            statements[0],
            statements[statements.len() - 1]
        );
        if name.starts_with("admit") {
            assert!(status >= 400, "{name} 不应成功：{code}");
            assert_eq!(
                fixture.query("SELECT count(*) FROM metric.query_state WHERE state <> 'failed'")?,
                "0",
                "{name} 留下了未结任务"
            );
        }
    }
    let admitted: i64 = fixture
        .query("SELECT count(*) FROM metric.admissions")?
        .parse()?;
    assert_eq!(admitted, 2 * WARM as i64, "每次准入都应留下准入行");
    println!(
        "scale backend connections after admissions={}",
        stub.count()
    );
    assert!(stub.count() > 0, "准入应连接后端桩");
    drop(server);

    // 冷样本：重启 PostgreSQL 并重启服务后的第一次请求。
    for (name, run) in &operations {
        let mut samples = Vec::new();
        for _ in 0..COLD {
            // 必须带 `-l`：否则数据库进程会继承 pg_ctl 的输出管道，`output()` 等不到管道关闭。
            let restart = Command::new("pg_ctl")
                .args(["-D", &fixture.cluster.0, "-l"])
                .arg(format!("{}/log", fixture.cluster.0))
                .args(["-m", "fast", "-w", "restart"])
                .output()?;
            assert!(restart.status.success(), "{restart:?}");
            let server = launch_file(&fixture, &path)?;
            let target = target_of(name, &server)?;
            let (_, _, elapsed) = run(&server, &target)?;
            samples.push(elapsed);
            peak = peak.max(memory(&server)?);
        }
        println!(
            "scale {name} cold p50_ms={:.2} p95_ms={:.2} p99_ms={:.2}",
            millis(&mut samples, 50),
            millis(&mut samples, 95),
            millis(&mut samples, 99)
        );
    }
    println!("scale peak_rss_kib={peak}");
    Ok(())
}
