use super::*;
use serde_json::{Value, json};

const TOKEN: &str = "01234567890123456789012345678901";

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
