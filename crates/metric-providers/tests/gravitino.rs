//! H6003：Gravitino 2.0 的协商、列举、名称游标分页与详情映射。

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::time::Duration;

use metric_catalog::provider::{
    Capabilities, CatalogProvider, ObjectKey, ObjectRecord, ProviderContext, ProviderError,
    Visibility,
};
use metric_providers::gravitino::GravitinoProvider;
use metric_providers::transport::{Credential, Endpoint, Transport};
use serde_json::{Value, json};

#[allow(dead_code)]
#[path = "../../test-support/http.rs"]
mod http;
#[allow(dead_code)]
#[path = "../../test-support/gravitino.rs"]
mod lake;

use lake::{Gravitino, Lake, MARKER, failure};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const CREDENTIAL: &str = "Basic cmVhZGVyOng=";
const BASE: &str = "/api/metalakes/lake/catalogs/doris_lab";

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

fn context(scope: &[&[&str]], page_size: i64) -> ProviderContext {
    ProviderContext {
        instance: "lake".to_owned(),
        generation: 1,
        scope: scope.iter().map(|root| path(root)).collect(),
        page_size,
        timeout: Duration::from_secs(5),
        attempt: 0,
    }
}

fn provider(remote: &Gravitino, metalake: &str) -> TestResult<GravitinoProvider> {
    let hosts: BTreeSet<String> = ["127.0.0.1".to_owned()].into();
    let endpoint = Endpoint::parse(&remote.endpoint(), &hosts)?;
    let transport = Transport::new(
        &endpoint,
        Ipv4Addr::LOCALHOST,
        Credential::parse(CREDENTIAL)?,
        &[],
    )?;
    Ok(GravitinoProvider::new(transport, metalake)?)
}

fn key(namespace: &[&str], kind: &str, name: &str) -> ObjectKey {
    ObjectKey {
        namespace: path(namespace),
        kind: kind.to_owned(),
        id: None,
        name: name.to_owned(),
    }
}

