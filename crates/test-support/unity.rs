//! 脚本化的 Unity Catalog 只读接口。应答形状、键集分页与授权表现取自开源 0.8.0 实测
//! （见 061 证据）；内存模型可在测试中途修改；按原始请求目标覆盖应答用于注入故障。
//! 需要同级模块 `http`（`test-support/http.rs`）。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};

use super::http::{Reply, Request, Server};

pub const BASE: &str = "/api/2.1/unity-catalog";
/// 错误体里的标记，用于核对远端正文不外泄。
pub const MARKER: &str = "leak-41d7";
/// 仅浏览时服务端不返回的键。
const HIDDEN: [&str; 6] = [
    "view_definition",
    "view_dependencies",
    "storage_location",
    "properties",
    "data_source_format",
    "comment",
];

pub struct Store {
    pub metastore: String,
    /// 目录名到（Schema 名到（表名到表描述））。
    pub catalogs: BTreeMap<String, BTreeMap<String, BTreeMap<String, Value>>>,
    /// 原始请求目标（含查询串）到（状态码, 正文）；命中时不看模型。
    pub overrides: BTreeMap<String, (u16, String)>,
    /// 设置后，`Authorization` 不等于它的请求得到 401。
    pub authorization: Option<String>,
    /// 全名在内的表：列表中被过滤，详情 403。
    pub denied: BTreeSet<String>,
    /// 全名在内的表：只在 `include_browse=true` 时可见，且不带定义等键。
    pub browse: BTreeSet<String>,
    /// 仅浏览的目录：描述只在 `include_browse=true` 时可读（否则 403），且带 `browse_only: true`。
    pub browsed: BTreeSet<String>,
    /// 服务端的单页上限。
    pub limit: usize,
}

/// 一张表的描述，键与 0.8.0 的应答一致。`columns` 为 `(名称, 类型文本, 可空)`。
pub fn table(
    path: [&str; 3],
    kind: &str,
    id: &str,
    updated: u64,
    columns: &[(&str, &str, bool)],
) -> Value {
    let [catalog, schema, name] = path;
    let columns: Vec<Value> = columns
        .iter()
        .zip(0u32..)
        .map(|((name, text, nullable), position)| {
            json!({"name":name,"type_text":text,
                "type_json":json!({"name":name,"type":text,"nullable":nullable,"metadata":{}})
                    .to_string(),
                "type_name":text.to_ascii_uppercase(),"type_precision":null,"type_scale":null,
                "type_interval_type":null,"position":position,"comment":null,
                "nullable":nullable,"partition_index":null})
        })
        .collect();
    let stored = matches!(kind, "EXTERNAL" | "MANAGED");
    json!({"browse_only":null,"name":name,"catalog_name":catalog,"schema_name":schema,
        "table_type":kind,"data_source_format":stored.then_some("DELTA"),"columns":columns,
        "storage_location":stored.then(|| format!("file:///tmp/{catalog}/{schema}/{name}")),
        "comment":null,"properties":{},"owner":"admin","created_at":updated,
        "created_by":"admin","updated_at":updated,"updated_by":"admin","table_id":id,
        "view_definition":null,"view_dependencies":null})
}

/// 同 [`table`]，带定义原文与依赖的表全名。
pub fn view(
    path: [&str; 3],
    kind: &str,
    id: &str,
    updated: u64,
    columns: &[(&str, &str, bool)],
    definition: &str,
    sources: &[&str],
) -> Value {
    let mut described = table(path, kind, id, updated, columns);
    let sources: Vec<Value> = sources
        .iter()
        .map(|full| json!({"table":{"table_full_name":full},"function":null}))
        .collect();
    described["view_definition"] = json!(definition);
    described["view_dependencies"] = json!({"dependencies":sources});
    described
}

impl Store {
    pub fn new(metastore: &str) -> Self {
        Self {
            metastore: metastore.to_owned(),
            catalogs: BTreeMap::new(),
            overrides: BTreeMap::new(),
            authorization: None,
            denied: BTreeSet::new(),
            browse: BTreeSet::new(),
            browsed: BTreeSet::new(),
            limit: 100,
        }
    }

