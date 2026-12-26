use std::collections::BTreeSet;
use std::time::Duration;

use serde_json::{Value, json};

use crate::Error;
use crate::provider::{
    BoxFuture, Capabilities, CatalogProvider, Fault, IdentityMode, InstanceState, MAX_CURSOR_BYTES,
    MAX_OBJECT_BYTES, MAX_PAGE_BYTES, ObjectKey, ObjectRecord, Page, ProviderContext,
    ProviderError, ProviderInstance, Reaction, RefState, Site, Visibility, backoff, identity,
    page_within, reaction, visible,
};
use crate::sync::transition::{
    Entry, Evidence, Frame, Pointer, Prior, Reach, carry, create, shrunk,
};

#[allow(dead_code)]
#[path = "../../../test-support/provider.rs"]
mod script;
use script::{Action, Raw, Script, offset, summary, table};

fn instance() -> Value {
    json!({"id":"lake","kind":"script","scope":[["a"]],"identity_mode":"stable_id",
        "credential_ref":"lake-reader","tls_roots":["corp-root"],
        "allowed_hosts":["catalog.internal"]})
}

fn parse(config: &Value) -> Result<ProviderInstance, Error> {
    ProviderInstance::parse(&config.to_string())
}

fn configuration() -> Result<(), Error> {
    let parsed = parse(&instance())?;
    assert_eq!(
        (
            parsed.page_size,
            parsed.call_timeout,
            parsed.job_deadline,
            parsed.max_pages,
            parsed.max_bytes,
            parsed.max_objects,
            parsed.max_probes,
            parsed.max_retries,
            parsed.stale_after,
            parsed.missing_confirm_runs,
            parsed.revision,
        ),
        (
            200,
            10,
            1800,
            10_000,
            256 << 20,
            50_000,
            50_000,
            3,
            86_400,
            2,
            1
        )
    );
    let deep: Vec<String> = (0..17).map(|part| part.to_string()).collect();
    for (field, value) in [
        ("id", json!("Lake")),
        ("id", json!("")),
        ("kind", json!("")),
        ("scope", json!([])),
        ("scope", json!([[]])),
        ("scope", json!([["a", ""]])),
        ("scope", json!([["a\n"]])),
        ("scope", json!([deep])),
        ("identity_mode", json!("guess")),
        ("page_size", json!(0)),
        ("page_size", json!(-1)),
        ("page_size", json!(1001)),
        ("call_timeout", json!(0)),
        ("call_timeout", json!(61)),
        ("job_deadline", json!(0)),
        ("job_deadline", json!(7201)),
        ("max_pages", json!(0)),
        ("max_pages", json!(10_001)),
        ("max_bytes", json!(0)),
        ("max_bytes", json!((256 << 20) + 1)),
        ("max_objects", json!(0)),
        ("max_objects", json!(50_001)),
        ("max_probes", json!(0)),
        ("max_probes", json!(50_001)),
        ("max_retries", json!(-1)),
        ("max_retries", json!(6)),
        ("stale_after", json!(3599)),
        ("stale_after", json!(30 * 86_400 + 1)),
        ("missing_confirm_runs", json!(1)),
        ("missing_confirm_runs", json!(3)),
        ("credential_ref", json!("")),
        (
            "credential_ref",
            json!("https://reader:secret@catalog.internal"),
        ),
        ("tls_roots", json!([])),
        ("tls_roots", json!(["corp root"])),
        ("allowed_hosts", json!([])),
        (
            "allowed_hosts",
            json!(["https://reader:secret@catalog.internal"]),
        ),
        ("allowed_hosts", json!(["catalog.internal:443"])),
        ("allowed_hosts", json!(["Catalog.Internal"])),
        ("allowed_hosts", json!(["-bad.internal"])),
        ("allowed_hosts", json!(["a..b"])),
        ("revision", json!(0)),
        ("token", json!("anything")),
    ] {
        let mut config = instance();
        config[field] = value.clone();
        assert_eq!(
            parse(&config).err(),
            Some(Error::Invalid),
            "{field} {value}"
        );
    }
    let mut config = instance();
    config["call_timeout"] = json!(30);
    config["job_deadline"] = json!(20);
    assert_eq!(parse(&config).err(), Some(Error::Invalid));
    let mut config = instance();
    config
        .as_object_mut()
        .ok_or(Error::Invalid)?
        .remove("credential_ref");
    assert_eq!(parse(&config).err(), Some(Error::Invalid));

    // 范围根排序去重；摘要不依赖键序与根的书写顺序，但覆盖修订号。
    let mut config = instance();
    config["scope"] = json!([["b"], ["a", "x"], ["b"]]);
    let sorted = parse(&config)?;
    assert_eq!(sorted.scope, [vec!["a", "x"], vec!["b"]]);
    let reordered = ProviderInstance::parse(
        r#"{"tls_roots":["corp-root"],"scope":[["a","x"],["b"]],"kind":"script","id":"lake",
            "identity_mode":"stable_id","allowed_hosts":["catalog.internal"],
            "credential_ref":"lake-reader"}"#,
    )?;
    assert_eq!(sorted.digest()?, reordered.digest()?);
    config["revision"] = json!(2);
    assert_ne!(sorted.digest()?, parse(&config)?.digest()?);
    let path =
        |parts: &[&str]| -> Vec<String> { parts.iter().map(|part| (*part).into()).collect() };
    assert!(sorted.covers(&path(&["a", "x"])));
    assert!(sorted.covers(&path(&["a", "x", "y"])));
    assert!(sorted.covers(&path(&["b", "any"])));
    assert!(!sorted.covers(&path(&["a"])));
    assert!(!sorted.covers(&path(&["a", "xy"])));
    assert!(!sorted.covers(&path(&["c"])));
    Ok(())
}

