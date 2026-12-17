//! H5904：迁移表逐格、探测结果、删除确认、增量删除，以及各类变化在失败或取消后的隔离。

use metric_catalog::provider::{Capabilities, ChangePage, Page, ProviderError, Visibility};

use super::script::{Action, Raw, delete, offset, summary as listed, table, target, upsert};
use super::*;

const FIELDS: &[(&str, &str)] = &[("k", "STRING"), ("v", "BIGINT")];
const LAKE: &[&str] = &["lake"];
const SALES: &[&str] = &["lake", "sales"];
const HR: &[&str] = &["lake", "hr"];
const OPS: &[&str] = &["lake", "ops"];

/// 迁移表的一格：状态、原因、缺席计数、墓碑、阻断、可见。
type Cell = (String, Option<String>, i32, bool, bool, bool);

fn at(
    state: &str,
    reason: Option<&str>,
    missing: i32,
    tombstone: bool,
    blocked: bool,
    visible: bool,
) -> Cell {
    let reason = reason.map(str::to_owned);
    (
        state.to_owned(),
        reason,
        missing,
        tombstone,
        blocked,
        visible,
    )
}

fn cell(item: &ExternalRef) -> Cell {
    let reason = item.reason.clone();
    let flags = (item.missing, item.tombstone, item.blocked, item.visible);
    (
        item.state.clone(),
        reason,
        flags.0,
        flags.1,
        flags.2,
        flags.3,
    )
}

fn live() -> Cell {
    at("active", None, 0, false, false, true)
}

/// 已被成功全量覆盖的隔离状态：没有阻断位，仍不可见。
fn held(state: &str, reason: &str) -> Cell {
    at(state, Some(reason), 0, false, false, false)
}

/// 旧索引未切换，只靠阻断位遮挡。
fn masked(state: &str) -> Cell {
    at(state, None, 0, false, true, false)
}

fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

/// 按身份键末段（稳定 ID 或名称）取未被替换的引用。
fn keyed<'a>(refs: &'a [ExternalRef], key: &str) -> TestResult<&'a ExternalRef> {
    for item in refs.iter().filter(|item| !item.replaced) {
        let identity: Value = serde_json::from_str(&item.identity)?;
        if identity[3] == key {
            return Ok(item);
        }
    }
    Err(Failure(format!("identity {key}: {refs:?}")))
}

fn cells(refs: &[ExternalRef], names: &[&str]) -> TestResult<Vec<Cell>> {
    names
        .iter()
        .map(|name| Ok(cell(named(refs, name)?)))
        .collect()
}

/// 让下一次启动必为全量：把上次全量时间拨到增量窗口之外、有效期之内。
async fn aged(owner: &Client, instance: &str) -> TestResult {
    owner
        .execute(
            "UPDATE metric.provider_instances
             SET last_full_at = last_full_at - interval '13 hours' WHERE instance=$1",
            &[&instance],
        )
        .await?;
    Ok(())
}

fn probed(script: &Script) -> Vec<String> {
    let mut targets: Vec<String> = script
        .calls()
        .into_iter()
        .filter(|call| call.operation == "object")
        .map(|call| call.target)
        .collect();
    targets.sort();
    targets
}

