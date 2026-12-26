//! H6103：Unity Catalog 的协商、列举、令牌游标分页与详情映射。

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::time::Duration;

use metric_catalog::provider::{
    Capabilities, CatalogProvider, ObjectKey, ObjectRecord, ProviderContext, ProviderError,
    Visibility,
};
use metric_providers::transport::{Credential, Endpoint, Transport};
use metric_providers::unity::UnityProvider;
use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "../../test-support/http.rs"]
mod http;
#[allow(dead_code)]
#[path = "../../test-support/unity.rs"]
mod store;

use store::{BASE, MARKER, Store, Unity, table, view};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const CREDENTIAL: &str = "Bearer lab-reader-token";
const METASTORE: &str = "f227aa1a-8ac8-4558-b359-5d9cfc8708f3";
const YAML: &str =
    "version: 1.1\nsource: lab.sales.orders\nmeasures:\n  - name: total\n    expr: SUM(amount)\n";
const SQL: &str = "SELECT id FROM lab.sales.orders";

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

fn context(scope: &[&[&str]], page_size: i64) -> ProviderContext {
    ProviderContext {
        instance: "uc".to_owned(),
        generation: 1,
        scope: scope.iter().map(|root| path(root)).collect(),
        page_size,
        timeout: Duration::from_secs(5),
        attempt: 0,
    }
}

fn provider(remote: &Unity, metastore: &str) -> TestResult<UnityProvider> {
    let hosts: BTreeSet<String> = ["127.0.0.1".to_owned()].into();
    let endpoint = Endpoint::parse(&remote.endpoint(), &hosts)?;
    let transport = Transport::new(
        &endpoint,
        Ipv4Addr::LOCALHOST,
        Credential::parse(CREDENTIAL)?,
        &[],
    )?;
    Ok(UnityProvider::new(transport, metastore)?)
}

fn key(namespace: &[&str], kind: &str, id: Option<&str>, name: &str) -> ObjectKey {
    ObjectKey {
        namespace: path(namespace),
        kind: kind.to_owned(),
        id: id.map(str::to_owned),
        name: name.to_owned(),
    }
}

fn world() -> Store {
    let mut store = Store::new(METASTORE);
    store.authorization = Some(CREDENTIAL.to_owned());
    let sales = |name| ["lab", "sales", name];
    let columns = [
        ("id", "bigint", false),
        ("region", "string", true),
        ("amount", "decimal(12,3)", true),
    ];
    store.put(table(
        sales("orders"),
        "EXTERNAL",
        "id-orders",
        100,
        &columns,
    ));
    store.put(table(
        sales("stock"),
        "MANAGED",
        "id-stock",
        101,
        &columns[..1],
    ));
    store.put(view(
        sales("v_orders"),
        "VIEW",
        "id-view",
        102,
        &columns[..1],
        SQL,
        &["lab.sales.orders"],
    ));
    store.put(view(
        sales("mv_sales"),
        "METRIC_VIEW",
        "id-metric",
        103,
        &[("region", "string", true), ("total", "decimal(22,3)", true)],
        YAML,
        &["lab.sales.orders"],
    ));
    store.put(view(
        sales("mat"),
        "MATERIALIZED_VIEW",
        "id-mat",
        104,
        &columns[..1],
        SQL,
        &[],
    ));
    store.put(table(
        sales("stream"),
        "STREAMING_TABLE",
        "id-stream",
        105,
        &columns[..1],
    ));
    store.put(table(
        sales("hidden"),
        "EXTERNAL",
        "id-hidden",
        106,
        &columns,
    ));
    store.put(view(
        sales("peek"),
        "VIEW",
        "id-peek",
        107,
        &columns[..2],
        SQL,
        &["lab.sales.orders"],
    ));
    let mut broken = table(sales("broken"), "EXTERNAL", "id-broken", 108, &columns);
    broken["columns"][1]["type_text"] = Value::Null;
    store.put(broken);
    store.denied.insert("lab.sales.hidden".to_owned());
    store.browse.insert("lab.sales.peek".to_owned());
    store.schema("lab", "empty");
    for index in 0..120 {
        let name = format!("t{index:03}");
        let id = format!("id-big-{index}");
        store.put(table(
            ["lab", "big", &name],
            "EXTERNAL",
            &id,
            200,
            &columns[..1],
        ));
    }
    store.put(table(
        ["ops", "s", "t"],
        "EXTERNAL",
        "id-ops",
        300,
        &columns[..1],
    ));
    store.put(table(
        ["peeked", "s", "t"],
        "EXTERNAL",
        "id-peeked",
        301,
        &columns[..1],
    ));
    store.browsed.insert("peeked".to_owned());
    store
}