/// 只实现必需方法的适配器。
struct Bare;

impl CatalogProvider for Bare {
    fn capabilities<'a>(
        &'a self,
        _context: &'a ProviderContext,
    ) -> BoxFuture<'a, Result<Capabilities, ProviderError>> {
        Box::pin(async { Ok(Capabilities::default()) })
    }

    fn list_namespaces<'a>(
        &'a self,
        _context: &'a ProviderContext,
        _parent: Option<&'a [String]>,
        _cursor: Option<&'a [u8]>,
    ) -> BoxFuture<'a, Result<Page<String>, ProviderError>> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }

    fn list_objects<'a>(
        &'a self,
        _context: &'a ProviderContext,
        _namespace: &'a [String],
        _cursor: Option<&'a [u8]>,
    ) -> BoxFuture<'a, Result<Page<ObjectRecord>, ProviderError>> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }

    fn get_object<'a>(
        &'a self,
        _context: &'a ProviderContext,
        _key: &'a ObjectKey,
    ) -> BoxFuture<'a, Result<ObjectRecord, ProviderError>> {
        Box::pin(async { Err(ProviderError::NotFound) })
    }
}

fn context(page_size: i64) -> ProviderContext {
    ProviderContext {
        instance: "lake".into(),
        generation: 1,
        scope: vec![vec!["a".into()]],
        page_size,
        timeout: Duration::from_secs(1),
        attempt: 0,
    }
}

async fn capabilities() -> Result<(), Error> {
    let declared = Bare.capabilities(&context(10)).await;
    assert_eq!(
        declared,
        Ok(Capabilities {
            kinds: BTreeSet::new(),
            listing: false,
            paging: false,
            details: false,
            stable_ids: false,
            versions: false,
            definitions: false,
            incremental: false,
            watermark: None,
        })
    );
    let changes = Bare.changes_since(&context(10), b"w", None).await;
    assert_eq!(changes.err(), Some(ProviderError::Unsupported));
    Ok(())
}