/// 沿用、推进、缺席、删除、再现、对象拒绝、详情未找到与子树拒绝。
async fn matrix(directory: &Arc<Directory>, owner: &Client) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = Script::new(Script::capabilities(true));
    script.namespace(HR);
    script.namespace(SALES);
    for (name, id) in [("a", "1"), ("b", "2"), ("c", "3")] {
        script.put(table(SALES, name, Some(id), FIELDS));
    }
    for (name, id) in [("d", "4"), ("e", "5")] {
        let full = table(SALES, name, Some(id), FIELDS);
        script.put(listed(&full));
        script.detail(SALES, name, Ok(full));
    }
    script.put(table(HR, "h", Some("9"), FIELDS));
    let config = instance("matrix", "stable_id", json!([LAKE]));
    enroll(directory, &config, 0, &script).await?;
    let names = ["a", "b", "c", "d", "e", "h"];

    let first = completed(&session, "matrix", "r1").await?;
    assert_eq!((first.details, first.probes), (2, 0));
    let one = refs(directory, "matrix").await?;
    assert_eq!(cells(&one, &names)?, vec![live(); 6]);

    // 第二轮：b 换版本，c 消失，d 详情被拒，e 详情未找到，hr 子树被拒。
    let mut newer = table(SALES, "b", Some("2"), FIELDS);
    newer.version = Some("2".to_owned());
    script.put(newer);
    script.remove(&path(SALES), "c");
    script.detail(SALES, "d", Err(ProviderError::PermissionDenied));
    script.detail(SALES, "e", Err(ProviderError::NotFound));
    let denied = Action::Fail(ProviderError::PermissionDenied);
    script.rule("objects", Some(&target(HR)), 1, denied);
    script.forget();
    let second = completed(&session, "matrix", "r2").await?;
    assert_eq!((second.details, second.probes), (2, 1));
    // 被拒子树下的 h 不探测。
    assert_eq!(probed(&script), ["3", "4", "5"]);
    let two = refs(directory, "matrix").await?;
    assert_eq!(
        cells(&two, &names)?,
        [
            live(),
            live(),
            at("absent", Some("missing"), 1, false, false, false),
            held("permission_denied", "object"),
            held("unverified", "detail_not_found"),
            held("permission_denied", "subtree"),
        ]
    );
    for name in names {
        let (old, new) = (named(&one, name)?, named(&two, name)?);
        assert_eq!(new.ref_no, old.ref_no, "{name}");
        // 只有 b 推进指针；隔离中的引用保留原指针但不展示。
        assert_eq!(new.observation == old.observation, name != "b", "{name}");
        assert_eq!(new.payload.is_some(), new.visible, "{name}");
    }
    let kept: i64 = owner
        .query_one(
            "SELECT count(*) FROM metric.external_observations WHERE observation_id=$1",
            &[&named(&one, "b")?.observation],
        )
        .await?
        .try_get(0)?;
    assert_eq!(kept, 1);
    let status = session.sync_status("matrix").await?;
    assert_eq!(status.state, "fresh");
    assert!(status.blocks.is_empty(), "{status:?}");

    // 第三轮：c 连续第二次成功全量缺席才删除；其余恢复后沿用原指针。
    script.detail(SALES, "d", Ok(table(SALES, "d", Some("4"), FIELDS)));
    script.detail(SALES, "e", Ok(table(SALES, "e", Some("5"), FIELDS)));
    let third = completed(&session, "matrix", "r3").await?;
    assert_eq!(third.probes, 1);
    let three = refs(directory, "matrix").await?;
    let gone = at("deleted", Some("confirmed"), 2, true, false, false);
    assert_eq!(
        cells(&three, &names)?,
        [live(), live(), gone, live(), live(), live()]
    );
    for name in ["d", "e", "h"] {
        let (old, new) = (named(&one, name)?, named(&three, name)?);
        assert_eq!((new.ref_no, new.observation), (old.ref_no, old.observation));
    }

    // 第四轮：墓碑不再探测；同一稳定 ID 再现后沿用引用号与观测。
    script.forget();
    let fourth = completed(&session, "matrix", "r4").await?;
    assert_eq!((fourth.probes, script.count("object")), (0, 2));
    assert_eq!(
        cell(named(&refs(directory, "matrix").await?, "c")?),
        cell(named(&three, "c")?)
    );
    script.put(table(SALES, "c", Some("3"), FIELDS));
    completed(&session, "matrix", "r5").await?;
    let five = refs(directory, "matrix").await?;
    assert_eq!(cells(&five, &names)?, vec![live(); 6]);
    let (old, new) = (named(&one, "c")?, named(&five, "c")?);
    assert_eq!((new.ref_no, new.observation), (old.ref_no, old.observation));

    // 每一轮的索引都保留。
    let history: i64 = value(
        owner,
        "SELECT count(DISTINCT run_id) FROM metric.external_refs WHERE instance='matrix'",
    )
    .await?;
    assert_eq!(history, 5);
    Ok(())
}