fn world() -> TestResult<Lake> {
    let sample: Value = serde_json::from_str(include_str!("fixtures/gravitino-2.0.0-types.json"))?;
    let mut lake = Lake::new("lake");
    lake.raw(
        "doris_lab",
        "lab",
        "types",
        sample["table"]["columns"].clone(),
    );
    for name in [
        "uniq",
        "agg",
        "Mixed-Name",
        "a b/c \u{8868}",
        "inv",
        "part",
        "Zed",
    ] {
        lake.table("doris_lab", "lab", name, &[("k", json!("long"))]);
    }
    lake.schema("doris_lab", "empty");
    lake.table("doris_lab", "S 1", "t", &[("k", json!("long"))]);
    lake.schema("doris_lab", "__internal_schema");
    lake.catalogs.entry("hive".to_owned()).or_default().provider = "hive".to_owned();
    lake.catalogs.entry("files".to_owned()).or_default().kind = "fileset".to_owned();
    lake.catalogs.entry("off".to_owned()).or_default().in_use = false;
    Ok(lake)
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
async fn gravitino_mapping() -> TestResult {
    use ProviderError::{
        Auth, CursorExpired, Malformed, NotFound, PermissionDenied, Transient, Unsupported,
    };
    let remote = Gravitino::start(world()?)?;
    let adapter = provider(&remote, "lake")?;
    let whole = context(&[&["doris_lab"]], 200);

    // 协商：版本、Metalake、每个不同的目录各读一次；声明的能力固定。
    let declared = Capabilities {
        kinds: ["table".to_owned()].into(),
        listing: true,
        paging: true,
        details: true,
        stable_ids: false,
        versions: false,
        definitions: false,
        incremental: false,
        watermark: None,
    };
    assert_eq!(adapter.capabilities(&whole).await, Ok(declared.clone()));
    let get = |target: &str| ("GET".to_owned(), target.to_owned());
    assert_eq!(
        remote.calls(),
        [get("/api/version"), get("/api/metalakes/lake"), get(BASE)]
    );
    remote.clear();
    let two = context(&[&["doris_lab", "lab"], &["doris_lab", "empty"]], 200);
    assert_eq!(adapter.capabilities(&two).await, Ok(declared.clone()));
    assert_eq!(remote.calls().len(), 3, "同一目录只读一次");

    for (version, expected) in [
        (json!("2.0.0"), Ok(())),
        (json!("2.0.17"), Ok(())),
        (json!("2.1.0"), Err(Unsupported)),
        (json!("1.2.0"), Err(Unsupported)),
        (json!("3.0.0"), Err(Unsupported)),
        (json!("2.0"), Err(Unsupported)),
        (json!("2.0."), Err(Unsupported)),
        (json!("2.0.x"), Err(Unsupported)),
        (json!("2.0.0-SNAPSHOT"), Err(Unsupported)),
        (json!("12.0.0"), Err(Unsupported)),
        (json!(2), Err(Malformed)),
        (Value::Null, Err(Malformed)),
    ] {
        remote.edit(|lake| {
            lake.reply(
                "/api/version",
                &json!({"code":0,"version":{"version":version}}),
            );
        });
        assert_eq!(
            adapter.capabilities(&whole).await.map(|_| ()),
            expected,
            "{version}"
        );
    }
    remote.edit(|lake| lake.overrides.clear());

    assert_eq!(
        provider(&remote, "absent")?.capabilities(&whole).await,
        Err(NotFound)
    );
    remote.edit(|lake| lake.in_use = false);
    assert_eq!(adapter.capabilities(&whole).await, Err(Unsupported));
    remote.edit(|lake| {
        lake.in_use = true;
        lake.reply(
            "/api/metalakes/lake",
            &json!({"code":0,"metalake":{"name":"other","properties":{}}}),
        );
    });
    assert_eq!(adapter.capabilities(&whole).await, Err(Malformed));
    remote.edit(|lake| {
        lake.reply("/api/metalakes/lake", &json!({"code":0}));
    });
    assert_eq!(adapter.capabilities(&whole).await, Err(Malformed));
    remote.edit(|lake| lake.overrides.clear());

    for (scope, expected) in [
        (vec![vec!["hive"]], Unsupported),
        (vec![vec!["files"]], Unsupported),
        (vec![vec!["off"]], Unsupported),
        (vec![vec!["doris_lab"], vec!["hive", "x"]], Unsupported),
        (vec![vec!["missing"]], NotFound),
        (vec![vec!["doris_lab", "lab", "types"]], Unsupported),
        (vec![], Unsupported),
    ] {
        let roots: Vec<&[&str]> = scope.iter().map(Vec::as_slice).collect();
        assert_eq!(
            adapter.capabilities(&context(&roots, 200)).await,
            Err(expected),
            "{scope:?}"
        );
    }
    let many: Vec<Vec<String>> = (0..17).map(|index| vec![format!("c{index}")]).collect();
    remote.clear();
    assert_eq!(
        adapter
            .capabilities(&ProviderContext {
                scope: many,
                ..whole.clone()
            })
            .await,
        Err(Unsupported)
    );
    assert!(remote.calls().is_empty(), "目录过多时不发请求");
    remote.edit(|lake| {
        lake.reply(
            BASE,
            &json!({"code":0,"catalog":{"name":"doris_lab","type":"relational"}}),
        );
    });
    assert_eq!(adapter.capabilities(&whole).await, Err(Malformed));
    remote.edit(|lake| {
        lake.reply(
            BASE,
            &json!({"code":0,"catalog":{"name":"x","type":"relational","provider":"jdbc-doris"}}),
        );
    });
    assert_eq!(adapter.capabilities(&whole).await, Err(Malformed));
    remote.edit(|lake| {
        // 没有 `in-use` 属性视为在用。
        lake.reply(
            BASE,
            &json!({"code":0,"catalog":{"name":"doris_lab","type":"relational",
                "provider":"jdbc-doris"}}),
        );
    });
    assert_eq!(adapter.capabilities(&whole).await, Ok(declared));
    remote.edit(|lake| lake.overrides.clear());

    // 协商位置的认证与授权失败按类别返回。
    remote.edit(|lake| lake.authorization = Some("Basic someone-else".to_owned()));
    assert_eq!(adapter.capabilities(&whole).await, Err(Auth));
    remote.edit(|lake| {
        lake.authorization = Some(CREDENTIAL.to_owned());
        lake.fail("/api/metalakes/lake", 403);
    });
    assert_eq!(adapter.capabilities(&whole).await, Err(PermissionDenied));
    remote.edit(|lake| {
        lake.overrides.clear();
        lake.fail(BASE, 500);
    });
    assert_eq!(adapter.capabilities(&whole).await, Err(Transient));
    remote.edit(|lake| lake.overrides.clear());
    assert!(adapter.capabilities(&whole).await.is_ok());

    // 命名空间：`[c]` 读 Schema，`[c, s]` 为空页，更深或没有父路径不发请求。
    remote.clear();
    let listed = adapter
        .list_namespaces(&whole, Some(&path(&["doris_lab"])), None)
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(listed.items, ["S 1", "__internal_schema", "empty", "lab"]);
    assert_eq!(listed.next, None);
    assert_eq!(remote.calls(), [get(&format!("{BASE}/schemas"))]);
    let narrow = context(&[&["doris_lab"]], 3);
    let schema_pages = pages(async |cursor| {
        let page = adapter
            .list_namespaces(&narrow, Some(&path(&["doris_lab"])), cursor.as_deref())
            .await?;
        Ok((page.items, page.next))
    })
    .await
    .map_err(|error| format!("{error:?}"))?;
    assert_eq!(
        schema_pages,
        [
            vec![
                "S 1".to_owned(),
                "__internal_schema".to_owned(),
                "empty".to_owned()
            ],
            vec!["lab".to_owned()]
        ]
    );
    remote.clear();
    let leaf = adapter
        .list_namespaces(&whole, Some(&path(&["doris_lab", "lab"])), None)
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert!(leaf.items.is_empty() && leaf.next.is_none());
    assert_eq!(
        adapter
            .list_namespaces(&whole, Some(&path(&["doris_lab", "lab", "x"])), None)
            .await,
        Err(NotFound)
    );
    assert_eq!(
        adapter.list_namespaces(&whole, Some(&[]), None).await,
        Err(NotFound)
    );
    assert_eq!(
        adapter.list_namespaces(&whole, None, None).await,
        Err(Unsupported)
    );
    assert!(remote.calls().is_empty());
    assert_eq!(
        adapter
            .list_namespaces(&whole, Some(&path(&["missing"])), None)
            .await,
        Err(NotFound)
    );

    // 对象：`[c, s]` 读表，`[c]` 为空页；名称字节序，游标分页恰好覆盖一次。
    let lab = path(&["doris_lab", "lab"]);
    let names = [
        "Mixed-Name",
        "Zed",
        "a b/c \u{8868}",
        "agg",
        "inv",
        "part",
        "types",
        "uniq",
    ];
    let summary = |name: &str| ObjectRecord {
        namespace: lab.clone(),
        kind: "table".to_owned(),
        name: name.to_owned(),
        id: None,
        version: None,
        fields: None,
        definition: None,
        dependencies: None,
        unknown: ["definition", "dependencies", "fields"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        visibility: Visibility::Full,
    };
    remote.clear();
    let object_pages = pages(async |cursor| {
        let page = adapter
            .list_objects(&narrow, &lab, cursor.as_deref())
            .await?;
        Ok((page.items, page.next))
    })
    .await
    .map_err(|error| format!("{error:?}"))?;
    assert_eq!(
        object_pages.iter().map(Vec::len).collect::<Vec<_>>(),
        [3, 3, 2]
    );
    let flat: Vec<ObjectRecord> = object_pages.into_iter().flatten().collect();
    assert_eq!(flat, names.map(summary));
    assert_eq!(
        remote.calls(),
        vec![get(&format!("{BASE}/schemas/lab/tables")); 3],
        "每页重读完整列表"
    );
    let exact = adapter
        .list_objects(&context(&[&["doris_lab"]], 8), &lab, None)
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!((exact.items.len(), exact.next), (8, None));
    let after = adapter
        .list_objects(&narrow, &lab, Some(b"uniq"))
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert!(after.items.is_empty() && after.next.is_none());
    let between = adapter
        .list_objects(&narrow, &lab, Some(b"b"))
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(
        between
            .items
            .iter()
            .map(|item| item.name.as_str())
            .collect::<Vec<_>>(),
        ["inv", "part", "types"]
    );
    assert_eq!(between.next.as_deref(), Some(b"types".as_slice()));
    assert_eq!(
        adapter
            .list_objects(&narrow, &lab, Some(&[0xff, 0xfe]))
            .await,
        Err(CursorExpired)
    );
    assert_eq!(
        adapter.list_objects(&narrow, &lab, Some(b"")).await,
        Err(CursorExpired)
    );
    remote.clear();
    let parent = adapter
        .list_objects(&whole, &path(&["doris_lab"]), None)
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert!(parent.items.is_empty() && parent.next.is_none());
    assert_eq!(
        adapter
            .list_objects(&whole, &path(&["doris_lab", "lab", "x"]), None)
            .await,
        Err(NotFound)
    );
    assert_eq!(adapter.list_objects(&whole, &[], None).await, Err(NotFound));
    assert_eq!(
        adapter
            .list_objects(&whole, &path(&["doris_lab", ".."]), None)
            .await,
        Err(Malformed)
    );
    assert!(remote.calls().is_empty());
    let spaced = adapter
        .list_objects(&whole, &path(&["doris_lab", "S 1"]), None)
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(spaced.items.len(), 1);
    assert_eq!(spaced.items[0].namespace, path(&["doris_lab", "S 1"]));
    assert_eq!(
        remote.calls(),
        [get(&format!("{BASE}/schemas/S%201/tables"))]
    );

    // 列表畸形：命名空间不符、不安全的名称、形状不对。重复名称去重。
    let tables = format!("{BASE}/schemas/lab/tables");
    let inside = json!(["lake", "doris_lab", "lab"]);
    for (identifiers, expected) in [
        (
            json!([{"namespace":inside,"name":"b"},{"namespace":inside,"name":"a"},
                {"namespace":inside,"name":"b"}]),
            Ok(vec!["a", "b"]),
        ),
        (json!([]), Ok(vec![])),
        (
            json!([{"namespace":["lake","doris_lab","other"],"name":"a"}]),
            Err(Malformed),
        ),
        (
            json!([{"namespace":["doris_lab","lab"],"name":"a"}]),
            Err(Malformed),
        ),
        (json!([{"name":"a"}]), Err(Malformed)),
        (json!([{"namespace":inside}]), Err(Malformed)),
        (json!([{"namespace":inside,"name":7}]), Err(Malformed)),
        (json!([{"namespace":inside,"name":""}]), Err(Malformed)),
        (json!([{"namespace":inside,"name":"."}]), Err(Malformed)),
        (json!([{"namespace":inside,"name":".."}]), Err(Malformed)),
        (json!([{"namespace":inside,"name":"a\nb"}]), Err(Malformed)),
        (
            json!([{"namespace":inside,"name":"x".repeat(256)}]),
            Err(Malformed),
        ),
        (json!(["a"]), Err(Malformed)),
        (json!({"a":1}), Err(Malformed)),
        (Value::Null, Err(Malformed)),
    ] {
        remote.edit(|lake| lake.reply(&tables, &json!({"code":0,"identifiers":identifiers})));
        let outcome = adapter.list_objects(&whole, &lab, None).await.map(|page| {
            page.items
                .into_iter()
                .map(|item| item.name)
                .collect::<Vec<_>>()
        });
        let expected =
            expected.map(|names| names.into_iter().map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(outcome, expected, "{identifiers}");
    }
    remote.edit(|lake| {
        lake.reply(
            &format!("{BASE}/schemas"),
            &json!({"code":0,"identifiers":[{"namespace":["lake","other"],"name":"lab"}]}),
        );
    });
    assert_eq!(
        adapter
            .list_namespaces(&whole, Some(&path(&["doris_lab"])), None)
            .await,
        Err(Malformed)
    );
    // 列举位置的远端失败：501 阻断，其余按类别。
    for (status, expected) in [
        (501, Unsupported),
        (400, Malformed),
        (403, PermissionDenied),
        (404, NotFound),
        (401, Auth),
        (500, Transient),
    ] {
        remote.edit(|lake| lake.fail(&tables, status));
        let outcome = adapter.list_objects(&whole, &lab, None).await;
        assert_eq!(outcome, Err(expected), "{status}");
        assert!(!format!("{outcome:?}").contains(MARKER));
    }
    remote.edit(|lake| lake.overrides.clear());

    // 详情：2.0.0 实测样本的字段顺序、位置、可空与类型文本。
    let detail = adapter
        .get_object(&whole, &key(&["doris_lab", "lab"], "table", "types"))
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(
        (
            detail.namespace.clone(),
            detail.kind.as_str(),
            detail.name.as_str(),
            detail.id.clone(),
            detail.version.clone(),
            detail.definition.as_deref(),
            detail.dependencies.clone(),
            detail.unknown.len(),
            detail.visibility
        ),
        (
            lab.clone(),
            "table",
            "types",
            None,
            None,
            Some(""),
            Some(Vec::new()),
            0,
            Visibility::Full
        )
    );
    let fields = detail.fields.unwrap_or_default();
    assert_eq!(fields.len(), 25);
    assert_eq!(
        fields
            .iter()
            .map(|field| field.position)
            .collect::<Vec<_>>(),
        (1..=25).collect::<Vec<u32>>()
    );
    let brief: Vec<(&str, &str, bool)> = fields
        .iter()
        .map(|field| {
            (
                field.name.as_str(),
                field.native_type.as_str(),
                field.nullable,
            )
        })
        .collect();
    assert_eq!(
        [
            brief[0], brief[6], brief[10], brief[14], brief[19], brief[24]
        ],
        [
            ("k", "long", false),
            ("c_large", "external(largeint)", true),
            ("c_dec38", "decimal(38,10)", false),
            ("c_dt6", "timestamp(6)", false),
            ("c_variant", "external(unknown)", true),
            ("c_struct", "integer", true),
        ]
    );
    // 详情通过引擎的规范化。
    assert!(
        ObjectRecord {
            fields: Some(fields),
            ..detail
        }
        .payload()
        .is_ok()
    );

    // 请求路径逐段编码；不安全的名称与不支持的目标不发请求。
    remote.clear();
    let odd = adapter
        .get_object(
            &whole,
            &key(&["doris_lab", "lab"], "table", "a b/c \u{8868}"),
        )
        .await
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(odd.name, "a b/c \u{8868}");
    assert_eq!(
        remote.calls(),
        [get(&format!(
            "{BASE}/schemas/lab/tables/a%20b%2Fc%20%E8%A1%A8"
        ))]
    );
    remote.clear();
    for (target, expected) in [
        (key(&["doris_lab", "lab"], "view", "types"), NotFound),
        (key(&["doris_lab", "lab"], "metric_view", "types"), NotFound),
        (key(&["doris_lab"], "table", "types"), NotFound),
        (key(&["doris_lab", "lab", "x"], "table", "types"), NotFound),
        (key(&[], "table", "types"), NotFound),
        (key(&["doris_lab", "lab"], "table", "."), Malformed),
        (key(&["doris_lab", "lab"], "table", ".."), Malformed),
        (key(&["doris_lab", "lab"], "table", ""), Malformed),
        (key(&["doris_lab", "lab"], "table", "a\u{7}b"), Malformed),
        (key(&["doris_lab", ".."], "table", "types"), Malformed),
        (key(&["..", "lab"], "table", "types"), Malformed),
    ] {
        assert_eq!(
            adapter.get_object(&whole, &target).await,
            Err(expected),
            "{target:?}"
        );
    }
    assert!(remote.calls().is_empty());
    assert_eq!(
        adapter
            .get_object(&whole, &key(&["doris_lab", "lab"], "table", "absent"))
            .await,
        Err(NotFound)
    );

    // 详情畸形与可空缺省。
    let uniq = format!("{tables}/uniq");
    let target = key(&["doris_lab", "lab"], "table", "uniq");
    for (table, expected) in [
        (
            json!({"name":"uniq","columns":[{"name":"a","type":"long"},
                {"name":"b","type":"string","nullable":false},
                {"name":"c d","type":{"type":"list","elementType":"integer","containsNull":true},
                    "nullable":true}]}),
            Ok(vec![
                ("a", "long", true, 1),
                ("b", "string", false, 2),
                ("c d", "list<integer>", true, 3),
            ]),
        ),
        (json!({"name":"uniq","columns":[]}), Ok(vec![])),
        (json!({"name":"other","columns":[]}), Err(Malformed)),
        (json!({"name":"UNIQ","columns":[]}), Err(Malformed)),
        (json!({"columns":[]}), Err(Malformed)),
        (json!({"name":"uniq"}), Err(Malformed)),
        (json!({"name":"uniq","columns":{}}), Err(Malformed)),
        (json!({"name":"uniq","columns":["a"]}), Err(Malformed)),
        (
            json!({"name":"uniq","columns":[{"type":"long"}]}),
            Err(Malformed),
        ),
        (
            json!({"name":"uniq","columns":[{"name":"a"}]}),
            Err(Malformed),
        ),
        (
            json!({"name":"uniq","columns":[{"name":"","type":"long"}]}),
            Err(Malformed),
        ),
        (
            json!({"name":"uniq","columns":[{"name":"a\nb","type":"long"}]}),
            Err(Malformed),
        ),
        (
            json!({"name":"uniq","columns":[{"name":"a","type":{"type":"tuple"}}]}),
            Err(Malformed),
        ),
        (
            json!({"name":"uniq","columns":[{"name":"a","type":"long","nullable":"no"}]}),
            Err(Malformed),
        ),
        (Value::Null, Err(Malformed)),
    ] {
        remote.edit(|lake| lake.reply(&uniq, &json!({"code":0,"table":table})));
        let outcome = adapter.get_object(&whole, &target).await.map(|record| {
            record
                .fields
                .unwrap_or_default()
                .into_iter()
                .map(|field| {
                    (
                        field.name,
                        field.native_type,
                        field.nullable,
                        field.position,
                    )
                })
                .collect::<Vec<_>>()
        });
        let expected = expected.map(|fields| {
            fields
                .into_iter()
                .map(|(name, kind, nullable, position)| {
                    (name.to_owned(), kind.to_owned(), nullable, position)
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(outcome, expected, "{table}");
    }
    // 详情位置的远端失败：501 与 400 只隔离该对象。
    for (status, expected) in [
        (501, Malformed),
        (400, Malformed),
        (403, PermissionDenied),
        (404, NotFound),
        (401, Auth),
        (500, Transient),
        (503, Transient),
    ] {
        remote.edit(|lake| {
            lake.overrides
                .insert(uniq.clone(), (status, failure(status).to_string()));
        });
        let outcome = adapter.get_object(&whole, &target).await;
        assert_eq!(outcome, Err(expected), "{status}");
        assert!(!format!("{outcome:?}").contains(MARKER));
    }

    // 全程只有 GET，且都带配置的凭据。
    assert!(remote.calls().iter().all(|(method, _)| method == "GET"));
    assert!(
        GravitinoProvider::new(
            Transport::new(
                &Endpoint::parse(&remote.endpoint(), &["127.0.0.1".to_owned()].into())?,
                Ipv4Addr::LOCALHOST,
                Credential::parse(CREDENTIAL)?,
                &[],
            )?,
            ".."
        )
        .is_err()
    );
    Ok(())
}
