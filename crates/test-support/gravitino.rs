//! 脚本化的 Gravitino 2.0 只读接口。应答形状取自 2.0.0 实测（见 060 证据），
//! 内存模型可在测试中途修改；按原始请求目标覆盖应答用于注入故障。
//! 需要同级模块 `http`（`test-support/http.rs`）。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};

use super::http::{Reply, Request, Server};

pub struct Catalog {
    pub kind: String,
    pub provider: String,
    pub in_use: bool,
    /// Schema 名到（表名到列 JSON 数组）。
    pub schemas: BTreeMap<String, BTreeMap<String, Value>>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            kind: "relational".to_owned(),
            provider: "jdbc-doris".to_owned(),
            in_use: true,
            schemas: BTreeMap::new(),
        }
    }
}

pub struct Lake {
    pub version: String,
    pub metalake: String,
    pub in_use: bool,
    pub catalogs: BTreeMap<String, Catalog>,
    /// 原始请求目标到（状态码, 正文）；命中时不看模型。
    pub overrides: BTreeMap<String, (u16, String)>,
    /// 设置后，`Authorization` 不等于它的请求得到 401（版本接口除外）。
    pub authorization: Option<String>,
}

impl Lake {
    pub fn new(metalake: &str) -> Self {
        Self {
            version: "2.0.0".to_owned(),
            metalake: metalake.to_owned(),
            in_use: true,
            catalogs: BTreeMap::new(),
            overrides: BTreeMap::new(),
            authorization: None,
        }
    }

    /// 登记一张表，沿途建出目录与 Schema。`columns` 为 `(名称, 类型 JSON)`，均可空。
    pub fn table(&mut self, catalog: &str, schema: &str, table: &str, columns: &[(&str, Value)]) {
        let columns: Vec<Value> = columns
            .iter()
            .map(|(name, kind)| json!({"name":name,"type":kind,"nullable":true,"autoIncrement":false}))
            .collect();
        self.raw(catalog, schema, table, Value::Array(columns));
    }

    /// 同 [`Lake::table`]，列数组原样给出。
    pub fn raw(&mut self, catalog: &str, schema: &str, table: &str, columns: Value) {
        self.catalogs
            .entry(catalog.to_owned())
            .or_default()
            .schemas
            .entry(schema.to_owned())
            .or_default()
            .insert(table.to_owned(), columns);
    }

    pub fn schema(&mut self, catalog: &str, schema: &str) {
        self.catalogs
            .entry(catalog.to_owned())
            .or_default()
            .schemas
            .entry(schema.to_owned())
            .or_default();
    }

    pub fn fail(&mut self, target: &str, status: u16) {
        self.overrides
            .insert(target.to_owned(), (status, failure(status).to_string()));
    }

    pub fn reply(&mut self, target: &str, body: &Value) {
        self.overrides
            .insert(target.to_owned(), (200, body.to_string()));
    }
}

/// 2.0.0 的错误体带内部堆栈；标记用于核对它不外泄。
pub const MARKER: &str = "leak-9b2e";

pub fn failure(status: u16) -> Value {
    let (code, kind) = match status {
        401 => (1011, "UnauthorizedException"),
        403 => (1008, "ForbiddenException"),
        404 => (1003, "NotFoundException"),
        501 => (1006, "UnsupportedOperationException"),
        _ => (1002, "RuntimeException"),
    };
    json!({"code":code,"type":kind,"message":MARKER,"stack":[format!("org.apache.gravitino {MARKER}")]})
}

fn decode(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn identifiers<'a>(namespace: &[&str], names: impl Iterator<Item = &'a String>) -> Value {
    let items: Vec<Value> = names
        .map(|name| json!({"namespace":namespace,"name":name}))
        .collect();
    json!({"code":0,"identifiers":items})
}

fn answer(lake: &Lake, request: &Request) -> Reply {
    if let Some((status, body)) = lake.overrides.get(&request.target) {
        return Reply::new(*status, body.clone()).header("Content-Type", "application/json");
    }
    let missing = || Reply::json(404, &failure(404));
    let Some(segments) = request
        .target
        .strip_prefix('/')
        .map(|path| path.split('/').map(decode).collect::<Option<Vec<_>>>())
    else {
        return missing();
    };
    let Some(segments) = segments else {
        return Reply::json(400, &failure(400));
    };
    let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
    if segments == ["api", "version"] {
        return Reply::json(
            200,
            &json!({"code":0,"version":{"version":lake.version,
                "compileDate":"2026-11-02T08:00:00Z","gitCommit":"8c686b88"}}),
        );
    }
    if lake
        .authorization
        .as_deref()
        .is_some_and(|expected| request.header("authorization") != Some(expected))
    {
        return Reply::json(401, &failure(401));
    }
    let flag = |on: bool| if on { "true" } else { "false" };
    let ["api", "metalakes", metalake, rest @ ..] = segments.as_slice() else {
        return missing();
    };
    if *metalake != lake.metalake {
        return missing();
    }
    let ["catalogs", name, rest @ ..] = rest else {
        return if rest.is_empty() {
            Reply::json(
                200,
                &json!({"code":0,"metalake":{"name":metalake,"comment":"",
                    "properties":{"in-use":flag(lake.in_use)},"audit":{}}}),
            )
        } else {
            missing()
        };
    };
    let Some(catalog) = lake.catalogs.get(*name) else {
        return missing();
    };
    let body = match rest {
        [] => json!({"code":0,"catalog":{"name":name,"type":catalog.kind,
            "provider":catalog.provider,"comment":"",
            "properties":{"in-use":flag(catalog.in_use),"jdbc-url":"jdbc:mysql://doris:9030",
                "jdbc-user":"root"},"audit":{}}}),
        ["schemas"] => identifiers(&[metalake, name], catalog.schemas.keys()),
        ["schemas", schema, "tables"] => match catalog.schemas.get(*schema) {
            Some(tables) => identifiers(&[metalake, name, schema], tables.keys()),
            None => return missing(),
        },
        ["schemas", schema, "tables", table] => {
            match catalog
                .schemas
                .get(*schema)
                .and_then(|tables| tables.get(*table))
            {
                Some(columns) => json!({"code":0,"table":{"name":table,"comment":"",
                    "columns":columns,"properties":{},"audit":{},
                    "distribution":{"strategy":"hash","number":1,"funcArgs":[]},
                    "sortOrders":[],"partitioning":[],"indexes":[]}}),
                None => return missing(),
            }
        }
        _ => return missing(),
    };
    Reply::json(200, &body)
}

pub struct Gravitino {
    server: Server,
    lake: Arc<Mutex<Lake>>,
}

fn lock(lake: &Mutex<Lake>) -> MutexGuard<'_, Lake> {
    lake.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Gravitino {
    pub fn start(lake: Lake) -> std::io::Result<Self> {
        let lake = Arc::new(Mutex::new(lake));
        let shared = lake.clone();
        let server = Server::start(move |request| answer(&lock(&shared), request))?;
        Ok(Self { server, lake })
    }

    pub fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}", self.server.port())
    }

    pub fn edit<T>(&self, change: impl FnOnce(&mut Lake) -> T) -> T {
        change(&mut lock(&self.lake))
    }

    /// 到目前为止收到的 `(方法, 原始目标)`。
    pub fn calls(&self) -> Vec<(String, String)> {
        self.server
            .requests()
            .into_iter()
            .map(|request| (request.method, request.target))
            .collect()
    }

    pub fn clear(&self) {
        self.server.clear();
    }
}