/// 列表漏项后的探测：成功、拒绝、未找到、畸形，以及暂时失败与认证失败。
async fn probes(directory: &Arc<Directory>) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = Script::new(Script::capabilities(true));
    script.namespace(LAKE);
    for (name, id) in [
        ("k1", "1"),
        ("k2", "2"),
        ("k3", "3"),
        ("k4", "4"),
        ("k5", "5"),
    ] {
        script.put(table(LAKE, name, Some(id), FIELDS));
    }
    let mut config = instance("probe", "stable_id", json!([LAKE]));
    config["page_size"] = json!(10);
    enroll(directory, &config, 0, &script).await?;
    completed(&session, "probe", "p1").await?;
    let one = refs(directory, "probe").await?;
    let names = ["k1", "k2", "k3", "k4", "k5"];

    let only = || {
        Action::reply(Raw::Objects(Page {
            items: vec![table(LAKE, "k1", Some("1"), FIELDS)],
            next: None,
        }))
    };
    script.rule("objects", None, 1, only());
    script.detail(LAKE, "k3", Err(ProviderError::PermissionDenied));
    script.remove(&path(LAKE), "k4");
    script.detail(LAKE, "k5", Err(ProviderError::Malformed));
    script.forget();
    let second = completed(&session, "probe", "p2").await?;
    assert_eq!((second.probes, second.details), (4, 0));
    assert_eq!(probed(&script), ["2", "3", "4", "5"]);
    let two = refs(directory, "probe").await?;
    assert_eq!(
        cells(&two, &names)?,
        [
            live(),
            live(),
            held("permission_denied", "object"),
            at("absent", Some("missing"), 1, false, false, false),
            held("review", "malformed"),
        ]
    );
    assert_eq!(
        named(&two, "k2")?.observation,
        named(&one, "k2")?.observation
    );

    // 探测暂时失败：作业失败，索引原样。
    script.rule("objects", None, 1, only());
    script.rule(
        "object",
        Some("2"),
        1,
        Action::Fail(ProviderError::Transient),
    );
    failed(&session, "probe", "p3", "transient").await?;
    assert_eq!(refs(directory, "probe").await?, two);

    // 探测时认证失败：实例不可信，全部遮挡。
    script.rule("objects", None, 1, only());
    script.rule("object", Some("2"), 1, Action::Fail(ProviderError::Auth));
    failed(&session, "probe", "p4", "auth").await?;
    let status = session.sync_status("probe").await?;
    assert_eq!(status.state, "untrusted");
    assert_eq!(status.blocks.get("auth"), Some(&1));
    let four = refs(directory, "probe").await?;
    assert!(four.iter().all(|item| item.blocked && !item.visible));
    assert_eq!(named(&four, "k1")?.state, "unverified");
    assert_eq!(named(&four, "k4")?.state, "absent");

    // 合格全量解除；不可信期间的隔离使缺席计数重新开始。
    script.detail(LAKE, "k3", Ok(table(LAKE, "k3", Some("3"), FIELDS)));
    script.detail(LAKE, "k5", Ok(table(LAKE, "k5", Some("5"), FIELDS)));
    completed(&session, "probe", "p5").await?;
    let five = refs(directory, "probe").await?;
    let absent = at("absent", Some("missing"), 1, false, false, false);
    assert_eq!(
        cells(&five, &names)?,
        [live(), live(), live(), absent, live()]
    );
    Ok(())
}

/// 两次成功全量才删除：失败与增量不打断也不推进，再现与隔离使计数重新开始。
async fn deletion(directory: &Arc<Directory>, owner: &Client) -> TestResult {
    let session = directory.session(TOKEN)?;
    let capabilities = Capabilities {
        incremental: true,
        watermark: Some(b"w1".to_vec()),
        ..Script::capabilities(true)
    };
    let script = Script::new(capabilities);
    script.namespace(SALES);
    for (name, id) in [("p", "1"), ("q", "2"), ("r", "3"), ("s", "4")] {
        script.put(table(SALES, name, Some(id), FIELDS));
    }
    let config = instance("gone", "stable_id", json!([LAKE]));
    enroll(directory, &config, 0, &script).await?;
    let names = ["p", "q", "r", "s"];
    let absent = || at("absent", Some("missing"), 1, false, false, false);
    let gone = || at("deleted", Some("confirmed"), 2, true, false, false);
    let mut round = 0;
    let mut full = async |expected: [Cell; 4]| -> TestResult<Vec<ExternalRef>> {
        round += 1;
        aged(owner, "gone").await?;
        let run = completed(&session, "gone", &format!("full{round}")).await?;
        assert_eq!(run.mode, "full", "{round}");
        let found = refs(directory, "gone").await?;
        assert_eq!(cells(&found, &names)?, expected, "{round}");
        Ok(found)
    };

    full([live(), live(), live(), live()]).await?;
    script.remove(&path(SALES), "p");
    full([absent(), live(), live(), live()]).await?;

    // 失败的全量与成功的增量都不算一次确认。
    aged(owner, "gone").await?;
    script.rule("objects", None, 1, Action::Fail(ProviderError::Transient));
    failed(&session, "gone", "broken", "transient").await?;
    script.set_changes(vec![ChangePage {
        items: Vec::new(),
        next: None,
        watermark: Some(b"w2".to_vec()),
    }]);
    owner
        .execute(
            "UPDATE metric.provider_instances
             SET last_full_at = clock_timestamp() - interval '1 hour' WHERE instance='gone'",
            &[],
        )
        .await?;
    script.forget();
    let delta = completed(&session, "gone", "delta").await?;
    assert_eq!((delta.mode.as_str(), delta.probes), ("incremental", 0));
    assert_eq!((script.count("objects"), script.count("object")), (0, 0));
    let found = refs(directory, "gone").await?;
    assert_eq!(cells(&found, &names)?, [absent(), live(), live(), live()]);

    script.remove(&path(SALES), "q");
    full([gone(), absent(), live(), live()]).await?;
    // q 再现后计数清零，再次消失要重新数两次。
    script.put(table(SALES, "q", Some("2"), FIELDS));
    full([gone(), live(), live(), live()]).await?;
    script.remove(&path(SALES), "q");
    script.remove(&path(SALES), "r");
    full([gone(), absent(), absent(), live()]).await?;

    // 两次全量之间出现实例级隔离：下一次全量只能重新记第一次缺席。
    let expired = Action::Fail(ProviderError::Auth);
    aged(owner, "gone").await?;
    script.rule("objects", Some(&target(SALES)), 1, expired);
    failed(&session, "gone", "auth", "auth").await?;
    full([gone(), absent(), absent(), live()]).await?;
    full([gone(), gone(), gone(), live()]).await?;
    Ok(())
}

