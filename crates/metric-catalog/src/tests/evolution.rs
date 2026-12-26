use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::store::managed::evolution::{Target, difference};
use crate::{Directory, Draft, Error, Snapshot};

fn column(name: &str, native: &str, mapped: &str, nullable: bool, key: bool) -> Value {
    json!({"name":name,"native_type":native,"type":mapped,"precision":null,"scale":null,
        "nullable":nullable,"key":key,"extra":""})
}

fn contract(model: &str, columns: Vec<Value>) -> Value {
    json!({"name":"sales","connection":"warehouse","path":["internal","readonly_lab","sale_detail"],
        "database_id":11,"table_id":22,"model":model,"columns":columns})
}

fn plain(columns: &[(&str, &str, bool)]) -> Value {
    let columns: Vec<_> = columns
        .iter()
        .map(|(name, tag, nullable)| json!({"name":name,"type":tag,"nullable":nullable}))
        .collect();
    json!({"name":"sales","columns":columns})
}

const BASE: &[(&str, &str, bool)] = &[
    ("bucket", "int64", true),
    ("qty", "int64", true),
    ("buyer", "int64", true),
];

fn snapshot(filter: &str) -> Result<Snapshot, Error> {
    let config = json!({
        "database":{"port":5432,"user":"metric","dbname":"metric"},
        "sources":[{"workspace":"shop","id":"source","version":1,"table":plain(BASE)}],
        "identities":[{"workspace":"shop","actor":"writer","token":super::TOKEN,"write":true,"sources":["source"]}]
    });
    let directory = Directory::new(&config.to_string(), "secret")?;
    let draft = json!({
        "name":"sales_metrics","expected_head":0,
        "definition":format!("version: 0.1\nsource: sales\n{filter}dimensions: [{{name: bucket, expr: bucket}}]\nmeasures: [{{name: units, expr: SUM(qty)}}, {{name: buyers, expr: COUNT(DISTINCT buyer)}}]\n"),
        "sources":[{"id":"source","version":1}],
        "queries":[
            {"name":"reach","sql":"SELECT MEASURE(buyers) AS n FROM sales_metrics"},
            {"name":"regional","sql":"SELECT bucket, MEASURE(units) AS total FROM sales_metrics GROUP BY bucket"}
        ]
    });
    directory.snapshot(
        directory.authenticate(super::TOKEN)?,
        Draft::parse(draft.to_string().as_bytes())?,
    )
}

fn assess(model: &Snapshot, after: &Value) -> Result<Value, Error> {
    let delta = difference(&plain(BASE), after)?;
    model.impact(
        0,
        Some(Target {
            version: 2,
            contract: after,
            impacting: &delta.impacting,
        }),
    )
}