fn errors() {
    use ProviderError as E;
    use Reaction::{Fallback, Isolate, Missing, Retry, Untrusted};
    let sites = [
        Site::Capabilities,
        Site::Root,
        Site::Subtree,
        Site::Object,
        Site::Changes,
    ];
    // 每行：错误、类别、是否原位置重试、五个调用位置的处理。
    let rows = [
        (E::Auth, "auth", false, [Untrusted; 5]),
        (
            E::PermissionDenied,
            "permission_denied",
            false,
            [Untrusted, Untrusted, Isolate, Isolate, Untrusted],
        ),
        (
            E::NotFound,
            "not_found",
            false,
            [Untrusted, Untrusted, Isolate, Missing, Untrusted],
        ),
        (
            E::CursorExpired,
            "cursor_expired",
            false,
            [Untrusted, Fallback, Fallback, Untrusted, Fallback],
        ),
        (E::RateLimited(7), "rate_limited", true, [Retry; 5]),
        (E::Transient, "transient", true, [Retry; 5]),
        (
            E::Malformed,
            "malformed",
            false,
            [Untrusted, Untrusted, Untrusted, Isolate, Untrusted],
        ),
        (
            E::Unsupported,
            "unsupported",
            false,
            [Untrusted, Untrusted, Untrusted, Untrusted, Fallback],
        ),
    ];
    for (error, category, retryable, expected) in rows {
        assert_eq!(error.category(), category);
        assert_eq!(error.retryable(), retryable, "{category}");
        for (site, reaction_expected) in sites.into_iter().zip(expected) {
            assert_eq!(
                reaction(error, site),
                reaction_expected,
                "{category} {site:?}"
            );
        }
    }
    let waits = |error| -> Vec<u64> {
        (1..=6)
            .map(|retry| backoff(error, retry).as_secs())
            .collect()
    };
    assert_eq!(waits(E::Transient), [1, 2, 4, 8, 16, 16]);
    assert_eq!(waits(E::RateLimited(7)), [7, 7, 7, 8, 16, 16]);
    assert_eq!(waits(E::RateLimited(0)), [1, 2, 4, 8, 16, 16]);
}