/// 增量：漏列不探测，删除在提交前就遮挡，之后必须全量确认。
async fn delta(directory: &Arc<Directory>, hook: &Hook) -> TestResult {
    let session = directory.session(TOKEN)?;
    let capabilities = Capabilities {
        incremental: true,
        watermark: Some(b"w1".to_vec()),
        ..Script::capabilities(true)
    };
    let script = Script::new(capabilities);
    script.namespace(LAKE);
    for (name, id) in [("u", "1"), ("v", "2"), ("w", "3")] {
        script.put(table(LAKE, name, Some(id), FIELDS));
    }
    let config = instance("delta", "stable_id", json!([LAKE]));
    enroll(directory, &config, 0, &script).await?;
    completed(&session, "delta", "d1").await?;
    let one = refs(directory, "delta").await?;
    let names = ["u", "v", "w"];

    // w 从远端消失但变更流没有提到它；v 被明确删除；u 换版本。
    let mut newer = table(LAKE, "u", Some("1"), FIELDS);
    newer.version = Some("2".to_owned());
    let removed = table(LAKE, "v", Some("2"), FIELDS);
    script.put(newer.clone());
    script.remove(&path(LAKE), "v");
    script.remove(&path(LAKE), "w");
    script.set_changes(vec![ChangePage {
        items: vec![upsert(newer), delete(&removed)],
        next: None,
        watermark: Some(b"w2".to_vec()),
    }]);
    script.forget();
    let gate = hook.stop("commit", 1);
    let started = session.start_sync("delta", "d2").await?;
    gate.arrived().await;
    // 尚未切换：指针仍是旧的，但删除已经遮挡。
    let during = refs(directory, "delta").await?;
    assert_eq!(cells(&during, &names)?, [live(), masked("active"), live()]);
    assert_eq!(
        named(&during, "u")?.observation,
        named(&one, "u")?.observation
    );
    gate.release();
    let second = session.wait_sync("delta", &started.id).await?;
    assert_eq!(
        (second.state.as_str(), second.mode.as_str(), second.probes),
        ("completed", "incremental", 0)
    );
    let counts = ["namespaces", "objects", "object", "changes"].map(|name| script.count(name));
    assert_eq!(counts, [0, 0, 0, 1]);
    let two = refs(directory, "delta").await?;
    let hidden = at("unverified", Some("deleted"), 0, false, true, false);
    assert_eq!(cells(&two, &names)?, [live(), hidden, live()]);
    assert_ne!(named(&two, "u")?.observation, named(&one, "u")?.observation);
    assert_eq!(named(&two, "w")?.observation, named(&one, "w")?.observation);
    let status = session.sync_status("delta").await?;
    assert_eq!(status.blocks.get("deleted"), Some(&1));

    // 未覆盖的隔离迫使下一次走全量；全量才探测漏列与删除项。
    script.forget();
    let third = completed(&session, "delta", "d3").await?;
    assert_eq!((third.mode.as_str(), third.probes), ("full", 2));
    assert_eq!(
        (script.count("changes"), probed(&script)),
        (0, vec!["2".to_owned(), "3".to_owned()])
    );
    let absent = at("absent", Some("missing"), 1, false, false, false);
    let three = refs(directory, "delta").await?;
    assert_eq!(cells(&three, &names)?, [live(), absent.clone(), absent]);
    assert!(session.sync_status("delta").await?.blocks.is_empty());
    Ok(())
}

