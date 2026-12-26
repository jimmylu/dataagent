//! 061：Unity Catalog 实例的端到端验收。真实 `metric-server`、真实 PostgreSQL、CLI 全链路。

use std::collections::BTreeSet;

use super::store::{MARKER, Store, Unity, table, view};
use super::*;

const BEARER: &str = "Bearer uc-reader-token";
const METASTORE: &str = "f227aa1a-8ac8-4558-b359-5d9cfc8708f3";
const QUERY: &str = "SELECT id FROM lab.sales.orders";
const DEFINITION: &str = "version: 1.1\nsource: lab.sales.orders\ndimensions:\n  - name: region\n    expr: region\nmeasures:\n  - name: total\n    expr: SUM(amount)\n";
const ORDERS: [(&str, &str, bool); 3] = [
    ("id", "bigint", false),
    ("region", "string", true),
    ("amount", "decimal(12,3)", true),
];
const TOTALS: [(&str, &str, bool); 2] =
    [("region", "string", true), ("total", "decimal(22,3)", true)];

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
        QUERY,
        &source,
    ));
    store.put(view(
        ["lab", "sales", "mv_sales"],
        "METRIC_VIEW",
        "id-mv-sales",
        103,
        &TOTALS,
        DEFINITION,
        &source,
    ));
    store.put(view(
        ["lab", "sales", "v_peek"],
        "VIEW",
        "id-v-peek",
        104,
        &ORDERS[..1],
        "SELECT id FROM lab.sales.stock",
        &["lab.sales.stock"],
    ));
    store.browse.insert("lab.sales.v_peek".to_owned());
    // 不在映射表内的类型与范围外的 Schema。
    store.put(table(
        ["lab", "sales", "mat"],
        "MATERIALIZED_VIEW",
        "id-mat",
        105,
        &ORDERS[..1],
    ));
    store.put(table(
        ["lab", "sales", "stream"],
        "STREAMING_TABLE",
        "id-stream",
        106,
        &ORDERS[..1],
    ));
    store.put(table(
        ["lab", "private", "salaries"],
        "EXTERNAL",
        "id-salaries",
        107,
        &ORDERS[..1],
    ));
    store.authorization = Some(BEARER.to_owned());
    store
}

fn entry(endpoint: &str, id: &str, metastore: &str, alias: &str, scope: &Value) -> Value {
    json!({"workspace":"shop","endpoint":endpoint,"metastore":metastore,"generation":0,
        "instance":{"id":id,"kind":"unity","scope":scope,"identity_mode":"stable_id",
            "credential_ref":alias,"tls_roots":["corp-ca"],"allowed_hosts":["127.0.0.1"],
            "call_timeout":5,"max_retries":0}})
}

/// 以给定的 `(凭据环境变量, 值)` 启动受管服务。
fn started(
    fixture: &Fixture,
    providers: &Value,
    credentials: &[(String, String)],
) -> TestResult<Server> {
    let mut command = server_command();
    command
        .env_remove("METRIC_PROVIDERS_CONFIG_FILE")
        .env("METRIC_PROVIDERS_CONFIG", providers.to_string())
        .env(
            "METRIC_PROVIDER_ROOT_CORP_CA_FILE",
            "../metric-providers/tests/fixtures/test-root.pem",
        );
    for (name, value) in credentials {
        command.env(name, value);
    }
    start_with(
        command,
        Some(&fixture.config),
        Some((&fixture.managed, "temporary")),
    )
}