async fn paging() -> Result<(), Error> {
    let mut config = instance();
    config["page_size"] = json!(2);
    let limits = parse(&config)?;
    assert!(page_within(&limits, 0, 0, Some(b"1")));
    assert!(page_within(&limits, 2, MAX_PAGE_BYTES, None));
    assert!(page_within(&limits, 2, 0, Some(&[7; MAX_CURSOR_BYTES])));
    assert!(!page_within(&limits, 3, 0, None));
    assert!(!page_within(&limits, 1, MAX_PAGE_BYTES + 1, None));
    assert!(!page_within(
        &limits,
        1,
        0,
        Some(&[7; MAX_CURSOR_BYTES + 1])
    ));
    assert!(!page_within(&limits, 1, 0, Some(b"")));

    // 空页带游标要续读，末页无游标即停止。
    let provider = Script::new(Script::capabilities(true));
    provider.namespace(&["a"]);
    for (name, id) in [("t1", "1"), ("t2", "2"), ("t3", "3")] {
        provider.put(table(&["a"], name, Some(id), &[("id", "bigint")]));
    }
    let empty = Page {
        items: Vec::new(),
        next: Some(offset(0)),
    };
    provider.rule("objects", None, 1, Action::reply(Raw::Objects(empty)));
    let context = context(limits.page_size);
    let namespace = vec!["a".to_owned()];
    let mut cursor: Option<Vec<u8>> = None;
    let mut names = Vec::new();
    let mut sizes = Vec::new();
    loop {
        let page = provider
            .list_objects(&context, &namespace, cursor.as_deref())
            .await
            .map_err(|_| Error::Unavailable)?;
        assert!(page_within(
            &limits,
            page.items.len(),
            0,
            page.next.as_deref()
        ));
        sizes.push(page.items.len());
        names.extend(page.items.into_iter().map(|item| item.name));
        match page.next {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    assert_eq!(sizes, [0, 2, 1]);
    assert_eq!(names, ["t1", "t2", "t3"]);
    assert_eq!(provider.count("objects"), 3);
    let missing = vec!["zz".to_owned()];
    let refused = provider.list_objects(&context, &missing, None).await;
    assert_eq!(refused.err(), Some(ProviderError::NotFound));
    Ok(())
}

const SAMPLE: &str = r#"{"definition":"","dependencies":[],"fields":[{"name":"id","nullable":true,"position":0,"type":"bigint"},{"name":"amount","nullable":true,"position":1,"type":"decimal(12,2)"}],"id":"7","kind":"table","name":"orders","namespace":["a","b"],"unknown":[],"version":"1","visibility":"full"}"#;
const SAMPLE_DIGEST: &str = "77eae08f5279773c30bdb6a2774dae582867719b5fb6ebd400748f2c549e192f";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn normalization() -> Result<(), Fault> {
    let columns = [("id", "bigint"), ("amount", "decimal(12,2)")];
    let full = table(&["a", "b"], "orders", Some("7"), &columns);
    let found = full.normalize(IdentityMode::StableId)?;
    assert_eq!(found.identity, r#"[["a","b"],"table","stable_id","7"]"#);
    assert_eq!(found.namespace, r#"["a","b"]"#);
    assert_eq!(found.payload, SAMPLE);
    assert_eq!(hex(&found.digest), SAMPLE_DIGEST);
    assert_eq!(
        (found.partial, found.unknown.as_str(), found.width),
        (false, "", 2)
    );
    // 身份不含范围根、版本或游标；无 ID 时名称只用于定位。
    let named = full.normalize(IdentityMode::Name)?;
    assert_eq!(named.identity, r#"[["a","b"],"table","name","orders"]"#);
    assert_eq!(named.digest, found.digest);
    let namespace = ["a".to_owned(), "b".to_owned()];
    assert_eq!(
        identity(&namespace, "table", IdentityMode::StableId, "7"),
        found.identity
    );
    let key = ObjectKey::from_identity(&found.identity, "orders");
    assert_eq!(
        key,
        Some(ObjectKey {
            namespace: namespace.to_vec(),
            kind: "table".into(),
            id: Some("7".into()),
            name: "orders".into(),
        })
    );
    let key = ObjectKey::from_identity(&named.identity, "ignored");
    assert_eq!(
        key.map(|key| (key.id, key.name)),
        Some((None, "orders".into()))
    );

    // 列表书写顺序不影响摘要，字段位置互换则摘要与字段合同都变。
    let mut listed = full.clone();
    if let Some(fields) = &mut listed.fields {
        fields.reverse();
    }
    assert_eq!(
        listed.normalize(IdentityMode::StableId)?.digest,
        found.digest
    );
    let mut swapped = full.clone();
    for field in swapped.fields.iter_mut().flatten() {
        field.position = 1 - field.position;
    }
    let moved = swapped.normalize(IdentityMode::StableId)?;
    assert_ne!(moved.digest, found.digest);
    assert_ne!(moved.contract, found.contract);
    let mut first = full.clone();
    first.dependencies = Some(vec![
        vec!["a".into(), "x".into()],
        vec!["a".into(), "y".into()],
    ]);
    let mut second = full.clone();
    second.dependencies = Some(vec![
        vec!["a".into(), "y".into()],
        vec!["a".into(), "x".into()],
    ]);
    assert_eq!(
        first.normalize(IdentityMode::Name)?.digest,
        second.normalize(IdentityMode::Name)?.digest
    );
    let mut versioned = full.clone();
    versioned.version = Some("2".into());
    let bumped = versioned.normalize(IdentityMode::StableId)?;
    assert_eq!(bumped.identity, found.identity);
    assert_ne!(bumped.digest, found.digest);
    assert_eq!(bumped.contract, found.contract);

    // 部分可见：只有读到的字段，没有占位值；缺失部分进入 unknown。
    let mut partial = full.clone();
    partial.visibility = Visibility::Partial;
    if let Some(fields) = &mut partial.fields {
        fields.truncate(1);
    }
    let reduced = partial.normalize(IdentityMode::StableId)?;
    assert!(reduced.partial && reduced.width == 1 && !reduced.payload.contains("amount"));
    assert!(shrunk(&pointer(&reduced), &pointer(&found)));
    assert!(!shrunk(&pointer(&found), &pointer(&reduced)));
    assert!(!shrunk(&pointer(&found), &pointer(&found)));
    let hidden = summary(&full).normalize(IdentityMode::StableId)?;
    assert_eq!(hidden.unknown, "definition,dependencies,fields");
    assert_eq!((hidden.contract, hidden.width), (None, 0));
    for part in [
        r#""fields":null"#,
        r#""definition":null"#,
        r#""dependencies":null"#,
    ] {
        assert!(hidden.payload.contains(part), "{}", hidden.payload);
    }
    assert!(shrunk(&pointer(&hidden), &pointer(&found)));
    assert!(!shrunk(&pointer(&hidden), &pointer(&hidden)));

    // 可定位的畸形只遮挡该对象；无法定位或超限按页处理。
    let mut claimed = full.clone();
    claimed.unknown.insert("fields".into());
    assert_eq!(
        claimed.normalize(IdentityMode::StableId),
        Err(Fault::Object)
    );
    let mut invented = full.clone();
    invented.unknown.insert("owner".into());
    assert_eq!(
        invented.normalize(IdentityMode::StableId),
        Err(Fault::Object)
    );
    let mut repeated = full.clone();
    for field in repeated.fields.iter_mut().flatten() {
        field.position = 0;
    }
    assert_eq!(
        repeated.normalize(IdentityMode::StableId),
        Err(Fault::Object)
    );
    assert!(repeated.locate(IdentityMode::StableId).is_ok());
    let mut anonymous = full.clone();
    anonymous.id = None;
    assert_eq!(
        anonymous.normalize(IdentityMode::StableId),
        Err(Fault::Page)
    );
    assert!(anonymous.normalize(IdentityMode::Name).is_ok());
    let mut control = full.clone();
    control.name = "or\nders".into();
    assert_eq!(control.normalize(IdentityMode::Name), Err(Fault::Page));
    let mut large = full.clone();
    large.definition = Some("x".repeat(MAX_OBJECT_BYTES));
    assert_eq!(large.normalize(IdentityMode::Name), Err(Fault::Page));
    Ok(())
}

fn pointer(found: &crate::provider::Normalized) -> Pointer {
    Pointer {
        id: 0,
        digest: found.digest.to_vec(),
        partial: found.partial,
        unknown: found.unknown.clone(),
        width: found.width,
        contract: found.contract.map(|contract| contract.to_vec()),
    }
}

fn visibility() {
    let instances = [
        InstanceState::Fresh,
        InstanceState::Stale,
        InstanceState::Expired,
        InstanceState::NeverSynced,
        InstanceState::Untrusted,
    ];
    let mut shown = Vec::new();
    let mut total = 0;
    for instance in instances {
        for reference in RefState::ALL {
            for blocked in [false, true] {
                for current in [false, true] {
                    total += 1;
                    if visible(instance, reference, blocked, current) {
                        shown.push((instance, reference, blocked, current));
                    }
                }
            }
        }
    }
    assert_eq!(total, 160);
    assert_eq!(
        shown,
        [
            (InstanceState::Fresh, RefState::Active, false, true),
            (InstanceState::Stale, RefState::Active, false, true),
        ]
    );
    let tags: Vec<_> = instances.iter().map(|state| state.tag()).collect();
    assert_eq!(
        tags,
        ["fresh", "stale", "expired", "never_synced", "untrusted"]
    );
    for state in RefState::ALL {
        assert_eq!(RefState::parse(state.tag()), Some(state));
    }
    assert_eq!(RefState::parse("unknown"), None);
}

#[tokio::test]
async fn provider_contract() -> Result<(), Error> {
    configuration()?;
    capabilities().await?;
    errors();
    paging().await?;
    normalization().map_err(|_| Error::Invalid)?;
    visibility();
    Ok(())
}

fn mark(id: i64, digest: u8) -> Pointer {
    Pointer {
        id,
        digest: vec![digest; 32],
        partial: false,
        unknown: String::new(),
        width: 2,
        contract: Some(vec![digest; 32]),
    }
}

fn prior(state: RefState, stable: bool) -> Prior {
    Prior {
        entry: Entry {
            ref_no: Some(1),
            identity: "identity".into(),
            namespace: "namespace".into(),
            name: "orders".into(),
            state,
            reason: None,
            observation: Some(10),
            review: None,
            missing: 0,
            missing_seq: None,
            missing_generation: None,
            tombstone: state == RefState::Deleted,
            replaced: false,
            seen: Some("2026-01-01 00:00:00+00".into()),
            touch: false,
        },
        pointer: Some(mark(10, 1)),
        stable,
        reset: false,
    }
}

fn seen(id: i64, digest: u8) -> Evidence {
    Evidence::Seen {
        pointer: mark(id, digest),
        conflict: false,
        name: "orders".into(),
    }
}

const FULL: Frame = Frame {
    full: true,
    stable: true,
    generation: 1,
    seq: 5,
    last_full: Some(4),
};

fn full(prior: Prior, evidence: Evidence, reach: Reach) -> Entry {
    carry(prior, evidence, reach, &FULL).0
}

/// 逐格核对全量迁移表，以及冲突、拒绝、收缩、身份与增量规则。
#[test]
fn migration_table() {
    use RefState::{
        Absent, Active, Deleted, IdentityChanged, OutOfScope, PermissionDenied, Review, Unverified,
    };
    let shape = |entry: &Entry| (entry.state, entry.observation, entry.missing);
    for state in [
        Active,
        Unverified,
        PermissionDenied,
        Review,
        Absent,
        OutOfScope,
    ] {
        let kept = full(prior(state, true), seen(20, 1), Reach::Listed);
        assert_eq!(shape(&kept), (Active, Some(10), 0), "{state:?} 沿用");
        assert!(kept.touch && kept.reason.is_none());
        let moved = full(prior(state, true), seen(20, 2), Reach::Listed);
        assert_eq!(shape(&moved), (Active, Some(20), 0), "{state:?} 推进");
        let missing = full(prior(state, true), Evidence::NotFound, Reach::Listed);
        assert_eq!(shape(&missing), (Absent, Some(10), 1), "{state:?} 缺席");
        assert_eq!(
            (missing.missing_seq, missing.missing_generation),
            (Some(5), Some(1))
        );
        assert!(!missing.tombstone);
        let outside = full(prior(state, true), seen(20, 2), Reach::Outside);
        assert_eq!(shape(&outside), (OutOfScope, Some(10), 0), "{state:?} 移出");
    }

    // 缺席只有连续两次成功全量、同代次且期间没有重置才确认删除。
    let counted = |seq: Option<i64>, generation: i64, reset: bool| {
        let mut before = prior(Absent, true);
        before.entry.missing = 1;
        before.entry.missing_seq = seq;
        before.entry.missing_generation = Some(generation);
        before.reset = reset;
        full(before, Evidence::NotFound, Reach::Listed)
    };
    let confirmed = counted(Some(4), 1, false);
    assert_eq!(shape(&confirmed), (Deleted, Some(10), 2));
    assert!(confirmed.tombstone);
    for restarted in [
        counted(Some(3), 1, false),
        counted(None, 1, false),
        counted(Some(4), 2, false),
        counted(Some(4), 1, true),
    ] {
        assert_eq!(shape(&restarted), (Absent, Some(10), 1));
        assert_eq!(restarted.missing_seq, Some(5));
        assert!(!restarted.tombstone);
    }

    // 墓碑：稳定 ID 重现直接恢复，无 ID 先复核并另建引用；未见或缺席保持删除。
    let revived = full(prior(Deleted, true), seen(20, 2), Reach::Listed);
    assert_eq!(shape(&revived), (Active, Some(20), 0));
    assert!(!revived.tombstone);
    let same = full(prior(Deleted, true), seen(20, 1), Reach::Listed);
    assert_eq!(shape(&same), (Active, Some(10), 0));
    let named = Frame {
        stable: false,
        ..FULL
    };
    let (old, fresh, _) = carry(prior(Deleted, false), seen(20, 2), Reach::Listed, &named);
    assert_eq!(
        (old.state, old.tombstone, old.replaced, old.ref_no),
        (Deleted, true, true, Some(1))
    );
    let fresh = fresh.unwrap_or_else(|| old.clone());
    assert_eq!(
        (fresh.state, fresh.ref_no, fresh.observation),
        (Review, None, None)
    );
    assert_eq!(fresh.review, Some(vec![2; 32]));
    for evidence in [Evidence::None, Evidence::NotFound] {
        let kept = full(prior(Deleted, true), evidence, Reach::Listed);
        assert_eq!((kept.state, kept.tombstone), (Deleted, true));
    }
    let moved = full(prior(Deleted, true), Evidence::None, Reach::Outside);
    assert_eq!((moved.state, moved.tombstone), (OutOfScope, true));
    let back = full(
        moved_prior(moved.clone()),
        Evidence::NotFound,
        Reach::Listed,
    );
    assert_eq!((back.state, back.tombstone), (Deleted, true));
    let again = full(moved_prior(moved), Evidence::None, Reach::Outside);
    assert_eq!((again.state, again.tombstone), (OutOfScope, true));

    // 复核行在下一次同摘要全量才建立指针，变化则继续复核。
    let mut waiting = Prior {
        entry: fresh.clone(),
        pointer: None,
        stable: false,
        reset: false,
    };
    waiting.entry.ref_no = Some(2);
    let settled = carry(waiting.clone(), seen(30, 2), Reach::Listed, &named).0;
    assert_eq!(shape(&settled), (Active, Some(30), 0));
    assert_eq!(settled.review, None);
    let changed = carry(waiting, seen(30, 3), Reach::Listed, &named).0;
    assert_eq!((changed.state, changed.observation), (Review, None));
    assert_eq!(changed.review, Some(vec![3; 32]));

    // 身份变化的旧引用永久隔离；旧键再现只能另建复核引用。
    for (evidence, reach) in [
        (Evidence::NotFound, Reach::Listed),
        (Evidence::None, Reach::Outside),
        (Evidence::Denied, Reach::Listed),
    ] {
        let kept = full(prior(IdentityChanged, true), evidence, reach);
        assert_eq!(shape(&kept), (IdentityChanged, Some(10), 0));
        assert!(!kept.replaced);
    }
    let (old, fresh, _) = carry(
        prior(IdentityChanged, true),
        seen(20, 1),
        Reach::Listed,
        &FULL,
    );
    assert_eq!((old.state, old.replaced), (IdentityChanged, true));
    assert_eq!(
        fresh.map(|entry| (entry.state, entry.ref_no)),
        Some((Review, None))
    );
    let replaced = full(prior(Active, true), Evidence::Replaced, Reach::Listed);
    assert_eq!(shape(&replaced), (IdentityChanged, Some(10), 0));
    let switched = full(prior(Active, false), seen(20, 1), Reach::Listed);
    assert_eq!(
        (switched.state, switched.reason.as_deref()),
        (IdentityChanged, Some("scheme"))
    );

    // 冲突、拒绝、未验证与收缩：旧指针不推进，状态不可见。
    let conflict = Evidence::Seen {
        pointer: mark(20, 2),
        conflict: true,
        name: "orders".into(),
    };
    let reviewed = full(prior(Active, true), conflict.clone(), Reach::Listed);
    assert_eq!(
        (shape(&reviewed), reviewed.reason.as_deref()),
        ((Review, Some(10), 0), Some("conflict"))
    );
    let recovered = full(
        Prior {
            entry: reviewed,
            ..prior(Review, true)
        },
        seen(30, 3),
        Reach::Listed,
    );
    assert_eq!(shape(&recovered), (Active, Some(30), 0));
    for (evidence, reach, state, reason) in [
        (Evidence::Denied, Reach::Listed, PermissionDenied, "object"),
        (seen(20, 2), Reach::Denied, PermissionDenied, "subtree"),
        (
            Evidence::Unverified,
            Reach::Listed,
            Unverified,
            "detail_not_found",
        ),
        (Evidence::Malformed, Reach::Listed, Review, "malformed"),
    ] {
        let mut before = prior(Absent, true);
        before.entry.missing = 1;
        before.entry.missing_seq = Some(4);
        let hidden = full(before, evidence, reach);
        assert_eq!(
            (shape(&hidden), hidden.reason.as_deref()),
            ((state, Some(10), 0), Some(reason))
        );
        assert_eq!(hidden.missing_seq, None);
    }
    let mut narrow = mark(20, 2);
    narrow.partial = true;
    narrow.width = 1;
    let narrowed = Evidence::Seen {
        pointer: narrow.clone(),
        conflict: false,
        name: "orders".into(),
    };
    let held = full(prior(Active, true), narrowed.clone(), Reach::Listed);
    assert_eq!(
        (shape(&held), held.reason.as_deref()),
        ((Review, Some(10), 0), Some("shrunk"))
    );
    assert_eq!(held.review, Some(vec![2; 32]));
    let allowed = Prior {
        entry: held,
        ..prior(Review, true)
    };
    let projected = Evidence::Seen {
        pointer: Pointer { id: 30, ..narrow },
        conflict: false,
        name: "orders".into(),
    };
    let advanced = full(allowed.clone(), projected, Reach::Listed);
    assert_eq!(shape(&advanced), (Active, Some(30), 0));
    let mut narrower = mark(30, 3);
    narrower.partial = true;
    narrower.width = 1;
    let different = Evidence::Seen {
        pointer: narrower,
        conflict: false,
        name: "orders".into(),
    };
    let still = full(allowed, different, Reach::Listed);
    assert_eq!((still.state, still.observation), (Review, Some(10)));
    assert_eq!(still.review, Some(vec![3; 32]));

    // 新身份：一致才建有效引用；冲突与畸形只在全量留复核行；缺席或范围外不建。
    let born = create(
        "identity",
        "namespace",
        "orders",
        seen(20, 1),
        Reach::Listed,
        true,
    );
    assert_eq!(born.as_ref().map(shape), Some((Active, Some(20), 0)));
    assert_eq!(born.and_then(|entry| entry.ref_no), None);
    let unsure = create(
        "identity",
        "namespace",
        "orders",
        conflict.clone(),
        Reach::Listed,
        true,
    );
    assert_eq!(unsure.as_ref().map(shape), Some((Review, None, 0)));
    let broken = create(
        "identity",
        "namespace",
        "orders",
        Evidence::Malformed,
        Reach::Listed,
        true,
    );
    assert_eq!(broken.as_ref().map(shape), Some((Review, None, 0)));
    for (evidence, reach, complete) in [
        (Evidence::NotFound, Reach::Listed, true),
        (Evidence::Denied, Reach::Listed, true),
        (Evidence::Unverified, Reach::Listed, true),
        (seen(20, 1), Reach::Outside, true),
        (seen(20, 1), Reach::Denied, true),
        (conflict.clone(), Reach::Listed, false),
        (Evidence::Deleted, Reach::Listed, false),
    ] {
        assert_eq!(
            create("identity", "namespace", "orders", evidence, reach, complete),
            None
        );
    }

    // 增量只更新有效引用，不计缺席，也不能恢复任何隔离。
    let partial = Frame {
        full: false,
        ..FULL
    };
    let (moved, _, drift) = carry(prior(Active, true), seen(20, 2), Reach::Listed, &partial);
    assert_eq!(shape(&moved), (Active, Some(20), 0));
    assert!(drift);
    let (kept, _, drift) = carry(prior(Active, true), seen(20, 1), Reach::Listed, &partial);
    assert_eq!(shape(&kept), (Active, Some(10), 0));
    assert!(!drift);
    let gone = carry(
        prior(Active, true),
        Evidence::Deleted,
        Reach::Listed,
        &partial,
    )
    .0;
    assert_eq!(
        (gone.state, gone.reason.as_deref()),
        (Unverified, Some("deleted"))
    );
    let skipped = carry(prior(Active, true), Evidence::None, Reach::Listed, &partial).0;
    assert_eq!(skipped, prior(Active, true).entry);
    for state in [
        Unverified,
        PermissionDenied,
        Review,
        Absent,
        Deleted,
        OutOfScope,
        IdentityChanged,
    ] {
        let kept = carry(prior(state, true), seen(20, 2), Reach::Listed, &partial).0;
        assert_eq!(kept, prior(state, true).entry, "{state:?}");
    }
    let mut history = prior(Deleted, false);
    history.entry.replaced = true;
    let kept = full(history.clone(), seen(20, 2), Reach::Listed);
    assert_eq!(kept, history.entry);
}

fn moved_prior(entry: Entry) -> Prior {
    Prior {
        entry,
        ..prior(RefState::OutOfScope, true)
    }
}
