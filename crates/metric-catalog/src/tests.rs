use super::*;
use serde_json::{Value, json};

mod domain;
mod evolution;
mod provider;

#[test]
fn object_grants() -> Result<(), Error> {
    let mut config = configuration();
    let id = "daffbeef-1234-4567-89ab-012345678901";
    let grant = json!({"id":id,"describe":true});
    for invalid in [
        json!([grant, grant]),
        json!([{"id":id,"history":true}]),
        json!([{"id":"invalid","discover":true}]),
        json!([{"id":id.to_uppercase(),"discover":true}]),
        json!([{"id":uuid::Uuid::nil().to_string(),"discover":true}]),
        json!([{"id":id,"discover":true,"read":true}]),
    ] {
        config["identities"][0]["access"] = json!({"objects":invalid});
        assert!(matches!(
            Directory::new(&config.to_string(), "secret"),
            Err(Error::Invalid)
        ));
    }
    config["identities"][0]["access"] = json!({"objects":[grant]});
    let directory = Directory::new(&config.to_string(), "secret")?;
    assert_eq!(
        directory.authenticate(TOKEN)?.model("sales"),
        Err(Error::NotAuthorized)
    );
    Ok(())
}

#[test]
fn registry_contract_validation() -> Result<(), Error> {
    let config: Config = serde_json::from_value(configuration()).map_err(|_| Error::Invalid)?;
    let mut table = config
        .sources
        .into_iter()
        .next()
        .ok_or(Error::Invalid)?
        .table;
    assert!(metric_compiler::validate_table(&table).is_ok());
    table.columns[0].data_type = "unknown".into();
    assert!(metric_compiler::validate_table(&table).is_err());
    table.columns.clear();
    assert!(metric_compiler::validate_table(&table).is_err());
    Ok(())
}

const TOKEN: &str = "01234567890123456789012345678901";

#[tokio::test]
async fn database_address() -> Result<(), Error> {
    let mut config = configuration();
    config["database"]["host"] = json!("192.168.1.17");
    let raw = config.to_string();
    assert!(matches!(
        Directory::new(&raw, "secret"),
        Err(Error::Invalid)
    ));
    let directory =
        Directory::configured(&raw, "secret", &mut metric_db_host::Resolver::private()).await?;
    assert_eq!(
        directory.database.get_hosts(),
        &[tokio_postgres::config::Host::Tcp("192.168.1.17".into())]
    );
    assert_eq!(directory.database.get_ports(), &[5432]);
    config["database"]["host"] = json!("203.0.113.1");
    assert!(matches!(
        Directory::configured(
            &config.to_string(),
            "secret",
            &mut metric_db_host::Resolver::private()
        )
        .await,
        Err(Error::Invalid)
    ));
    Ok(())
}

fn configuration() -> Value {
    json!({
        "database":{"port":5432,"user":"metric","dbname":"metric"},
        "sources":[{"workspace":"shop","id":"source","version":1,
            "table":{"name":"sales","columns":[{"name":"amount","type":"int64","nullable":true}]}}],
        "identities":[{"workspace":"shop","actor":"writer","token":TOKEN,"write":true,"sources":["source"]}]
    })
}

fn draft() -> Value {
    json!({
        "name":"sales_metrics","expected_head":0,
        "definition":"version: 0.1\nsource: SELECT amount FROM sales\nmeasures: [{name: revenue, expr: SUM(amount)}]\n",
        "sources":[{"id":"source","version":1}],
        "queries":[{"name":"total","sql":"SELECT MEASURE(revenue) AS total FROM sales_metrics"}]
    })
}

#[test]
fn model_access() -> Result<(), Error> {
    let mut config = configuration();
    for invalid in [
        Value::Null,
        json!({"models":["bad.name"]}),
        json!({"admin":true}),
    ] {
        config["identities"][0]["access"] = invalid;
        assert!(matches!(
            Directory::new(&config.to_string(), "secret"),
            Err(Error::Invalid)
        ));
    }
    config["identities"][0]["access"] = json!({"models":["sales_metrics"]});
    let directory = Directory::new(&config.to_string(), "secret")?;
    let actor = directory.authenticate(TOKEN)?;
    assert_eq!(actor.model("sales_metrics"), Ok(()));
    assert_eq!(actor.definition("sales_metrics"), Err(Error::Forbidden));
    assert_eq!(actor.model("other"), Err(Error::NotAuthorized));
    // 新端点专用 helper：不可见模型转成内部可区分信号，现有路径不变。
    assert_eq!(actor.hidden_model("other"), Err(Error::HiddenNotFound));
    assert_eq!(actor.hidden_model("sales_metrics"), Ok(()));
    assert_eq!(actor.definition("sales_metrics"), Err(Error::Forbidden));
    assert!(
        !actor.managed.cancel_others
            && !actor.managed.recover
            && !actor.managed.audit
            && !actor.managed.revoke
    );
    Ok(())
}