/// 子树消失后在探测处失败：旧描述被遮挡，合格全量才落到隔离状态。
async fn vanish(directory: &Arc<Directory>) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = Script::new(Script::capabilities(true));
    script.namespace(SALES);
    script.namespace(OPS);
    script.put(table(SALES, "s1", Some("1"), FIELDS));
    script.put(table(SALES, "s2", Some("2"), FIELDS));
    script.put(table(OPS, "o1", Some("3"), FIELDS));
    script.put(table(OPS, "o2", Some("4"), FIELDS));
    let config = instance("vanish", "stable_id", json!([LAKE]));
    enroll(directory, &config, 0, &script).await?;
    completed(&session, "vanish", "v1").await?;
    let names = ["s1", "s2", "o1", "o2"];

    script.drop_namespace(SALES);
    script.remove(&path(OPS), "o2");
    script.rule(
        "object",
        Some("4"),
        1,
        Action::Fail(ProviderError::Transient),
    );
    failed(&session, "vanish", "v2", "transient").await?;
    let broken = refs(directory, "vanish").await?;
    assert_eq!(
        cells(&broken, &names)?,
        [masked("active"), masked("active"), live(), live()]
    );
    let status = session.sync_status("vanish").await?;
    assert_eq!(
        (status.state.as_str(), status.blocks.get("subtree")),
        ("stale", Some(&1))
    );

    completed(&session, "vanish", "v3").await?;
    let healed = refs(directory, "vanish").await?;
    let lost = held("permission_denied", "subtree");
    let absent = at("absent", Some("missing"), 1, false, false, false);
    assert_eq!(
        cells(&healed, &names)?,
        [lost.clone(), lost, live(), absent]
    );
    Ok(())
}

/// 字段收缩后在后页失败：收缩的对象先被遮挡，全量后进入复核，再一次一致全量才生效。
async fn shrink(directory: &Arc<Directory>) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = Script::new(Script::capabilities(true));
    script.namespace(LAKE);
    for (name, id) in [("f", "1"), ("g", "2"), ("h", "3")] {
        script.put(table(LAKE, name, Some(id), FIELDS));
    }
    let config = instance("shrink", "stable_id", json!([LAKE]));
    enroll(directory, &config, 0, &script).await?;
    completed(&session, "shrink", "s1").await?;
    let one = refs(directory, "shrink").await?;
    let names = ["f", "g", "h"];

    let mut narrow = table(LAKE, "f", Some("1"), &[("k", "STRING")]);
    narrow.visibility = Visibility::Partial;
    let page = Raw::Objects(Page {
        items: vec![narrow.clone(), table(LAKE, "g", Some("2"), FIELDS)],
        next: Some(offset(2)),
    });
    script.rule("objects", None, 1, Action::reply(page));
    script.rule("objects", None, 1, Action::Fail(ProviderError::Transient));
    failed(&session, "shrink", "s2", "transient").await?;
    let broken = refs(directory, "shrink").await?;
    assert_eq!(cells(&broken, &names)?, [masked("active"), live(), live()]);
    assert_eq!(
        session.sync_status("shrink").await?.blocks.get("shrunk"),
        Some(&1)
    );

    // 取消也不能解除。
    let gate = Gate::new();
    script.rule("objects", None, 1, Action::Pause(Arc::clone(&gate)));
    let started = session.start_sync("shrink", "s3").await?;
    gate.arrived().await;
    session.cancel_sync("shrink", &started.id).await?;
    gate.release();
    assert!(!named(&refs(directory, "shrink").await?, "f")?.visible);

    script.remove(&path(LAKE), "f");
    script.remove(&path(LAKE), "g");
    script.remove(&path(LAKE), "h");
    script.put(narrow);
    script.put(table(LAKE, "g", Some("2"), FIELDS));
    script.put(table(LAKE, "h", Some("3"), FIELDS));
    completed(&session, "shrink", "s4").await?;
    let review = refs(directory, "shrink").await?;
    assert_eq!(
        cells(&review, &names)?,
        [held("review", "shrunk"), live(), live()]
    );
    assert_eq!(
        named(&review, "f")?.observation,
        named(&one, "f")?.observation
    );

    completed(&session, "shrink", "s5").await?;
    let accepted = refs(directory, "shrink").await?;
    assert_eq!(cells(&accepted, &names)?, vec![live(); 3]);
    let narrowed = named(&accepted, "f")?;
    assert_ne!(narrowed.observation, named(&one, "f")?.observation);
    assert_eq!(narrowed.ref_no, named(&one, "f")?.ref_no);
    let payload: Value = serde_json::from_str(narrowed.payload.as_deref().unwrap_or_default())?;
    assert_eq!(payload["fields"].as_array().map(Vec::len), Some(1));
    Ok(())
}