#[test]
fn table_evolution() -> Result<(), Error> {
    let before = contract(
        "DUP_KEYS",
        vec![
            column("bucket", "bigint", "int64", true, true),
            column("qty", "bigint", "int64", true, false),
            column("buyer", "bigint", "int64", true, false),
            column("note", "varchar(10)", "unsupported", true, false),
        ],
    );
    let after = contract(
        "DUP_KEYS",
        vec![
            column("bucket", "bigint", "int64", true, true),
            column("qty", "bigint", "int64", true, false),
            column("note", "varchar(20)", "unsupported", true, false),
            column("units", "bigint", "int64", true, false),
        ],
    );
    let delta = difference(&before, &after)?;
    assert!(!delta.table_changed);
    assert_eq!(
        json!(delta.changes),
        json!([
            {"column":"buyer","change":"removed","before":{"ordinal":2,"type":"int64","nullable":true}},
            {"column":"note","change":"changed","attributes":["physical"],
             "before":{"ordinal":3,"type":"unsupported","nullable":true},
             "after":{"ordinal":2,"type":"unsupported","nullable":true}},
            {"column":"units","change":"added","after":{"ordinal":3,"type":"int64","nullable":true}}
        ])
    );
    assert_eq!(
        delta.impacting,
        BTreeSet::from(["buyer".to_owned(), "note".to_owned()])
    );
    assert!(!json!(delta.changes).to_string().contains("varchar"));

    let swapped = contract(
        "UNIQUE_KEYS",
        vec![
            column("qty", "decimal(12,2)", "decimal(12,2)", false, false),
            column("bucket", "bigint", "int64", true, true),
        ],
    );
    let narrow = contract(
        "DUP_KEYS",
        vec![
            column("bucket", "bigint", "int64", true, true),
            column("qty", "bigint", "int64", true, false),
        ],
    );
    let delta = difference(&narrow, &swapped)?;
    assert!(delta.table_changed);
    assert_eq!(
        json!(delta.changes),
        json!([
            {"column":"bucket","change":"changed","attributes":["ordinal"],
             "before":{"ordinal":0,"type":"int64","nullable":true},
             "after":{"ordinal":1,"type":"int64","nullable":true}},
            {"column":"qty","change":"changed","attributes":["nullable","ordinal","physical","type"],
             "before":{"ordinal":1,"type":"int64","nullable":true},
             "after":{"ordinal":0,"type":"decimal(12,2)","nullable":false}}
        ])
    );
    assert_eq!(delta.impacting, BTreeSet::from(["qty".to_owned()]));
    let same = difference(&narrow, &narrow)?;
    assert!(!same.table_changed && same.changes.is_empty() && same.impacting.is_empty());
    for invalid in [
        json!({"name":"sales"}),
        json!({"name":"sales","columns":[{"name":"a","type":"int64"}]}),
        plain(&[("a", "int64", true), ("a", "int64", true)]),
    ] {
        assert_eq!(
            difference(&narrow, &invalid).err(),
            Some(Error::Unavailable)
        );
    }

    let model = snapshot("")?;
    assert_eq!(
        model.impact(0, None)?,
        json!({"columns":["bucket","buyer","qty"]})
    );
    let removed = assess(&model, &plain(&BASE[..2]))?;
    assert_eq!(
        removed,
        json!({"columns":["bucket","buyer","qty"],"verdict":"breaking",
            "reasons":{"model":{"verdict":"breaking","reason":"invalid_model"}},
            "affected":[{"path":"measure/buyers","columns":["buyer"]},
                        {"path":"query/reach","columns":["buyer"]}]})
    );
    let mut wider = BASE.to_vec();
    wider.push(("units", "int64", true));
    assert_eq!(
        assess(&model, &plain(&wider))?,
        json!({"columns":["bucket","buyer","qty"],"verdict":"review",
            "reasons":{"source/rows":{"verdict":"review","reason":"source_changed"}},
            "affected":[]})
    );
    let retyped = assess(
        &model,
        &plain(&[BASE[0], ("qty", "decimal(12,2)", true), BASE[2]]),
    )?;
    assert_eq!(retyped["verdict"], "breaking");
    assert_eq!(
        retyped["reasons"]["measure/units"],
        json!({"verdict":"breaking","reason":"contract_changed"})
    );
    assert_eq!(
        retyped["affected"],
        json!([{"path":"measure/units","columns":["qty"]},
               {"path":"query/regional","columns":["qty"]}])
    );
    let unsupported = assess(
        &model,
        &plain(&[BASE[0], BASE[1], BASE[2], ("note", "unsupported", true)]),
    )?;
    assert_eq!(unsupported["verdict"], "breaking");
    assert_eq!(unsupported["affected"], json!([]));

    let filtered = snapshot("filter: buyer > 0\n")?;
    let paths: Vec<_> = assess(&filtered, &plain(&BASE[..2]))?["affected"]
        .as_array()
        .ok_or(Error::Invalid)?
        .iter()
        .map(|item| item["path"].clone())
        .collect();
    assert_eq!(
        json!(paths),
        json!([
            "dimension/bucket",
            "measure/buyers",
            "measure/units",
            "model/filter",
            "query/reach",
            "query/regional"
        ])
    );
    assert_eq!(model.impact(1, None).err(), Some(Error::Unavailable));
    Ok(())
}