#[test]
fn temporary_sql_access() -> Result<(), Error> {
    let deployment = Deployment::new(
        "shop".into(),
        "source".into(),
        1,
        BTreeMap::from([(1, vec![0; 32])]),
    )?;
    let mut config = configuration();
    config["identities"][0]["access"] = json!({"models":["sales_metrics"]});
    let sql = br#"{"sql":"SELECT MEASURE(revenue) AS total FROM sales_metrics"}"#;
    for grants in [
        json!({}),
        json!({"execute":true}),
        json!({"sql":true}),
        json!({"execute":true,"dynamic_sql":true}),
        json!({"sql":true,"dynamic_sql":true}),
    ] {
        config["identities"][0]["managed"] = grants;
        let session = Arc::new(Directory::new(&config.to_string(), "secret")?).session(TOKEN)?;
        assert_eq!(session.capabilities(&deployment)?["sql"], false);
        assert!(matches!(
            session.authorize_sql(&deployment, sql),
            Err(Error::Forbidden)
        ));
    }
    config["identities"][0]["managed"] = json!({"execute":true,"sql":true});
    let session = Arc::new(Directory::new(&config.to_string(), "secret")?).session(TOKEN)?;
    assert_eq!(
        session.capabilities(&deployment)?,
        json!({"workspace":"shop","read":false,
        "discover":false,"execute":true,"sql":true})
    );
    session.authorize_sql(&deployment, sql)?;
    assert!(matches!(
        session.authorize_query(&deployment, sql),
        Err(Error::Invalid)
    ));
    for (body, error) in [
        (
            json!({"sql":"SELECT region FROM unknown"}),
            Error::NotAuthorized,
        ),
        (
            json!({"sql":"SELECT region FROM lab.table_name"}),
            Error::InvalidSql,
        ),
        (
            json!({"sql":"SELECT region FROM sales_metrics","model":"sales_metrics"}),
            Error::Invalid,
        ),
        (json!({"sql":"a".repeat(16385)}), Error::TooLarge),
    ] {
        assert_eq!(
            session
                .authorize_sql(&deployment, body.to_string().as_bytes())
                .err(),
            Some(error)
        );
    }
    Ok(())
}

#[test]
fn change_check() -> Result<(), Error> {
    let mut config = configuration();
    let sources = config["sources"].as_array_mut().ok_or(Error::Invalid)?;
    for (version, tag, nullable) in [
        (2, "int64", false),
        (3, "decimal(12,2)", true),
        (4, "decimal(14,2)", true),
    ] {
        sources.push(json!({"workspace":"shop","id":"source","version":version,
            "table":{"name":"sales","columns":[{"name":"amount","type":tag,"nullable":nullable}]}}));
    }
    let directory = Directory::new(&config.to_string(), "secret")?;
    let actor = directory.authenticate(TOKEN)?;
    let parse = |body: &Value| Draft::parse(body.to_string().as_bytes());
    let compare = |base: &Value, next: &Value| {
        let previous = directory.snapshot(actor, parse(base)?)?;
        let mut candidate = directory.prepare(actor, parse(next)?)?;
        let report = previous.compare(&mut candidate)?;
        serde_json::to_value(report).map_err(|_| Error::Unavailable)
    };
    let mut base = draft();
    base["definition"] = json!(
        "version: 0.1\nsource: sales\ndimensions: [{name: unused, expr: amount}]\nmeasures: [{name: revenue, expr: SUM(amount)}]\n"
    );
    let mut simple = draft();
    simple["definition"] =
        json!("version: 0.1\nsource: sales\nmeasures: [{name: revenue, expr: SUM(amount)}]\n");
    assert_eq!(compare(&simple, &base)?["verdict"], "compatible");
    assert_eq!(compare(&base, &draft())?["verdict"], "breaking");
    let mut changed = base.clone();
    changed["definition"] = json!(
        base["definition"]
            .as_str()
            .ok_or(Error::Invalid)?
            .replace("source: sales", "source: sales\nfilter: amount > 0")
    );
    let review = compare(&base, &changed)?;
    assert_eq!(review["verdict"], "review");
    assert_eq!(review["affected_queries"][0]["name"], "total");
    changed = base.clone();
    changed["sources"][0]["version"] = json!(2);
    assert_eq!(compare(&base, &changed)?["verdict"], "breaking");
    base["sources"][0]["version"] = json!(3);
    changed["sources"][0]["version"] = json!(4);
    assert_eq!(compare(&base, &changed)?["verdict"], "breaking");
    changed = draft();
    changed["definition"] =
        json!("version: 0.1\nsource: sales\nmeasures: [{name: renamed, expr: SUM(amount)}]\n");
    let report = compare(&draft(), &changed)?;
    assert_eq!(report["verdict"], "breaking");
    assert_eq!(report["affected_queries"][0]["old_sql_valid"], false);
    assert_eq!(
        report["affected_queries"][0]["path"],
        json!(["query/total", "query/total/output/total", "measure/revenue"])
    );
    changed["queries"] = json!([]);
    assert_eq!(compare(&draft(), &changed)?["verdict"], "breaking");
    for invalid in [
        json!(["a", 1, "total"]),
        json!({"model":"a","revision":0,"query":"total"}),
        json!({"workspace":"x","model":"a","revision":1,"query":"total"}),
    ] {
        changed["sources"][0]["upstream"] = invalid;
        assert!(matches!(parse(&changed), Err(Error::Invalid)));
    }
    Ok(())
}