/// 在 `instance` 上启动一次同步并等到结束，返回作业摘要。
fn finished(server: &Server, instance: &str, key: &str) -> TestResult<Value> {
    let started = success(catalog(
        server,
        TOKEN,
        &["sync", "start", instance, "--key", key],
    )?)?;
    let run = started["run"]["id"].as_str().ok_or("run id")?.to_owned();
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let body = success(catalog(
            server,
            TOKEN,
            &["sync", "status", instance, "--run", &run],
        )?)?;
        if body["run"]["state"] != "running" {
            return Ok(body["run"].clone());
        }
        assert!(Instant::now() < deadline, "同步未在时限内结束：{body}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn completed(server: &Server, instance: &str, key: &str) -> TestResult<Value> {
    let run = finished(server, instance, key)?;
    assert_eq!(
        (&run["state"], &run["category"]),
        (&json!("completed"), &Value::Null),
        "{instance} {key}: {run}"
    );
    Ok(run)
}

/// 逐页读出实例的全部外部描述，返回实例状态与按名称排序的对象。
fn described(server: &Server, instance: &str) -> TestResult<(String, Vec<Value>)> {
    let mut objects = Vec::new();
    let mut after = 0;
    let mut snapshot: Option<i64> = None;
    loop {
        let after_text = after.to_string();
        let mut args = vec![
            "external",
            instance,
            "--limit",
            "100",
            "--after",
            &after_text,
        ];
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
                return Ok((state, objects));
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

fn pick<'a>(objects: &'a [Value], name: &str) -> TestResult<&'a Value> {
    Ok(objects
        .iter()
        .find(|item| item["name"] == name)
        .ok_or_else(|| format!("没有对象 {name}"))?)
}

/// 去掉引用号与观测时间后的对象，用于逐键比较。
fn shape(object: &Value) -> Value {
    assert!(
        object["ref"].is_i64() && object["observed_at"].is_string(),
        "{object}"
    );
    let mut shaped = object.clone();
    if let Some(entries) = shaped.as_object_mut() {
        entries.remove("ref");
        entries.remove("observed_at");
    }
    shaped
}

fn fields(columns: &[(&str, &str, bool)]) -> Value {
    columns
        .iter()
        .zip(1..)
        .map(|((name, text, nullable), position): (_, i32)| {
            json!({"name":name,"type":text,"nullable":nullable,"position":position})
        })
        .collect()
}

/// 建一个本地模型并授权发现，使本地入口有内容可比。
fn modelled(fixture: &mut Fixture) -> TestResult {
    let server = launch(fixture, None)?;
    success(call(
        &server.1,
        TOKEN,
        &["create", "--request", "-", "--key", "init"],
        &fixture.draft,
    )?)?;
    drop(server);
    let output = Command::new("psql")
        .args(["-X", "-At", "-h", &fixture.cluster.0, "-p"])
        .arg(fixture.port.to_string())
        .args(["-U", "postgres", "-d", "postgres", "-c"])
        .arg("SELECT object_id FROM metric.objects WHERE workspace='shop' ORDER BY local_name")
        .output()?;
    let grants: Vec<Value> = String::from_utf8(output.stdout)?
        .lines()
        .map(|id| json!({"id":id,"discover":true,"describe":true}))
        .collect();
    assert!(!grants.is_empty(), "本地对象未登记");
    fixture.config["identities"][0]["access"]["objects"] = json!(grants);
    Ok(())
}

/// 本地对象入口的输出；外部同步前后必须逐字节相同。
fn local(server: &Server) -> TestResult<(Value, Value)> {
    let models = success(call(&server.1, TOKEN, &["list"], &Value::Null)?)?;
    let views = success(
        metric()
            .args(["-c", "SHOW METRIC VIEWS", "--format", "json"])
            .env("METRIC_CATALOG_ADDR", &server.1)
            .env("METRIC_CATALOG_TOKEN", TOKEN)
            .output()?,
    )?;
    Ok((models, views))
}

#[test]
#[ignore = "requires temporary PostgreSQL"]
fn unity_entries() -> TestResult {
    let mut fixture = prepared()?;
    modelled(&mut fixture)?;
    let remote = Unity::start(world())?;
    let lake = super::remote()?;
    let sales = json!([["lab", "sales"]]);
    let mut config = providers(&lake, "lake", 0);
    let endpoint = remote.endpoint();
    if let Some(entries) = config["providers"].as_array_mut() {
        entries.push(entry(&endpoint, "uc", METASTORE, "uc-reader", &sales));
        entries.push(entry(
            &endpoint,
            "elsewhere",
            "another-metastore",
            "uc-reader",
            &sales,
        ));
    }
    let credentials = [
        (
            "METRIC_PROVIDER_CREDENTIAL_LAKE_READER".to_owned(),
            CREDENTIAL.to_owned(),
        ),
        (
            "METRIC_PROVIDER_CREDENTIAL_UC_READER".to_owned(),
            BEARER.to_owned(),
        ),
    ];

    // Unity Catalog 的凭据必须是 Bearer；配置无效时拒绝启动。
    let basic = [
        credentials[0].clone(),
        (credentials[1].0.clone(), CREDENTIAL.to_owned()),
    ];
    assert!(started(&fixture, &config, &basic).is_err());
    assert!(remote.calls().is_empty());

    let server = started(&fixture, &config, &credentials)?;
    let before = local(&server)?;
    println!("local entries: {before:?}");
    assert!(format!("{before:?}").contains("inventory_metrics"));
    let status = success(catalog(&server, TOKEN, &["sync", "status", "uc"])?)?;
    assert_eq!(
        (&status["state"], &status["generation"]),
        (&json!("never_synced"), &json!(1))
    );

    // 全量同步：三类对象各带稳定 ID 与版本；表没有定义与依赖两个键。
    let run = completed(&server, "uc", "first")?;
    assert_eq!(run["objects"], 5, "{run}");
    let (state, objects) = described(&server, "uc")?;
    assert_eq!(state, "fresh");
    assert_eq!(
        names(&objects),
        ["mv_sales", "orders", "stock", "v_orders", "v_peek"]
    );
    let path = json!(["lab", "sales"]);
    assert_eq!(
        shape(pick(&objects, "orders")?),
        json!({"namespace":path,"kind":"table","name":"orders","fields":fields(&ORDERS),
            "unknown":[],"id":"id-orders","version":"100"})
    );
    assert_eq!(
        shape(pick(&objects, "stock")?),
        json!({"namespace":path,"kind":"table","name":"stock","fields":fields(&ORDERS[..1]),
            "unknown":[],"id":"id-stock","version":"101"})
    );
    assert_eq!(
        shape(pick(&objects, "v_orders")?),
        json!({"namespace":path,"kind":"view","name":"v_orders","fields":fields(&ORDERS[..1]),
            "unknown":[],"id":"id-v-orders","version":"102","definition":QUERY,
            "dependencies":[["lab","sales","orders"]]})
    );
    assert_eq!(
        shape(pick(&objects, "mv_sales")?),
        json!({"namespace":path,"kind":"metric_view","name":"mv_sales","fields":fields(&TOTALS),
            "unknown":[],"id":"id-mv-sales","version":"103","definition":DEFINITION,
            "dependencies":[["lab","sales","orders"]]})
    );
    // 仅浏览的对象：字段可见，定义与依赖未知，带 `partial`。
    assert_eq!(
        shape(pick(&objects, "v_peek")?),
        json!({"namespace":path,"kind":"view","name":"v_peek","fields":fields(&ORDERS[..1]),
            "unknown":["definition","dependencies"],"id":"id-v-peek","version":"104",
            "partial":true})
    );
    // 远端只收到范围内的只读请求，列表带条数上限与仅浏览开关。
    let calls = remote.calls();
    assert!(calls.iter().all(|(method, _)| method == "GET"));
    assert!(calls.iter().all(|(_, target)| !target.contains("private")));
    assert!(calls.iter().any(|(_, target)| {
        target.ends_with(
            "/tables?catalog_name=lab&schema_name=sales&max_results=50&include_browse=true",
        )
    }));
    assert!(
        remote
            .accepts()
            .iter()
            .all(|accept| accept.as_deref() == Some("application/json"))
    );
    // 外部 Metric View 只在外部入口出现：本地模型列表与 SHOW METRIC VIEWS 不变。
    assert_eq!(local(&server)?, before);
    assert!(!format!("{before:?}").contains("mv_sales"));

    // 改名：稳定 ID 不变，引用号不变，名称与版本更新。
    let orders = pick(&objects, "orders")?["ref"].clone();
    let stock = pick(&objects, "stock")?["ref"].clone();
    remote.edit(|store| {
        store.remove("lab", "sales", "orders");
        store.put(table(
            ["lab", "sales", "orders_v2"],
            "EXTERNAL",
            "id-orders",
            200,
            &ORDERS,
        ));
        // 删表重建：同名但稳定 ID 不同。
        store.put(table(
            ["lab", "sales", "stock"],
            "MANAGED",
            "id-stock-2",
            201,
            &ORDERS[..2],
        ));
    });
    completed(&server, "uc", "renamed")?;
    let (_, objects) = described(&server, "uc")?;
    assert_eq!(
        names(&objects),
        ["mv_sales", "orders_v2", "stock", "v_orders", "v_peek"]
    );
    let renamed = pick(&objects, "orders_v2")?;
    assert_eq!(
        (&renamed["ref"], &renamed["version"]),
        (&orders, &json!("200"))
    );
    let rebuilt = pick(&objects, "stock")?;
    assert_ne!(rebuilt["ref"], stock, "重建的表是新的引用");
    assert_eq!(
        (&rebuilt["id"], &rebuilt["fields"]),
        (&json!("id-stock-2"), &fields(&ORDERS[..2]))
    );

    // 收回一张表的权限：该表不可见，其余保留。
    remote.edit(|store| store.denied.insert("lab.sales.v_orders".to_owned()));
    completed(&server, "uc", "revoked")?;
    let (state, objects) = described(&server, "uc")?;
    assert_eq!(state, "fresh");
    assert_eq!(
        names(&objects),
        ["mv_sales", "orders_v2", "stock", "v_peek"]
    );
    assert!(!format!("{objects:?}").contains(QUERY));

    // 带缺陷的对象只隔离自身；修复后的下一次同步恢复。
    let mut broken = table(
        ["lab", "sales", "broken"],
        "EXTERNAL",
        "id-broken",
        300,
        &ORDERS,
    );
    broken["columns"][1]["type_text"] = json!(7);
    remote.edit(|store| store.put(broken));
    completed(&server, "uc", "defect")?;
    let (state, objects) = described(&server, "uc")?;
    assert_eq!(state, "fresh");
    assert_eq!(
        names(&objects),
        ["mv_sales", "orders_v2", "stock", "v_peek"]
    );
    remote.edit(|store| {
        store.put(table(
            ["lab", "sales", "broken"],
            "EXTERNAL",
            "id-broken",
            301,
            &ORDERS,
        ));
    });
    completed(&server, "uc", "repaired")?;
    let (_, objects) = described(&server, "uc")?;
    assert_eq!(
        names(&objects),
        ["broken", "mv_sales", "orders_v2", "stock", "v_peek"]
    );
    assert_eq!(pick(&objects, "broken")?["fields"], fields(&ORDERS));

    // 完全可见降为仅浏览：先进入复核而不可见，下一次全量内容相同才以部分可见出现。
    remote.edit(|store| store.browse.insert("lab.sales.mv_sales".to_owned()));
    completed(&server, "uc", "narrowed")?;
    let (_, objects) = described(&server, "uc")?;
    assert_eq!(names(&objects), ["broken", "orders_v2", "stock", "v_peek"]);
    completed(&server, "uc", "confirmed")?;
    let (_, objects) = described(&server, "uc")?;
    assert_eq!(
        names(&objects),
        ["broken", "mv_sales", "orders_v2", "stock", "v_peek"]
    );
    assert_eq!(
        shape(pick(&objects, "mv_sales")?),
        json!({"namespace":path,"kind":"metric_view","name":"mv_sales","fields":fields(&TOTALS),
            "unknown":["definition","dependencies"],"id":"id-mv-sales","version":"103",
            "partial":true})
    );
    assert!(!format!("{objects:?}").contains("SUM(amount)"));

    // 元存储 ID 与配置不符：同步以 unsupported 失败，不影响另外两个实例。
    let run = finished(&server, "elsewhere", "first")?;
    assert_eq!(
        (&run["state"], &run["category"]),
        (&json!("failed"), &json!("unsupported")),
        "{run}"
    );
    let (state, objects) = described(&server, "elsewhere")?;
    assert_eq!((state.as_str(), objects.len()), ("untrusted", 0));

    // Gravitino 实例并存：对象的键集合与 060 相同。
    completed(&server, "lake", "first")?;
    let (state, tables) = described(&server, "lake")?;
    assert_eq!(state, "fresh");
    assert_eq!(names(&tables), TABLES);
    let keys: BTreeSet<&str> = tables
        .iter()
        .filter_map(Value::as_object)
        .flat_map(|entries| entries.keys().map(String::as_str))
        .collect();
    assert_eq!(
        keys.into_iter().collect::<Vec<_>>(),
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
    assert_eq!(described(&server, "uc")?.1.len(), 5);

    // 远端拒绝凭据：实例不可信，外部描述不再给出；审计不带远端正文与对象名。
    remote.edit(|store| store.authorization = Some("Bearer rotated".to_owned()));
    let run = finished(&server, "uc", "rejected")?;
    assert_eq!(
        (&run["state"], &run["category"]),
        (&json!("failed"), &json!("auth")),
        "{run}"
    );
    let status = success(catalog(&server, TOKEN, &["sync", "status", "uc"])?)?;
    assert_eq!(
        (&status["state"], &status["failures"]["auth"]),
        (&json!("untrusted"), &json!(1))
    );
    let (state, objects) = described(&server, "uc")?;
    assert_eq!((state.as_str(), objects.len()), ("untrusted", 0));
    let events = success(catalog(&server, TOKEN, &["sync", "events", "uc"])?)?;
    let text = events.to_string();
    assert!(
        events["events"]
            .as_array()
            .is_some_and(|listed| listed.len() >= 2)
    );
    assert!(!text.contains(MARKER) && !text.contains("orders") && !text.contains("rotated"));
    let (state, tables) = described(&server, "lake")?;
    assert_eq!((state.as_str(), tables.len()), ("fresh", 5));
    assert_eq!(local(&server)?, before);
    Ok(())
}

const UNITY_IMAGE: &str = "unitycatalog/unitycatalog:v0.8.0";
const UNITY_DIGEST: &str =
    "sha256:204992385962d650fc452e109a545cb16a83968dde5085b4b717661040957831";
const DATA: &str = "api/2.1/unity-catalog";
const CONTROL: &str = "api/1.0/unity-control";
/// 实测的 0.8.0 类型文本，建表给什么读回什么。
const TYPES: [(&str, &str, bool); 17] = [
    ("k", "bigint", false),
    ("c_bool", "boolean", true),
    ("c_tiny", "tinyint", true),
    ("c_small", "smallint", true),
    ("c_int", "int", true),
    ("c_float", "float", true),
    ("c_double", "double", true),
    ("c_dec", "decimal(38,10)", false),
    ("c_date", "date", true),
    ("c_ts", "timestamp", true),
    ("c_ntz", "timestamp_ntz", true),
    ("c_bin", "binary", true),
    ("c_array", "array<int>", true),
    ("c_map", "map<string,int>", true),
    ("c_struct", "struct<a:int,b:string>", true),
    ("c_var", "variant", true),
    ("Sel ect", "string", true),
];

/// 类型文本对应的 Delta 类型 JSON；建表接口要求 `type_json` 用这种写法。
fn delta(text: &str) -> Value {
    match text {
        "bigint" => json!("long"),
        "tinyint" => json!("byte"),
        "smallint" => json!("short"),
        "int" => json!("integer"),
        "array<int>" => json!({"type":"array","elementType":"integer","containsNull":true}),
        "map<string,int>" => {
            json!({"type":"map","keyType":"string","valueType":"integer","valueContainsNull":true})
        }
        "struct<a:int,b:string>" => json!({"type":"struct","fields":[
            {"name":"a","type":"integer","nullable":true,"metadata":{}},
            {"name":"b","type":"string","nullable":true,"metadata":{}}]}),
        other => json!(other),
    }
}

/// 无填充的 URL 安全 Base64，只用来拼测试令牌。
fn base64url(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let word = chunk.iter().enumerate().fold(0u32, |word, (at, byte)| {
            word | u32::from(*byte) << (16 - 8 * at)
        });
        for at in 0..=chunk.len() {
            text.push(char::from(TABLE[(word >> (18 - 6 * at) & 63) as usize]));
        }
    }
    text
}

/// 用服务端的签名私钥给测试用户签一个访问令牌；`lifetime` 为负即已过期。
fn minted(key: &str, subject: &str, lifetime: i64) -> TestResult<String> {
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs(),
    )?;
    let issued = now.min(now + lifetime) - 60;
    let claims = json!({"sub":subject,"iss":"internal","iat":issued,
        "jti":Uuid::new_v4().to_string(),"type":"ACCESS","exp":now + lifetime});
    let signed = format!(
        "{}.{}",
        base64url(br#"{"alg":"RS512","typ":"JWT"}"#),
        base64url(claims.to_string().as_bytes())
    );
    let mut child = Command::new("openssl")
        .args(["dgst", "-sha512", "-keyform", "DER", "-sign", key])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("openssl stdin")?
        .write_all(signed.as_bytes())?;
    let output = child.wait_with_output()?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(format!("Bearer {signed}.{}", base64url(&output.stdout)))
}

/// 以管理员令牌直接调用 Unity Catalog，只用于搭建与改动被测环境。
fn remote_call(
    port: u16,
    credential: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> TestResult<(u16, Value)> {
    let url = format!("http://127.0.0.1:{port}/{path}");
    let mut command = Command::new("curl");
    command
        .args(["-s", "-m", "60", "-X", method, "-H"])
        .arg(format!("Authorization: {credential}"));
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

struct Remote {
    port: u16,
    admin: String,
}

impl Remote {
    fn send(&self, status: u16, method: &str, path: &str, body: &Value) -> TestResult<Value> {
        let (found, reply) = remote_call(self.port, &self.admin, method, path, Some(body))?;
        assert_eq!(found, status, "{method} {path}: {reply}");
        Ok(reply)
    }

    fn user(&self, name: &str) -> TestResult {
        let body = json!({"displayName":name,
            "emails":[{"value":format!("{name}@lab.test"),"primary":true}]});
        self.send(201, "POST", &format!("{CONTROL}/scim2/Users"), &body)?;
        Ok(())
    }

    fn grant(&self, target: &str, name: &str, add: &[&str], remove: &[&str]) -> TestResult {
        let body = json!({"changes":[{"principal":format!("{name}@lab.test"),
            "add":add,"remove":remove}]});
        self.send(200, "PATCH", &format!("{DATA}/permissions/{target}"), &body)?;
        Ok(())
    }

    /// 建表或视图；`definition` 为定义原文与依赖的表全名。
    fn create(
        &self,
        schema: &str,
        name: &str,
        kind: &str,
        columns: &[(&str, &str, bool)],
        definition: Option<(&str, &str)>,
    ) -> TestResult<Value> {
        let columns: Vec<Value> = columns
            .iter()
            .zip(0..)
            .map(|((name, text, nullable), position): (_, i32)| {
                let type_name = match text.split(['(', '<']).next().unwrap_or_default() {
                    "bigint" => "LONG".to_owned(),
                    "tinyint" => "BYTE".to_owned(),
                    "smallint" => "SHORT".to_owned(),
                    other => other.to_ascii_uppercase(),
                };
                json!({"name":name,"type_text":text,"type_name":type_name,
                    "type_json":json!({"name":name,"type":delta(text),"nullable":nullable,
                        "metadata":{}}).to_string(),
                    "position":position,"nullable":nullable})
            })
            .collect();
        let mut body = json!({"name":name,"catalog_name":"lab","schema_name":schema,
            "table_type":kind,"columns":columns});
        match definition {
            Some((text, source)) => {
                body["view_definition"] = json!(text);
                body["view_dependencies"] =
                    json!({"dependencies":[{"table":{"table_full_name":source}}]});
            }
            None => {
                body["data_source_format"] = json!("DELTA");
                body["storage_location"] = json!(format!("file:///tmp/lab/{schema}/{name}"));
            }
        }
        self.send(200, "POST", &format!("{DATA}/tables"), &body)
    }
}

#[test]
#[ignore = "requires Docker images and temporary PostgreSQL"]
fn unity_live() -> TestResult {
    let fixture = prepared()?;
    let digests = docker(&[
        "image",
        "inspect",
        "--format",
        "{{json .RepoDigests}}",
        UNITY_IMAGE,
    ])?;
    assert!(digests.contains(UNITY_DIGEST), "{digests}");
    let mut lab = Lab::new()?;
    let port = lab.run(
        UNITY_IMAGE,
        "8080",
        &[
            "-e",
            "UC_SERVER_AUTHORIZATION=enable",
            "-e",
            "UC_SERVER_ALLOWED_ISSUERS=http://issuer.invalid",
            "-e",
            "UC_SERVER_AUDIENCES=*",
        ],
    )?;
    let container = lab.containers[0].clone();
    let deadline = Instant::now() + Duration::from_secs(180);
    let remote = loop {
        if let Ok(token) = docker(&["exec", &container, "bin/uc-admin-token"])
            && !token.is_empty()
        {
            let admin = format!("Bearer {token}");
            let summary = format!("{DATA}/metastore_summary");
            if let Ok((200, _)) = remote_call(port, &admin, "GET", &summary, None) {
                break Remote { port, admin };
            }
        }
        assert!(
            Instant::now() < deadline,
            "Unity Catalog readiness deadline exceeded"
        );
        std::thread::sleep(Duration::from_secs(2));
    };
    let (_, summary) = remote_call(
        port,
        &remote.admin,
        "GET",
        &format!("{DATA}/metastore_summary"),
        None,
    )?;
    let metastore = summary["metastore_id"]
        .as_str()
        .ok_or("metastore id")?
        .to_owned();
    println!("unity catalog image={UNITY_IMAGE} digest={UNITY_DIGEST} metastore={metastore}");
    let key = format!("{}/unity-signing-key.der", fixture.cluster.0);
    docker(&[
        "cp",
        &format!("{container}:/home/unitycatalog/etc/conf/private_key.der"),
        &key,
    ])?;

    // 搭建：一个目录、两个 Schema、四类身份；`big` 里 120 张表用于分页。
    for name in ["meta", "reader", "browser", "idle"] {
        remote.user(name)?;
    }
    remote.send(
        200,
        "POST",
        &format!("{DATA}/catalogs"),
        &json!({"name":"lab"}),
    )?;
    for schema in ["sales", "big"] {
        let body = json!({"name":schema,"catalog_name":"lab"});
        remote.send(200, "POST", &format!("{DATA}/schemas"), &body)?;
    }
    let first = remote.create("sales", "orders", "EXTERNAL", &ORDERS, None)?;
    remote.create("sales", "types", "EXTERNAL", &TYPES, None)?;
    remote.create(
        "sales",
        "v_orders",
        "VIEW",
        &ORDERS[..1],
        Some((QUERY, "lab.sales.orders")),
    )?;
    remote.create(
        "sales",
        "mv_sales",
        "METRIC_VIEW",
        &TOTALS,
        Some((DEFINITION, "lab.sales.orders")),
    )?;
    let many: Vec<String> = (0..120).map(|index| format!("t{index:03}")).collect();
    for name in &many {
        remote.create("big", name, "EXTERNAL", &ORDERS[..1], None)?;
    }
    for name in ["meta", "reader"] {
        remote.grant("catalog/lab", name, &["USE CATALOG"], &[])?;
        remote.grant("schema/lab.sales", name, &["USE SCHEMA"], &[])?;
    }
    remote.grant("schema/lab.sales", "meta", &["READ METADATA"], &[])?;
    for table in ["orders", "mv_sales"] {
        remote.grant(
            &format!("table/lab.sales.{table}"),
            "reader",
            &["SELECT"],
            &[],
        )?;
    }
    remote.grant("catalog/lab", "browser", &["BROWSE"], &[])?;

    // 一份配置里每个身份一个实例；凭据别名各不相同。
    let endpoint = format!("http://127.0.0.1:{port}");
    let whole = json!([["lab"]]);
    let sales = json!([["lab", "sales"]]);
    let mut entries = Vec::new();
    let mut credentials = Vec::new();
    for (id, scope, credential) in [
        ("admin", &whole, remote.admin.clone()),
        ("meta", &sales, minted(&key, "meta@lab.test", 3600)?),
        ("reader", &whole, minted(&key, "reader@lab.test", 3600)?),
        ("browser", &sales, minted(&key, "browser@lab.test", 3600)?),
        ("idle", &sales, minted(&key, "idle@lab.test", 3600)?),
        ("ghost", &sales, minted(&key, "ghost@lab.test", 3600)?),
        ("expired", &sales, minted(&key, "meta@lab.test", -3600)?),
    ] {
        let alias = format!("uc-{id}");
        entries.push(entry(&endpoint, id, &metastore, &alias, scope));
        credentials.push((
            metric_providers::config::credential_variable(&alias),
            credential,
        ));
    }
    let server = started(&fixture, &json!({"providers":entries}), &credentials)?;

    // 管理员全量：类型、字段、定义原文与建表时给出的逐项相等；120 张表按页读全。
    let run = completed(&server, "admin", "first")?;
    println!("admin run: {run}");
    assert_eq!(run["objects"], 124, "{run}");
    assert!(
        run["pages"].as_i64().is_some_and(|pages| pages >= 5),
        "{run}"
    );
    let (state, objects) = described(&server, "admin")?;
    assert_eq!(state, "fresh");
    let mut expected: Vec<&str> = vec!["mv_sales", "orders", "types", "v_orders"];
    expected.extend(many.iter().map(String::as_str));
    expected.sort_unstable();
    assert_eq!(names(&objects), expected);
    let path = json!(["lab", "sales"]);
    let orders = pick(&objects, "orders")?;
    assert_eq!(
        (
            &orders["namespace"],
            &orders["kind"],
            &orders["fields"],
            &orders["unknown"]
        ),
        (&path, &json!("table"), &fields(&ORDERS), &json!([]))
    );
    assert_eq!(orders["id"], first["table_id"]);
    assert_eq!(
        orders["version"].as_str().map(str::to_owned),
        first["updated_at"].as_u64().map(|at| at.to_string())
    );
    assert!(orders.get("definition").is_none() && orders.get("partial").is_none());
    assert_eq!(pick(&objects, "types")?["fields"], fields(&TYPES));
    let view = pick(&objects, "v_orders")?;
    assert_eq!(
        (
            &view["kind"],
            &view["definition"],
            &view["dependencies"],
            &view["unknown"]
        ),
        (
            &json!("view"),
            &json!(QUERY),
            &json!([["lab", "sales", "orders"]]),
            &json!([])
        )
    );
    let measured = pick(&objects, "mv_sales")?;
    assert_eq!(
        (
            &measured["kind"],
            &measured["definition"],
            &measured["fields"]
        ),
        (&json!("metric_view"), &json!(DEFINITION), &fields(&TOTALS))
    );
    assert_eq!(
        measured["dependencies"],
        json!([["lab", "sales", "orders"]])
    );

    // READ METADATA：完整描述，与管理员看到的内容相同。
    completed(&server, "meta", "first")?;
    let (_, seen) = described(&server, "meta")?;
    assert_eq!(names(&seen), ["mv_sales", "orders", "types", "v_orders"]);
    for object in &seen {
        let name = object["name"].as_str().ok_or("name")?;
        assert_eq!(shape(object), shape(pick(&objects, name)?), "{name}");
    }

    // SELECT：只看到被授权的两个对象，描述完整。
    completed(&server, "reader", "first")?;
    let (_, seen) = described(&server, "reader")?;
    assert_eq!(names(&seen), ["mv_sales", "orders"]);
    assert_eq!(shape(pick(&seen, "mv_sales")?), shape(measured));

    // BROWSE：看到全部对象与字段，但定义与依赖未知。
    completed(&server, "browser", "first")?;
    let (state, seen) = described(&server, "browser")?;
    assert_eq!(state, "fresh");
    assert_eq!(names(&seen), ["mv_sales", "orders", "types", "v_orders"]);
    for object in &seen {
        assert_eq!(
            (&object["partial"], &object["unknown"]),
            (&json!(true), &json!(["definition", "dependencies"])),
            "{object}"
        );
        assert!(object.get("definition").is_none() && object.get("dependencies").is_none());
    }
    assert_eq!(pick(&seen, "types")?["fields"], fields(&TYPES));
    assert_eq!(pick(&seen, "mv_sales")?["id"], measured["id"]);

    // 撤销一张表的授权后再同步：该表不可见。
    remote.grant("table/lab.sales.mv_sales", "reader", &[], &["SELECT"])?;
    completed(&server, "reader", "revoked")?;
    assert_eq!(names(&described(&server, "reader")?.1), ["orders"]);

    // 删表重建：稳定 ID 改变，旧引用不可见，新引用出现。
    let (status, _) = remote_call(
        port,
        &remote.admin,
        "DELETE",
        &format!("{DATA}/tables/lab.sales.orders"),
        None,
    )?;
    assert_eq!(status, 200);
    let second = remote.create("sales", "orders", "EXTERNAL", &ORDERS[..2], None)?;
    assert_ne!(first["table_id"], second["table_id"]);
    completed(&server, "admin", "rebuilt")?;
    let (_, objects) = described(&server, "admin")?;
    assert_eq!(names(&objects), expected);
    let rebuilt = pick(&objects, "orders")?;
    assert_ne!(rebuilt["ref"], orders["ref"]);
    assert_eq!(
        (&rebuilt["id"], &rebuilt["fields"]),
        (&second["table_id"], &fields(&ORDERS[..2]))
    );

    // 没有任何授权、未登记、令牌过期：都在协商位置阻断，实例不可信。
    for (instance, category) in [
        ("idle", "permission_denied"),
        ("ghost", "permission_denied"),
        ("expired", "auth"),
    ] {
        let run = finished(&server, instance, "first")?;
        println!("run as {instance}: {run}");
        assert_eq!(
            (&run["state"], &run["category"]),
            (&json!("failed"), &json!(category)),
            "{instance}"
        );
        let (state, seen) = described(&server, instance)?;
        assert_eq!((state.as_str(), seen.len()), ("untrusted", 0), "{instance}");
    }

    // 服务不可达：作业失败，实例仍可信，上次索引保留。
    docker(&["pause", &container])?;
    let run = finished(&server, "admin", "paused");
    docker(&["unpause", &container])?;
    let run = run?;
    println!("run with Unity Catalog paused: {run}");
    assert_eq!(run["state"], "failed");
    assert!(
        matches!(run["category"].as_str(), Some("transient" | "timeout")),
        "{run}"
    );
    let (state, objects) = described(&server, "admin")?;
    assert_eq!(state, "stale");
    assert_eq!(names(&objects), expected);
    Ok(())
}