/// 根被拒与凭据失效：实例不可信，旧描述全部遮挡，暂时失败不能解除，合格全量恢复。
async fn distrust(directory: &Arc<Directory>) -> TestResult {
    let session = directory.session(TOKEN)?;
    for (id, error, category) in [
        ("root", ProviderError::PermissionDenied, "permission_denied"),
        ("secret", ProviderError::Auth, "auth"),
    ] {
        let script = Script::new(Script::capabilities(true));
        script.namespace(LAKE);
        for (name, key) in [("y1", "1"), ("y2", "2"), ("y3", "3")] {
            script.put(table(LAKE, name, Some(key), FIELDS));
        }
        let config = instance(id, "stable_id", json!([LAKE]));
        enroll(directory, &config, 0, &script).await?;
        completed(&session, id, "t1").await?;
        let one = refs(directory, id).await?;

        // 根被拒发生在第一页；凭据在第二页失效。
        if error == ProviderError::Auth {
            let page = Raw::Objects(Page {
                items: vec![
                    table(LAKE, "y1", Some("1"), FIELDS),
                    table(LAKE, "y2", Some("2"), FIELDS),
                ],
                next: Some(offset(2)),
            });
            script.rule("objects", None, 1, Action::reply(page));
        }
        script.rule("objects", Some(&target(LAKE)), 1, Action::Fail(error));
        failed(&session, id, "t2", category).await?;
        script.rule("objects", None, 1, Action::Fail(ProviderError::Transient));
        failed(&session, id, "t3", "transient").await?;
        let status = session.sync_status(id).await?;
        assert_eq!(status.state, "untrusted", "{id}");
        assert_eq!(status.blocks.get(category), Some(&1), "{id}");
        let hidden = refs(directory, id).await?;
        assert_eq!(hidden.len(), 3, "{id}");
        for (old, new) in one.iter().zip(&hidden) {
            assert_eq!(cell(new), masked("unverified"), "{id}");
            assert_eq!((new.ref_no, new.observation), (old.ref_no, old.observation));
            assert_eq!(new.payload, None, "{id}");
        }
        completed(&session, id, "t4").await?;
        assert_eq!(refs(directory, id).await?, one, "{id}");
        assert_eq!(session.sync_status(id).await?.state, "fresh", "{id}");
    }
    Ok(())
}

/// 同名换 ID 后取消：旧引用被遮挡；全量后旧引用转为身份已变，新身份另建引用；
/// 旧 ID 再现时旧引用保留为历史，新引用需复核；改名沿用引用号。
async fn swap(directory: &Arc<Directory>, hook: &Hook) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = Script::new(Script::capabilities(true));
    script.namespace(LAKE);
    for (name, id) in [("x", "10"), ("y", "20"), ("z", "30")] {
        script.put(table(LAKE, name, Some(id), FIELDS));
    }
    let config = instance("swap", "stable_id", json!([LAKE]));
    enroll(directory, &config, 0, &script).await?;
    completed(&session, "swap", "w1").await?;
    let one = refs(directory, "swap").await?;
    let old = keyed(&one, "10")?.clone();

    script.put(table(LAKE, "x", Some("11"), FIELDS));
    script.remove(&path(LAKE), "y");
    let gate = Gate::new();
    script.rule("object", Some("20"), 1, Action::Pause(Arc::clone(&gate)));
    let stopped = hook.count("stopped");
    let started = session.start_sync("swap", "w2").await?;
    gate.arrived().await;
    let cancelled = session.cancel_sync("swap", &started.id).await?;
    assert_eq!(cancelled.state, "cancelled");
    gate.release();
    hook.wait("stopped", stopped + 1).await;
    let broken = refs(directory, "swap").await?;
    assert_eq!(broken.len(), 3);
    assert_eq!(cell(keyed(&broken, "10")?), masked("active"));
    assert_eq!(cell(keyed(&broken, "20")?), masked("active"));
    assert_eq!(cell(keyed(&broken, "30")?), live());
    let blocks = session.sync_status("swap").await?.blocks;
    assert_eq!(
        (blocks.get("identity_changed"), blocks.get("inflight")),
        (Some(&1), Some(&1))
    );

    completed(&session, "swap", "w3").await?;
    let three = refs(directory, "swap").await?;
    assert_eq!(three.len(), 4);
    let replaced = keyed(&three, "10")?;
    assert_eq!(cell(replaced), held("identity_changed", "replaced"));
    assert_eq!(
        (replaced.ref_no, replaced.observation),
        (old.ref_no, old.observation)
    );
    let fresh = keyed(&three, "11")?.clone();
    assert_eq!(cell(&fresh), live());
    assert!(fresh.ref_no > old.ref_no);
    let absent = at("absent", Some("missing"), 1, false, false, false);
    assert_eq!(cell(keyed(&three, "20")?), absent);

    // 新对象改名为 x2，旧 ID 10 以原名再现。
    script.remove(&path(LAKE), "x");
    script.put(table(LAKE, "x2", Some("11"), FIELDS));
    script.put(table(LAKE, "x", Some("10"), FIELDS));
    completed(&session, "swap", "w4").await?;
    let four = refs(directory, "swap").await?;
    assert_eq!(four.len(), 5);
    let history: Vec<&ExternalRef> = four.iter().filter(|item| item.replaced).collect();
    assert_eq!(history.len(), 1);
    assert_eq!(
        (
            history[0].ref_no,
            history[0].state.as_str(),
            history[0].visible
        ),
        (old.ref_no, "identity_changed", false)
    );
    let again = keyed(&four, "10")?;
    assert_eq!(cell(again), held("review", "recreated"));
    assert_eq!(again.observation, None);
    assert!(again.ref_no > fresh.ref_no);
    let renamed = keyed(&four, "11")?;
    assert_eq!(cell(renamed), live());
    assert_eq!(
        (renamed.ref_no, renamed.name.as_str()),
        (fresh.ref_no, "x2")
    );
    assert_ne!(renamed.observation, fresh.observation);

    completed(&session, "swap", "w5").await?;
    let five = refs(directory, "swap").await?;
    let settled = keyed(&five, "10")?;
    assert_eq!(cell(settled), live());
    assert_eq!(settled.ref_no, again.ref_no);
    assert!(settled.observation.is_some());
    assert_eq!(five.iter().filter(|item| item.replaced).count(), 1);
    Ok(())
}