#[test]
fn validates_snapshot() -> Result<(), Error> {
    let mut config = configuration();
    config["sources"]
        .as_array_mut()
        .ok_or(Error::Invalid)?
        .push(json!({
            "workspace":"shop","id":"extra","version":2,
            "table":{"name":"other","columns":[{"name":"amount","type":"int64","nullable":true}]}
        }));
    config["identities"][0]["sources"] = json!(["source", "extra"]);
    let service = Directory::new(&config.to_string(), "secret")?;
    let principal = service.authenticate(TOKEN)?;
    let build =
        |value: Value| service.snapshot(principal, Draft::parse(value.to_string().as_bytes())?);
    let snapshot = build(draft())?;
    assert_eq!(snapshot.queries[0].schema[0].name, "total");
    assert_eq!(snapshot.catalog.tables[0].name, "sales");
    let mut empty = draft();
    empty["queries"] = json!([]);
    assert!(build(empty)?.queries.is_empty());
    let mut bad = draft();
    bad["queries"][0]["sql"] = json!("SELECT MEASURE(missing) AS total FROM sales_metrics");
    assert!(matches!(build(bad), Err(Error::Model)));
    let mut extra = draft();
    extra["sources"]
        .as_array_mut()
        .ok_or(Error::Invalid)?
        .push(json!({"id":"extra","version":2}));
    let mut union = extra.clone();
    union["definition"] = json!(
        "version: 0.1\nsource: SELECT amount FROM sales UNION ALL SELECT amount FROM other\nmeasures: [{name: revenue, expr: SUM(amount)}]\n"
    );
    assert_eq!(build(union)?.catalog.tables.len(), 2);
    assert!(matches!(build(extra), Err(Error::Model)));
    let mut bad = draft();
    bad["sources"][0]["version"] = json!(2);
    assert!(matches!(build(bad), Err(Error::Model)));
    let mut unknown = draft();
    unknown["actor"] = json!("attacker");
    assert!(matches!(build(unknown), Err(Error::Invalid)));
    let mut duplicate = draft();
    let query = duplicate["queries"][0].clone();
    duplicate["queries"]
        .as_array_mut()
        .ok_or(Error::Invalid)?
        .push(query);
    assert!(matches!(build(duplicate), Err(Error::Invalid)));
    let mut large = draft();
    large["queries"][0]["sql"] = json!(" ".repeat(16 * 1024 + 1));
    assert!(matches!(build(large), Err(Error::Model)));
    let mut positional = draft();
    positional["sources"] = json!([["source", 1]]);
    assert!(matches!(build(positional), Err(Error::Invalid)));
    assert!(matches!(
        Draft::parse(&vec![0; MAX_REQUEST_BYTES + 1]),
        Err(Error::TooLarge)
    ));
    Ok(())
}