/// 取走到目前为止的请求目标；适配器只发 `GET`，`Accept` 固定。
fn drain(remote: &Unity) -> Vec<String> {
    let calls = remote.calls();
    assert!(calls.iter().all(|(method, _)| method == "GET"), "{calls:?}");
    assert!(
        remote
            .accepts()
            .iter()
            .all(|accept| accept.as_deref() == Some("application/json"))
    );
    remote.clear();
    calls
        .into_iter()
        .map(|(_, target)| {
            target
                .strip_prefix(BASE)
                .map_or(target.clone(), str::to_owned)
        })
        .collect()
}

/// 沿游标读完一个列表，返回各页。
async fn pages<Item>(
    mut read: impl AsyncFnMut(Option<Vec<u8>>) -> Result<(Vec<Item>, Option<Vec<u8>>), ProviderError>,
) -> Result<Vec<Vec<Item>>, ProviderError> {
    let mut all = Vec::new();
    let mut cursor = None;
    for _ in 0..64 {
        let (items, next) = read(cursor).await?;
        all.push(items);
        match next {
            Some(next) => cursor = Some(next),
            None => return Ok(all),
        }
    }
    Err(ProviderError::Malformed)
}

#[tokio::test(flavor = "multi_thread")]
async fn unity_mapping() -> TestResult {
    use ProviderError::{
        Auth, CursorExpired, Malformed, NotFound, PermissionDenied, Transient, Unsupported,
    };
    let remote = Unity::start(world())?;
    let adapter = provider(&remote, METASTORE)?;
    let whole = context(&[&["lab"]], 200);
    let text = |error: ProviderError| format!("{error:?}");

    // 协商：元存储摘要与每个不同的目录各读一次；声明的能力固定。
    let declared = Capabilities {
        kinds: ["table", "view", "metric_view"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        listing: true,
        paging: true,
        details: true,
        stable_ids: true,
        versions: true,
        definitions: true,
        incremental: false,
        watermark: None,
    };
    assert_eq!(adapter.capabilities(&whole).await, Ok(declared.clone()));
    assert_eq!(
        drain(&remote),
        ["/metastore_summary", "/catalogs/lab?include_browse=true"]
    );
    let two = context(&[&["lab", "sales"], &["lab", "empty"], &["ops"]], 200);
    assert_eq!(adapter.capabilities(&two).await, Ok(declared.clone()));
    assert_eq!(
        drain(&remote),
        [
            "/metastore_summary",
            "/catalogs/lab?include_browse=true",
            "/catalogs/ops?include_browse=true"
        ],
        "同一目录只读一次"
    );

    assert_eq!(
        provider(&remote, "another-metastore")?
            .capabilities(&whole)
            .await,
        Err(Unsupported),
        "元存储 ID 不符"
    );
    assert_eq!(drain(&remote), ["/metastore_summary"], "不符时不再读目录");
    let summary = format!("{BASE}/metastore_summary");
    for (body, expected) in [
        (json!({}), Malformed),
        (json!({"metastore_id":5}), Malformed),
        (json!({"metastore_id":null}), Malformed),
        (
            json!({"metastore_id":METASTORE.to_ascii_uppercase()}),
            Unsupported,
        ),
    ] {
        remote.edit(|store| store.reply(&summary, &body));
        assert_eq!(adapter.capabilities(&whole).await, Err(expected), "{body}");
    }
    remote.edit(|store| store.overrides.clear());

    for (scope, expected) in [
        (vec![vec!["missing"]], NotFound),
        (vec![vec!["lab", "sales", "orders"]], Unsupported),
        (vec![vec!["a.b"]], Unsupported),
        (vec![vec!["lab", "a/b"]], Unsupported),
        (vec![], Unsupported),
    ] {
        let roots: Vec<&[&str]> = scope.iter().map(Vec::as_slice).collect();
        assert_eq!(
            adapter.capabilities(&context(&roots, 200)).await,
            Err(expected),
            "{scope:?}"
        );
    }
    drain(&remote);
    let many: Vec<Vec<String>> = (0..17).map(|index| vec![format!("c{index}")]).collect();
    assert_eq!(
        adapter
            .capabilities(&ProviderContext {
                scope: many,
                ..whole.clone()
            })
            .await,
        Err(Unsupported)
    );
    assert!(drain(&remote).is_empty(), "范围无效时不发请求");
    let catalog = format!("{BASE}/catalogs/lab?include_browse=true");
    remote.edit(|store| store.reply(&catalog, &json!({"name":"other","browse_only":null})));
    assert_eq!(adapter.capabilities(&whole).await, Err(Malformed));
    remote.edit(|store| store.reply(&catalog, &json!({"id":"x"})));
    assert_eq!(adapter.capabilities(&whole).await, Err(Malformed));
    remote.edit(|store| store.reply(&catalog, &json!({"name":"lab"})));
    assert_eq!(adapter.capabilities(&whole).await, Ok(declared.clone()));
    remote.edit(|store| store.overrides.clear());
    // 仅浏览的目录只在带 `include_browse=true` 时可读，可以通过协商。
    assert_eq!(
        adapter
            .capabilities(&context(&[&["lab"], &["peeked", "s"]], 200))
            .await,
        Ok(declared.clone())
    );

    // 协商位置的认证与授权失败按类别返回。
    remote.edit(|store| store.authorization = Some("Bearer someone-else".to_owned()));
    assert_eq!(adapter.capabilities(&whole).await, Err(Auth));
    remote.edit(|store| {
        store.authorization = Some(CREDENTIAL.to_owned());
        store.fail(&summary, 403);
    });
    assert_eq!(adapter.capabilities(&whole).await, Err(PermissionDenied));
    remote.edit(|store| {
        store.overrides.clear();
        store.fail(&catalog, 403);
    });
    assert_eq!(adapter.capabilities(&whole).await, Err(PermissionDenied));
    remote.edit(|store| {
        store.overrides.clear();
        store.fail(&catalog, 500);
    });
    assert_eq!(adapter.capabilities(&whole).await, Err(Transient));
    remote.edit(|store| store.overrides.clear());
    assert_eq!(adapter.capabilities(&whole).await, Ok(declared));
    drain(&remote);

    // 命名空间：`[c]` 读 Schema，`[c, s]` 为空页，更深或没有父路径不发请求。
    let lab = path(&["lab"]);
    let listed = adapter
        .list_namespaces(&whole, Some(&lab), None)
        .await
        .map_err(text)?;
    assert_eq!(listed.items, ["big", "empty", "sales"]);
    assert_eq!(listed.next, None);
    assert_eq!(
        drain(&remote),
        ["/schemas?catalog_name=lab&max_results=50&include_browse=true"]
    );
    let narrow = context(&[&["lab"]], 2);
    let schema_pages = pages(async |cursor| {
        let page = adapter
            .list_namespaces(&narrow, Some(&lab), cursor.as_deref())
            .await?;
        Ok((page.items, page.next))
    })
    .await
    .map_err(text)?;
    assert_eq!(
        schema_pages,
        [
            vec!["big".to_owned(), "empty".to_owned()],
            vec!["sales".to_owned()]
        ]
    );
    assert_eq!(
        drain(&remote),
        [
            "/schemas?catalog_name=lab&max_results=2&include_browse=true",
            "/schemas?catalog_name=lab&max_results=2&include_browse=true&page_token=empty",
        ]
    );
    let leaf = adapter
        .list_namespaces(&whole, Some(&path(&["lab", "sales"])), None)
        .await
        .map_err(text)?;
    assert!(leaf.items.is_empty() && leaf.next.is_none());
    for (parent, expected) in [
        (Some(path(&["lab", "sales", "x"])), NotFound),
        (Some(Vec::new()), NotFound),
        (None, Unsupported),
        (Some(path(&["a.b"])), Malformed),
        (Some(path(&["a/b"])), Malformed),
    ] {
        assert_eq!(
            adapter
                .list_namespaces(&whole, parent.as_deref(), None)
                .await,
            Err(expected),
            "{parent:?}"
        );
    }
    assert!(drain(&remote).is_empty());
    assert_eq!(
        adapter
            .list_namespaces(&whole, Some(&path(&["missing"])), None)
            .await,
        Err(NotFound)
    );
    let schemas = format!("{BASE}/schemas?catalog_name=lab&max_results=50&include_browse=true");
    for (label, body, expected) in [
        (
            "归属不符",
            json!({"schemas":[{"name":"sales","catalog_name":"other"}]}),
            Err(Malformed),
        ),
        (
            "名称含句点",
            json!({"schemas":[{"name":"a.b","catalog_name":"lab"}]}),
            Err(Malformed),
        ),
        (
            "名称不是文本",
            json!({"schemas":[{"name":1,"catalog_name":"lab"}]}),
            Err(Malformed),
        ),
        ("列表不是数组", json!({"schemas":{}}), Err(Malformed)),
        ("列表缺失", json!({}), Ok(Vec::new())),
        (
            "仅浏览的 Schema 照常列出",
            json!({"schemas":[{"name":"sales","catalog_name":"lab","browse_only":true}]}),
            Ok(vec!["sales".to_owned()]),
        ),
    ] {
        remote.edit(|store| store.reply(&schemas, &body));
        assert_eq!(
            adapter
                .list_namespaces(&whole, Some(&lab), None)
                .await
                .map(|page| page.items),
            expected,
            "{label}"
        );
    }
    remote.edit(|store| store.overrides.clear());
    drain(&remote);

    // 对象：`[c, s]` 读表，`[c]` 为空页。列表项就是完整记录。
    let sales = path(&["lab", "sales"]);
    let listed = adapter
        .list_objects(&whole, &sales, None)
        .await
        .map_err(text)?;
    assert_eq!(listed.next, None);
    assert_eq!(
        drain(&remote),
        ["/tables?catalog_name=lab&schema_name=sales&max_results=50&include_browse=true"]
    );
    let shape: Vec<(&str, &str, Option<&str>, Visibility, usize)> = listed
        .items
        .iter()
        .map(|record| {
            (
                record.name.as_str(),
                record.kind.as_str(),
                record.id.as_deref(),
                record.visibility,
                record.unknown.len(),
            )
        })
        .collect();
    // `hidden` 被远端过滤，`mat` 与 `stream` 的类型不在映射表内。
    assert_eq!(
        shape,
        [
            ("broken", "table", Some("id-broken"), Visibility::Full, 3),
            (
                "mv_sales",
                "metric_view",
                Some("id-metric"),
                Visibility::Full,
                0
            ),
            ("orders", "table", Some("id-orders"), Visibility::Full, 0),
            ("peek", "view", Some("id-peek"), Visibility::Partial, 0),
            ("stock", "table", Some("id-stock"), Visibility::Full, 0),
            ("v_orders", "view", Some("id-view"), Visibility::Full, 0),
        ]
    );
    let by = |name: &str| -> ObjectRecord {
        match listed.items.iter().find(|record| record.name == name) {
            Some(record) => record.clone(),
            None => panic!("列表缺少 {name}"),
        }
    };
    let source = vec![path(&["lab", "sales", "orders"])];
    let metric = by("mv_sales");
    assert_eq!(metric.definition.as_deref(), Some(YAML));
    assert_eq!(metric.dependencies.as_ref(), Some(&source));
    assert_eq!(metric.version.as_deref(), Some("103"));
    assert_eq!(by("v_orders").definition.as_deref(), Some(SQL));
    let orders = by("orders");
    assert_eq!(
        (orders.definition.as_deref(), orders.dependencies.as_ref()),
        (Some(""), Some(&Vec::new()))
    );
    let fields = orders.fields.clone().unwrap_or_default();
    assert_eq!(
        fields
            .iter()
            .map(|field| (
                field.name.as_str(),
                field.native_type.as_str(),
                field.nullable,
                field.position
            ))
            .collect::<Vec<_>>(),
        [
            ("id", "bigint", false, 1),
            ("region", "string", true, 2),
            ("amount", "decimal(12,3)", true, 3)
        ]
    );
    let peek = by("peek");
    assert_eq!((&peek.definition, &peek.dependencies), (&None, &None));
    assert_eq!(peek.fields.as_ref().map(Vec::len), Some(2));
    let broken = by("broken");
    assert_eq!(
        (&broken.fields, &broken.definition, &broken.dependencies),
        (&None, &None, &None)
    );

    let top = adapter
        .list_objects(&whole, &lab, None)
        .await
        .map_err(text)?;
    assert!(top.items.is_empty() && top.next.is_none());
    for namespace in [path(&["lab", "sales", "x"]), Vec::new()] {
        assert_eq!(
            adapter.list_objects(&whole, &namespace, None).await,
            Err(NotFound)
        );
    }
    for namespace in [path(&["lab", "a.b"]), path(&["a/b", "sales"])] {
        assert_eq!(
            adapter.list_objects(&whole, &namespace, None).await,
            Err(Malformed)
        );
    }
    assert!(drain(&remote).is_empty());
    assert_eq!(
        adapter
            .list_objects(&whole, &path(&["lab", "missing"]), None)
            .await,
        Err(NotFound)
    );
    drain(&remote);

    // 分页：每次至多请求 50 条，远端令牌原样回传，逐页读全且每个对象一次。
    let big = path(&["lab", "big"]);
    let expected: Vec<String> = (0..120).map(|index| format!("t{index:03}")).collect();
    for (page_size, sizes, requested) in [
        (200, vec![50, 50, 20], 50),
        (1000, vec![50, 50, 20], 50),
        (50, vec![50, 50, 20], 50),
        (7, [vec![7; 17], vec![1]].concat(), 7),
        (1, vec![1; 120], 1),
    ] {
        let paging = context(&[&["lab"]], page_size);
        let mut all = Vec::new();
        let mut sizes_seen = Vec::new();
        let mut cursor: Option<Vec<u8>> = None;
        loop {
            let page = adapter
                .list_objects(&paging, &big, cursor.as_deref())
                .await
                .map_err(text)?;
            sizes_seen.push(page.items.len());
            all.extend(page.items.into_iter().map(|record| record.name));
            match page.next {
                Some(next) => cursor = Some(next),
                None => break,
            }
            assert!(sizes_seen.len() <= 200);
        }
        assert_eq!(all, expected, "页大小 {page_size}");
        assert_eq!(sizes_seen, sizes, "页大小 {page_size}");
        let targets = drain(&remote);
        let head = format!(
            "/tables?catalog_name=lab&schema_name=big&max_results={requested}&include_browse=true"
        );
        assert_eq!(targets[0], head);
        let mut at = 0;
        for (target, size) in targets.iter().skip(1).zip(&sizes) {
            at += size;
            assert_eq!(
                *target,
                format!("{head}&page_token={}", expected[at - 1]),
                "页大小 {page_size}"
            );
        }
    }

    // 空页带令牌是合法的；列表键缺失视为空。
    let empty = path(&["lab", "empty"]);
    let first = format!(
        "{BASE}/tables?catalog_name=lab&schema_name=empty&max_results=50&include_browse=true"
    );
    remote.edit(|store| store.reply(&first, &json!({"tables":[],"next_page_token":"m"})));
    let page = adapter
        .list_objects(&whole, &empty, None)
        .await
        .map_err(text)?;
    assert_eq!(
        (page.items.len(), page.next.as_deref()),
        (0, Some(&b"m"[..]))
    );
    let page = adapter
        .list_objects(&whole, &empty, Some(b"m"))
        .await
        .map_err(text)?;
    assert_eq!((page.items.len(), page.next), (0, None));
    assert_eq!(
        drain(&remote).last().map(String::as_str),
        Some(
            "/tables?catalog_name=lab&schema_name=empty&max_results=50&include_browse=true&page_token=m"
        )
    );
    let long = "t".repeat(4097);
    for (label, body, expected) in [
        ("键缺失", json!({}), Ok((0, None))),
        (
            "只有令牌",
            json!({"next_page_token":"x y"}),
            Ok((0, Some(b"x y".to_vec()))),
        ),
        (
            "列表为空值",
            json!({"tables":null,"next_page_token":null}),
            Ok((0, None)),
        ),
        (
            "全部被跳过的一页",
            json!({"tables":[{"name":"m","catalog_name":"lab","schema_name":"empty",
                "table_type":"FOREIGN","table_id":"id-m"}],"next_page_token":"m"}),
            Ok((0, Some(b"m".to_vec()))),
        ),
        (
            "令牌上限",
            json!({"tables":[],"next_page_token":"t".repeat(4096)}),
            Ok((0, Some(vec![b't'; 4096]))),
        ),
        ("列表不是数组", json!({"tables":{}}), Err(Malformed)),
        (
            "令牌为空串",
            json!({"tables":[],"next_page_token":""}),
            Err(Malformed),
        ),
        (
            "令牌超长",
            json!({"tables":[],"next_page_token":long}),
            Err(Malformed),
        ),
        (
            "令牌不是文本",
            json!({"tables":[],"next_page_token":7}),
            Err(Malformed),
        ),
        (
            "令牌含控制字符",
            json!({"tables":[],"next_page_token":"a\nb"}),
            Err(Malformed),
        ),
        (
            "项的 Schema 不符",
            json!({"tables":[{"name":"m","catalog_name":"lab","schema_name":"sales",
                "table_type":"EXTERNAL","table_id":"id-m","columns":[]}]}),
            Err(Malformed),
        ),
        (
            "项的目录不符",
            json!({"tables":[{"name":"m","catalog_name":"ops","schema_name":"empty",
                "table_type":"EXTERNAL","table_id":"id-m","columns":[]}]}),
            Err(Malformed),
        ),
        (
            "项的名称含句点",
            json!({"tables":[{"name":"m.n","catalog_name":"lab","schema_name":"empty",
                "table_type":"EXTERNAL","table_id":"id-m","columns":[]}]}),
            Err(Malformed),
        ),
        (
            "项没有标识",
            json!({"tables":[{"name":"m","catalog_name":"lab","schema_name":"empty",
                "table_type":"EXTERNAL","columns":[]}]}),
            Err(Malformed),
        ),
        ("项不是对象", json!({"tables":["m"]}), Err(Malformed)),
    ] {
        remote.edit(|store| store.reply(&first, &body));
        assert_eq!(
            adapter
                .list_objects(&whole, &empty, None)
                .await
                .map(|page| (page.items.len(), page.next)),
            expected,
            "{label}"
        );
    }
    remote.edit(|store| store.overrides.clear());
    drain(&remote);

    // 游标只做长度与文本检查，其余原样编码回传。
    for cursor in [&b""[..], &b"\xff\xfe"[..], &b"a\nb"[..], long.as_bytes()] {
        assert_eq!(
            adapter.list_objects(&whole, &empty, Some(cursor)).await,
            Err(CursorExpired)
        );
        assert_eq!(
            adapter
                .list_namespaces(&whole, Some(&lab), Some(cursor))
                .await,
            Err(CursorExpired)
        );
    }
    assert!(drain(&remote).is_empty(), "无效游标不发请求");
    let odd = "a b&c=d/\u{e9}+%";
    assert!(
        adapter
            .list_objects(&whole, &empty, Some(odd.as_bytes()))
            .await
            .is_ok()
    );
    assert_eq!(
        drain(&remote),
        [
            "/tables?catalog_name=lab&schema_name=empty&max_results=50&include_browse=true&page_token=a+b%26c%3Dd%2F%C3%A9%2B%25"
        ]
    );

    // 列表位置的状态码按类别返回。
    for (status, expected) in [
        (401, Auth),
        (403, PermissionDenied),
        (404, NotFound),
        (503, Transient),
    ] {
        remote.edit(|store| store.fail(&first, status));
        let failed = adapter.list_objects(&whole, &empty, None).await;
        assert_eq!(failed.as_ref().err(), Some(&expected), "{status}");
        assert!(!format!("{failed:?}").contains(MARKER));
    }
    remote.edit(|store| store.overrides.clear());
    drain(&remote);

    // 详情：全名是一个路径段，带 `include_browse=true`；结果与列表项相同。
    let found = adapter
        .get_object(
            &whole,
            &key(&["lab", "sales"], "table", Some("id-orders"), "orders"),
        )
        .await
        .map_err(text)?;
    assert_eq!(found, orders);
    assert_eq!(
        drain(&remote),
        ["/tables/lab.sales.orders?include_browse=true"]
    );
    for name in ["mv_sales", "v_orders", "stock", "peek"] {
        let listed = by(name);
        let found = adapter
            .get_object(
                &whole,
                &key(&["lab", "sales"], &listed.kind, listed.id.as_deref(), name),
            )
            .await
            .map_err(text)?;
        assert_eq!(found, listed, "{name}");
    }
    drain(&remote);
    for (label, target, expected) in [
        (
            "没有稳定 ID 时不核对",
            key(&["lab", "sales"], "table", None, "orders"),
            Ok(()),
        ),
        (
            "同名的另一个对象",
            key(&["lab", "sales"], "table", Some("id-older"), "orders"),
            Err(NotFound),
        ),
        (
            "同名但类型不同",
            key(&["lab", "sales"], "view", Some("id-orders"), "orders"),
            Err(NotFound),
        ),
        (
            "类型被跳过",
            key(&["lab", "sales"], "table", Some("id-mat"), "mat"),
            Err(NotFound),
        ),
        (
            "无权",
            key(&["lab", "sales"], "table", Some("id-hidden"), "hidden"),
            Err(PermissionDenied),
        ),
        (
            "不存在",
            key(&["lab", "sales"], "table", Some("id-gone"), "gone"),
            Err(NotFound),
        ),
        (
            "对象缺陷",
            key(&["lab", "sales"], "table", Some("id-broken"), "broken"),
            Err(Malformed),
        ),
    ] {
        assert_eq!(
            adapter.get_object(&whole, &target).await.map(|_| ()),
            expected,
            "{label}"
        );
    }
    assert_eq!(drain(&remote).len(), 7);
    for (label, target, expected) in [
        (
            "命名空间一段",
            key(&["lab"], "table", None, "orders"),
            NotFound,
        ),
        (
            "命名空间三段",
            key(&["lab", "sales", "x"], "table", None, "orders"),
            NotFound,
        ),
        (
            "未声明的类型",
            key(&["lab", "sales"], "fileset", None, "orders"),
            NotFound,
        ),
        (
            "名称含句点",
            key(&["lab", "sales"], "table", None, "a.b"),
            Malformed,
        ),
        (
            "名称含斜杠",
            key(&["lab", "sales"], "table", None, "a/b"),
            Malformed,
        ),
        (
            "名称为空",
            key(&["lab", "sales"], "table", None, ""),
            Malformed,
        ),
    ] {
        assert_eq!(
            adapter.get_object(&whole, &target).await,
            Err(expected),
            "{label}"
        );
    }
    assert!(drain(&remote).is_empty(), "无效目标不发请求");
    let detail = format!("{BASE}/tables/lab.sales.orders?include_browse=true");
    let plain = key(&["lab", "sales"], "table", Some("id-orders"), "orders");
    let mut renamed = table(
        ["lab", "sales", "orders2"],
        "EXTERNAL",
        "id-orders",
        100,
        &[("id", "bigint", false)],
    );
    remote.edit(|store| store.reply(&detail, &renamed));
    assert_eq!(
        adapter.get_object(&whole, &plain).await,
        Err(Malformed),
        "返回的名称与请求不符"
    );
    renamed["name"] = json!("orders");
    renamed["schema_name"] = json!("other");
    remote.edit(|store| store.reply(&detail, &renamed));
    assert_eq!(adapter.get_object(&whole, &plain).await, Err(Malformed));
    for (status, expected) in [
        (400, Malformed),
        (501, Malformed),
        (401, Auth),
        (500, Transient),
    ] {
        remote.edit(|store| store.fail(&detail, status));
        assert_eq!(
            adapter.get_object(&whole, &plain).await,
            Err(expected),
            "{status}"
        );
    }
    remote.edit(|store| store.overrides.clear());
    drain(&remote);

    // 元存储名称必须可用。
    let hosts: BTreeSet<String> = ["127.0.0.1".to_owned()].into();
    let endpoint = Endpoint::parse(&remote.endpoint(), &hosts)?;
    for metastore in ["", "a\nb", &"m".repeat(256)] {
        let transport = Transport::new(
            &endpoint,
            Ipv4Addr::LOCALHOST,
            Credential::parse(CREDENTIAL)?,
            &[],
        )?;
        assert!(UnityProvider::new(transport, metastore).is_err());
    }
    Ok(())
}