/// 范围缩小再扩大：升代先遮挡全部，失败不解除；缩小后出范围，扩大后重入并沿用。
async fn scope(directory: &Arc<Directory>) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = Script::new(Script::capabilities(true));
    script.namespace(&["lake", "a"]);
    script.namespace(&["lake", "b"]);
    script.put(table(&["lake", "a"], "a1", Some("1"), FIELDS));
    script.put(table(&["lake", "b"], "b1", Some("2"), FIELDS));
    let wide = instance("scope", "stable_id", json!([LAKE]));
    let narrow = instance("scope", "stable_id", json!([["lake", "a"]]));
    assert_eq!(enroll(directory, &wide, 0, &script).await?, 1);
    completed(&session, "scope", "c1").await?;
    let one = refs(directory, "scope").await?;
    let names = ["a1", "b1"];

    assert_eq!(enroll(directory, &narrow, 1, &script).await?, 2);
    let status = session.sync_status("scope").await?;
    assert_eq!((status.state.as_str(), status.generation), ("untrusted", 2));
    assert_eq!(status.blocks.get("generation"), Some(&1));
    script.rule("objects", None, 1, Action::Fail(ProviderError::Transient));
    failed(&session, "scope", "c2", "transient").await?;
    let hidden = refs(directory, "scope").await?;
    assert_eq!(cells(&hidden, &names)?, vec![masked("unverified"); 2]);

    completed(&session, "scope", "c3").await?;
    let two = refs(directory, "scope").await?;
    assert_eq!(
        cells(&two, &names)?,
        [live(), held("out_of_scope", "scope")]
    );

    assert_eq!(enroll(directory, &wide, 2, &script).await?, 3);
    assert!(
        refs(directory, "scope")
            .await?
            .iter()
            .all(|item| !item.visible)
    );
    completed(&session, "scope", "c4").await?;
    let three = refs(directory, "scope").await?;
    assert_eq!(cells(&three, &names)?, vec![live(); 2]);
    for name in names {
        let (old, new) = (named(&one, name)?, named(&three, name)?);
        assert_eq!((new.ref_no, new.observation), (old.ref_no, old.observation));
    }
    Ok(())
}

/// 名称模式：删除后同名重建不恢复旧引用，墓碑保留，新引用复核一轮。
async fn rebuilt(directory: &Arc<Directory>) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = Script::new(Script::capabilities(false));
    script.namespace(LAKE);
    script.put(table(LAKE, "n", None, FIELDS));
    script.put(table(LAKE, "m", None, FIELDS));
    let config = instance("rebuilt", "name", json!([LAKE]));
    enroll(directory, &config, 0, &script).await?;
    completed(&session, "rebuilt", "n1").await?;
    let old = named(&refs(directory, "rebuilt").await?, "n")?.clone();
    script.remove(&path(LAKE), "n");
    completed(&session, "rebuilt", "n2").await?;
    completed(&session, "rebuilt", "n3").await?;
    let gone = at("deleted", Some("confirmed"), 2, true, false, false);
    assert_eq!(cell(named(&refs(directory, "rebuilt").await?, "n")?), gone);

    script.put(table(LAKE, "n", None, FIELDS));
    completed(&session, "rebuilt", "n4").await?;
    let four = refs(directory, "rebuilt").await?;
    assert_eq!(four.len(), 3);
    let tomb: Vec<&ExternalRef> = four.iter().filter(|item| item.replaced).collect();
    assert_eq!(tomb.len(), 1);
    assert_eq!(
        (
            tomb[0].ref_no,
            tomb[0].state.as_str(),
            tomb[0].tombstone,
            tomb[0].visible
        ),
        (old.ref_no, "deleted", true, false)
    );
    let fresh = named(&four, "n")?.clone();
    assert_eq!(cell(&fresh), held("review", "recreated"));
    assert!(fresh.ref_no > old.ref_no);

    completed(&session, "rebuilt", "n5").await?;
    let five = refs(directory, "rebuilt").await?;
    let settled = named(&five, "n")?;
    assert_eq!(cell(settled), live());
    assert_eq!(settled.ref_no, fresh.ref_no);
    assert_eq!(
        five.iter()
            .filter(|item| item.replaced && item.tombstone)
            .count(),
        1
    );
    assert_eq!(cell(named(&five, "m")?), live());
    Ok(())
}