#[test]
fn restricts_access() -> Result<(), Error> {
    let mut config = configuration();
    config["identities"][0]["sources"] = json!([]);
    let service = Directory::new(&config.to_string(), "secret")?;
    assert!(matches!(
        service.authenticate("wrong"),
        Err(Error::Unauthorized)
    ));
    let input = Draft::parse(draft().to_string().as_bytes())?;
    assert!(matches!(
        service.snapshot(service.authenticate(TOKEN)?, input),
        Err(Error::Forbidden)
    ));
    let duplicate = config["identities"][0].clone();
    config["identities"]
        .as_array_mut()
        .ok_or(Error::Invalid)?
        .push(duplicate);
    assert!(matches!(
        Directory::new(&config.to_string(), "secret"),
        Err(Error::Invalid)
    ));
    config["identities"][0]["token"] = json!("short");
    assert!(matches!(
        Directory::new(&config.to_string(), "secret"),
        Err(Error::Invalid)
    ));
    Ok(())
}

#[test]
fn audit_reason_mapping() {
    let cases = [
        (
            Reason::InvalidRequest,
            "rejected",
            "validation",
            "invalid_request",
        ),
        (
            Reason::SemanticInvalid,
            "rejected",
            "validation",
            "semantic_invalid",
        ),
        (
            Reason::RequestTooLarge,
            "rejected",
            "validation",
            "request_too_large",
        ),
        (
            Reason::CredentialInvalid,
            "unauthenticated",
            "authn",
            "credential_invalid",
        ),
        (Reason::Forbidden, "denied", "authz", "forbidden"),
        (Reason::NotAuthorized, "denied", "authz", "not_authorized"),
        (
            Reason::PolicyBlocked,
            "rejected",
            "validation",
            "policy_blocked",
        ),
        (
            Reason::PolicyInvalidRequest,
            "rejected",
            "validation",
            "policy_invalid_request",
        ),
        (
            Reason::PolicyRejected(metric_compiler::backend::Reason::ReadBlocked),
            "rejected",
            "validation",
            "ReadBlocked",
        ),
        (
            Reason::PolicySchema,
            "rejected",
            "validation",
            "policy_schema",
        ),
        (
            Reason::LifecycleBlocked,
            "rejected",
            "state",
            "lifecycle_blocked",
        ),
        (Reason::NotFound, "rejected", "state", "not_found"),
        (Reason::InvalidState, "rejected", "state", "invalid_state"),
        (Reason::Conflict, "rejected", "state", "conflict"),
        (
            Reason::ReaderRowLimit,
            "failed",
            "execution",
            "reader_row_limit",
        ),
        (
            Reason::ReaderByteLimit,
            "failed",
            "execution",
            "reader_byte_limit",
        ),
        (
            Reason::ResponseByteLimit,
            "rejected",
            "validation",
            "response_byte_limit",
        ),
        (
            Reason::BackendFailed,
            "failed",
            "execution",
            "backend_failed",
        ),
        (
            Reason::CatalogUnavailable,
            "failed",
            "execution",
            "catalog_unavailable",
        ),
        (Reason::Timeout, "timeout", "execution", "timeout"),
        (Reason::Cancelled, "cancelled", "execution", "cancelled"),
    ];
    for (reason, outcome, class, label) in cases {
        assert_eq!(reason.outcome(), outcome, "{reason:?}");
        assert_eq!(reason.error_class(), class, "{reason:?}");
        assert_eq!(reason.label(), label, "{reason:?}");
        assert_eq!(
            reason.audit("CODE"),
            format!("{outcome}:{class}:{label}:CODE"),
            "{reason:?}"
        );
    }
    assert_eq!(
        Reason::NotAuthorized.audit("NOT_FOUND"),
        "denied:authz:not_authorized:NOT_FOUND"
    );
    assert_eq!(
        Reason::NotFound.audit("NOT_FOUND"),
        "rejected:state:not_found:NOT_FOUND"
    );
    assert_eq!(
        Reason::InvalidState.audit("NOT_FOUND"),
        "rejected:state:invalid_state:NOT_FOUND"
    );
    for (error, reason) in [
        (Error::NotAuthorized, Reason::NotAuthorized),
        (Error::HiddenNotFound, Reason::NotAuthorized),
        (Error::Retired, Reason::InvalidState),
        (Error::Policy(Reason::PolicyBlocked), Reason::PolicyBlocked),
        (
            Error::Policy(Reason::PolicyRejected(
                metric_compiler::backend::Reason::ReadBlocked,
            )),
            Reason::PolicyRejected(metric_compiler::backend::Reason::ReadBlocked),
        ),
    ] {
        assert_eq!(error.reason(), reason);
    }
}