    pub fn schema(&mut self, catalog: &str, schema: &str) {
        self.catalogs
            .entry(catalog.to_owned())
            .or_default()
            .entry(schema.to_owned())
            .or_default();
    }

    /// 登记一张表，位置取自描述里的目录、Schema 与名称；沿途建出目录与 Schema。
    pub fn put(&mut self, described: Value) {
        let part = |key: &str| described[key].as_str().unwrap_or_default().to_owned();
        self.catalogs
            .entry(part("catalog_name"))
            .or_default()
            .entry(part("schema_name"))
            .or_default()
            .insert(part("name"), described);
    }

    pub fn remove(&mut self, catalog: &str, schema: &str, name: &str) {
        if let Some(tables) = self
            .catalogs
            .get_mut(catalog)
            .and_then(|schemas| schemas.get_mut(schema))
        {
            tables.remove(name);
        }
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

pub fn failure(status: u16) -> Value {
    let code = match status {
        400 => "INVALID_ARGUMENT",
        401 => "UNAUTHENTICATED",
        403 => "PERMISSION_DENIED",
        404 => "NOT_FOUND",
        _ => "INTERNAL",
    };
    json!({"error_code":code,"details":[{"reason":code,"metadata":{},
        "@type":"google.rpc.ErrorInfo"}],"message":MARKER})
}

fn decode(text: &str, form: bool) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'%' => {
                let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                at += 3;
            }
            b'+' if form => {
                out.push(b' ');
                at += 1;
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// 按名称升序取严格大于令牌的一页；还有剩余时令牌是本页最后一个名称。
fn paged(
    mut items: Vec<(String, Value)>,
    query: &BTreeMap<String, String>,
    limit: usize,
) -> Option<(Vec<Value>, Value)> {
    let size = match query.get("max_results") {
        None => limit,
        Some(text) => match text.parse::<i64>().ok()? {
            0 => limit,
            size if size < 0 => return None,
            size => usize::try_from(size).ok()?.min(limit),
        },
    };
    let token = query.get("page_token").map_or("", String::as_str);
    items.retain(|(name, _)| token.is_empty() || name.as_str() > token);
    let more = items.len() > size;
    items.truncate(size);
    let next = match (more, items.last()) {
        (true, Some((name, _))) => json!(name),
        _ => Value::Null,
    };
    Some((items.into_iter().map(|(_, item)| item).collect(), next))
}

fn browsed(mut described: Value) -> Value {
    if let Some(entries) = described.as_object_mut() {
        for key in HIDDEN {
            entries.remove(key);
        }
        entries.insert("browse_only".to_owned(), json!(true));
    }
    described
}

fn answer(store: &Store, request: &Request) -> Reply {
    if let Some((status, body)) = store.overrides.get(&request.target) {
        return Reply::new(*status, body.clone()).header("Content-Type", "application/json");
    }
    if request.method != "GET" {
        return Reply::json(500, &failure(500));
    }
    if store
        .authorization
        .as_deref()
        .is_some_and(|expected| request.header("authorization") != Some(expected))
    {
        return Reply::json(401, &failure(401));
    }
    let missing = || Reply::json(404, &failure(404));
    let invalid = || Reply::json(400, &failure(400));
    let (path, query) = request
        .target
        .split_once('?')
        .unwrap_or((request.target.as_str(), ""));
    let Some(path) = path
        .strip_prefix(BASE)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return Reply::json(500, &failure(500));
    };
    let Some(segments) = path
        .split('/')
        .map(|segment| decode(segment, false))
        .collect::<Option<Vec<_>>>()
    else {
        return invalid();
    };
    let mut pairs = BTreeMap::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let (Some(key), Some(value)) = (decode(key, true), decode(value, true)) else {
            return invalid();
        };
        pairs.insert(key, value);
    }
    let browse = pairs.get("include_browse").map(String::as_str) == Some("true");
    let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
    let body = match segments.as_slice() {
        ["metastore_summary"] => json!({"metastore_id":store.metastore}),
        ["catalogs", name] => {
            if !store.catalogs.contains_key(*name) {
                return missing();
            }
            let only = store.browsed.contains(*name);
            if only && !browse {
                return Reply::json(403, &failure(403));
            }
            json!({"name":name,"comment":null,"properties":{},"owner":"admin",
                "created_at":1_797_541_235_000u64,"created_by":"admin","updated_at":null,
                "updated_by":null,"id":format!("catalog-{name}"),
                "browse_only":only.then_some(true)})
        }
        ["schemas"] => {
            let name = pairs.get("catalog_name").map_or("", String::as_str);
            let Some(schemas) = store.catalogs.get(name) else {
                return missing();
            };
            let items = schemas
                .keys()
                .map(|schema| {
                    let item = json!({"browse_only":null,"name":schema,"catalog_name":name,
                        "comment":null,"properties":{},"full_name":format!("{name}.{schema}"),
                        "owner":"admin","created_at":1_797_541_235_000u64,
                        "updated_at":1_797_541_235_000u64,
                        "schema_id":format!("schema-{name}-{schema}")});
                    (schema.clone(), item)
                })
                .collect();
            match paged(items, &pairs, store.limit) {
                Some((schemas, next)) => json!({"schemas":schemas,"next_page_token":next}),
                None => return invalid(),
            }
        }
        ["tables"] => {
            let catalog = pairs.get("catalog_name").map_or("", String::as_str);
            let schema = pairs.get("schema_name").map_or("", String::as_str);
            let Some(tables) = store
                .catalogs
                .get(catalog)
                .and_then(|schemas| schemas.get(schema))
            else {
                return missing();
            };
            let mut items = Vec::new();
            for (name, described) in tables {
                let full = format!("{catalog}.{schema}.{name}");
                if store.denied.contains(&full) || (store.browse.contains(&full) && !browse) {
                    continue;
                }
                let shown = if store.browse.contains(&full) {
                    browsed(described.clone())
                } else {
                    described.clone()
                };
                items.push((name.clone(), shown));
            }
            match paged(items, &pairs, store.limit) {
                Some((tables, next)) => json!({"tables":tables,"next_page_token":next}),
                None => return invalid(),
            }
        }
        ["tables", full] => {
            let parts: Vec<&str> = full.split('.').collect();
            let [catalog, schema, name] = parts.as_slice() else {
                return invalid();
            };
            let Some(described) = store
                .catalogs
                .get(*catalog)
                .and_then(|schemas| schemas.get(*schema))
                .and_then(|tables| tables.get(*name))
            else {
                return missing();
            };
            let only = store.browse.contains(*full);
            if store.denied.contains(*full) || (only && !browse) {
                return Reply::json(403, &failure(403));
            }
            if only {
                browsed(described.clone())
            } else {
                described.clone()
            }
        }
        _ => return Reply::json(500, &failure(500)),
    };
    Reply::json(200, &body)
}

pub struct Unity {
    server: Server,
    store: Arc<Mutex<Store>>,
}

fn lock(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Unity {
    pub fn start(store: Store) -> std::io::Result<Self> {
        let store = Arc::new(Mutex::new(store));
        let shared = store.clone();
        let server = Server::start(move |request| answer(&lock(&shared), request))?;
        Ok(Self { server, store })
    }

    pub fn endpoint(&self) -> String {
        format!("http://127.0.0.1:{}", self.server.port())
    }

    pub fn edit<T>(&self, change: impl FnOnce(&mut Store) -> T) -> T {
        change(&mut lock(&self.store))
    }

    /// 到目前为止收到的 `(方法, 原始目标)`。
    pub fn calls(&self) -> Vec<(String, String)> {
        self.server
            .requests()
            .into_iter()
            .map(|request| (request.method, request.target))
            .collect()
    }

    /// 到目前为止收到的请求的 `Accept` 头。
    pub fn accepts(&self) -> Vec<Option<String>> {
        self.server
            .requests()
            .iter()
            .map(|request| request.header("accept").map(str::to_owned))
            .collect()
    }

    pub fn clear(&self) {
        self.server.clear();
    }
}