/// 稳定 ID 能力消失：不可信；改用名称模式升代后，旧引用标为身份方案已变，新身份另建。
async fn scheme(directory: &Arc<Directory>) -> TestResult {
    let session = directory.session(TOKEN)?;
    let script = Script::new(Script::capabilities(true));
    script.namespace(LAKE);
    script.put(table(LAKE, "t1", Some("1"), FIELDS));
    script.put(table(LAKE, "t2", Some("2"), FIELDS));
    let stable = instance("scheme", "stable_id", json!([LAKE]));
    enroll(directory, &stable, 0, &script).await?;
    completed(&session, "scheme", "m1").await?;
    let one = refs(directory, "scheme").await?;

    script.set_capabilities(Script::capabilities(false));
    failed(&session, "scheme", "m2", "unsupported").await?;
    let status = session.sync_status("scheme").await?;
    assert_eq!(status.state, "untrusted");
    let hidden = refs(directory, "scheme").await?;
    assert!(hidden.iter().all(|item| cell(item) == masked("unverified")));

    script.put(table(LAKE, "t1", None, FIELDS));
    script.put(table(LAKE, "t2", None, FIELDS));
    let name = instance("scheme", "name", json!([LAKE]));
    assert_eq!(enroll(directory, &name, 1, &script).await?, 2);
    completed(&session, "scheme", "m3").await?;
    let three = refs(directory, "scheme").await?;
    assert_eq!(three.len(), 4);
    for old in &one {
        let same: Vec<&ExternalRef> = three.iter().filter(|item| item.name == old.name).collect();
        assert_eq!(same.len(), 2, "{three:?}");
        let (kept, fresh) = (same[0], same[1]);
        assert_eq!(cell(kept), held("identity_changed", "scheme"));
        assert_eq!(
            (kept.ref_no, kept.observation),
            (old.ref_no, old.observation)
        );
        assert_eq!(cell(fresh), live());
        assert_ne!(fresh.identity, old.identity);
    }
    Ok(())
}

/// 本地表的内容摘要，以及服务角色在这些表上的写权限数。
async fn local(owner: &Client) -> TestResult<(String, i64)> {
    let tables: Vec<String> = TABLES.iter().map(|name| (*name).to_owned()).collect();
    let rows = owner
        .query(
            "SELECT c.relname::text,
                 has_table_privilege('catalog_test', c.oid, 'INSERT')
                 OR has_table_privilege('catalog_test', c.oid, 'UPDATE')
                 OR has_table_privilege('catalog_test', c.oid, 'DELETE')
                 OR has_table_privilege('catalog_test', c.oid, 'TRUNCATE')
             FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace
             WHERE n.nspname='metric' AND c.relkind='r' AND c.relname <> ALL($1::text[])
             ORDER BY 1",
            &[&tables],
        )
        .await?;
    let mut parts = Vec::new();
    let mut writable = 0;
    for row in &rows {
        let name: String = row.try_get(0)?;
        writable += i64::from(row.try_get::<_, bool>(1)?);
        let sql = format!(
            "SELECT md5(COALESCE(string_agg(t::text, '|' ORDER BY t::text), ''))
             FROM metric.{name} t"
        );
        parts.push(format!("{name}:{}", value::<String>(owner, &sql).await?));
    }
    assert!(parts.len() > 5, "{parts:?}");
    Ok((parts.join(","), writable))
}

pub fn run() -> TestResult {
    let fixture = Fixture::new()?;
    let directory = fixture.directory()?;
    let hook = Hook::new();
    directory.sync_hook(Some(hook.clone()));
    runtime()?.block_on(async {
        let owner = fixture.owner().await?;
        let before = local(&owner).await?;
        assert_eq!(before.1, 0);
        matrix(&directory, &owner).await?;
        probes(&directory).await?;
        deletion(&directory, &owner).await?;
        delta(&directory, &hook).await?;
        vanish(&directory).await?;
        shrink(&directory).await?;
        distrust(&directory).await?;
        swap(&directory, &hook).await?;
        scope(&directory).await?;
        rebuilt(&directory).await?;
        scheme(&directory).await?;
        // 同步只写附加表：本地对象、发布与绑定逐表不变。
        assert_eq!(local(&owner).await?, before);
        Ok(())
    })
}
