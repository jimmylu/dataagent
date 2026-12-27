use super::{TOKEN, configuration};
use crate::domain::{CatalogObject, FieldRole, Namespace, ObjectIndex, ObjectKind, ObjectName};
use crate::{Deployment, Directory, Error, Session};
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;
use uuid::Uuid;

#[test]
fn namespace_resolution() -> Result<(), Error> {
    let mut context = Namespace::new("shop")?;
    let full = context.resolve(&["prod", "sales", "orders"])?;
    assert_eq!(full.workspace(), "shop");
    assert_eq!(full.catalog(), "prod");
    assert_eq!(full.schema(), "sales");
    assert_eq!(full.local_name(), "orders");
    assert_eq!(context.resolve(&["orders"]), Err(Error::Invalid));
    assert_eq!(context.resolve(&["sales", "orders"]), Err(Error::Invalid));
    assert_eq!(context.select_schema("sales"), Err(Error::Invalid));
    context.select_catalog("prod")?;
    assert_eq!(context.resolve(&["sales", "orders"])?, full);
    assert_eq!(context.resolve(&["orders"]), Err(Error::Invalid));
    context.select_schema("sales")?;
    assert_eq!(context.select_catalog(""), Err(Error::Invalid));
    assert_eq!(context.select_schema("sales."), Err(Error::Invalid));
    assert_eq!(context.resolve(&["orders"])?, full);
    let other = context.clone();
    context.select_catalog("dev")?;
    assert_eq!(context.resolve(&["orders"]), Err(Error::Invalid));
    assert_ne!(context.resolve(&["sales", "orders"])?, full);
    assert_eq!(context.resolve(&["prod", "sales", "orders"])?, full);
    assert_eq!(other.resolve(&["orders"])?, full);
    Ok(())
}

#[test]
fn canonical_segments() -> Result<(), Error> {
    let context = Namespace::new("shop")?;
    let longest = "a".repeat(63);
    let full = context.resolve(&["_db1", "_", &longest])?;
    assert_eq!(full.local_name(), longest);
    for invalid in [
        "",
        "0db",
        "a.b",
        " name",
        "Name",
        "表",
        "a\0",
        &"a".repeat(64),
    ] {
        assert!(matches!(Namespace::new(invalid), Err(Error::Invalid)));
        for segments in [
            [invalid, "schema", "name"],
            ["db", invalid, "name"],
            ["db", "schema", invalid],
        ] {
            assert_eq!(context.resolve(&segments), Err(Error::Invalid));
        }
    }
    assert_eq!(context.resolve(&[]), Err(Error::Invalid));
    assert_eq!(context.resolve(&["w", "c", "s", "x"]), Err(Error::Invalid));
    Ok(())
}

#[test]
fn shared_names() -> Result<(), Error> {
    let name = ObjectName::legacy("shop", "stock")?;
    let other = Namespace::new("shop")?.resolve(&["local", "other", "stock"])?;
    let remote = ObjectName::legacy("other", "stock")?;
    let table = |name| CatalogObject::new(name, Uuid::from_u128(1), ObjectKind::Table);
    let model = |name| CatalogObject::new(name, Uuid::from_u128(2), ObjectKind::MetricView);
    let mut index = ObjectIndex::default();
    index.insert(table(name.clone())?)?;
    assert_eq!(index.insert(model(name.clone())?), Err(Error::Conflict));
    assert_eq!(index.insert(table(other.clone())?), Err(Error::Conflict));
    assert_eq!(
        index.lookup(&other, ObjectKind::Table),
        Err(Error::NotFound)
    );
    assert_eq!(
        index.lookup(&name, ObjectKind::MetricView),
        Err(Error::NotFound)
    );
    index.insert(model(other.clone())?)?;
    index.insert(table(remote.clone())?)?;
    assert_eq!(index.lookup(&name, ObjectKind::Table)?, &table(name)?);
    assert_eq!(
        index.lookup(&other, ObjectKind::MetricView)?,
        &model(other)?
    );
    assert_eq!(index.lookup(&remote, ObjectKind::Table)?, &table(remote)?);
    Ok(())
}

#[test]
fn versioned_fields() -> Result<(), Error> {
    use FieldRole::{Column, Dimension, Measure};
    let name = ObjectName::legacy("shop", "inventory")?;
    assert_eq!(
        CatalogObject::new(name.clone(), Uuid::nil(), ObjectKind::Table),
        Err(Error::Invalid)
    );
    let table = CatalogObject::new(name, Uuid::from_u128(1), ObjectKind::Table)?;
    for invalid in [i64::MIN, -1, 0] {
        assert_eq!(table.version(invalid), Err(Error::Invalid));
    }
    let version = table.version(1)?;
    assert_eq!(version.number(), 1);
    assert_eq!(version.id(), table.id());
    let column = version.field(Column, 0)?;
    assert_eq!(version.field(Dimension, 0), Err(Error::Invalid));
    assert_eq!(version.field(Measure, 0), Err(Error::Invalid));
    assert_ne!(column, version.field(Column, 1)?);
    assert_ne!(column, table.version(i64::MAX)?.field(Column, 0)?);
    let other = CatalogObject::new(
        ObjectName::legacy("other", "inventory")?,
        Uuid::from_u128(1),
        ObjectKind::Table,
    )?;
    assert_ne!(column, other.version(1)?.field(Column, 0)?);
    let model = CatalogObject::new(
        ObjectName::legacy("shop", "inventory_metrics")?,
        Uuid::from_u128(2),
        ObjectKind::MetricView,
    )?;
    let revision = model.version(1)?;
    assert_ne!(revision.field(Dimension, 0)?, revision.field(Measure, 0)?);
    assert_eq!(revision.field(Column, 0), Err(Error::Invalid));
    Ok(())
}

fn session(workspace: &str, registry: bool) -> Result<(Session, Deployment), Error> {
    let mut config = configuration();
    config["sources"][0]["workspace"] = json!(workspace);
    config["identities"][0]["workspace"] = json!(workspace);
    config["identities"][0]["managed"] = json!({"execute":true,"sql":true});
    let mut directory = Directory::new(&config.to_string(), "secret")?;
    directory.registry = registry;
    let directory = Arc::new(directory);
    let deployment = Deployment::new(
        workspace.into(),
        "source".into(),
        1,
        BTreeMap::from([(1, vec![0; 32])]),
    )?;
    Ok((directory.session(TOKEN)?, deployment))
}

#[test]
fn scoped_query_names() -> Result<(), Error> {
    let (shop, deployment) = session("shop", true)?;
    let expected = Namespace::new("shop")?.resolve(&["prod", "sales", "orders"])?;
    for body in [
        r#"{"sql":"SELECT region FROM prod.sales.orders","namespace":{}}"#,
        r#"{"sql":"SELECT region FROM sales.orders","namespace":{"catalog":"prod"}}"#,
        r#"{"sql":"SELECT region FROM orders","namespace":{"catalog":"prod","schema":"sales"}}"#,
    ] {
        let query = shop.authorize_scoped_sql(&deployment, body.as_bytes())?;
        assert_eq!(query.model(), &expected);
        assert!(matches!(
            shop.authorize_sql(&deployment, body.as_bytes()),
            Err(Error::Invalid)
        ));
    }
    for body in [
        r#"{"sql":"SELECT region FROM prod.sales.orders"}"#,
        r#"{"sql":"SELECT region FROM sales.orders","namespace":{}}"#,
        r#"{"sql":"SELECT region FROM orders","namespace":{"catalog":"prod"}}"#,
        r#"{"sql":"SELECT region FROM prod.sales.orders","namespace":{"workspace":"other"}}"#,
    ] {
        assert!(matches!(
            shop.authorize_scoped_sql(&deployment, body.as_bytes()),
            Err(Error::Invalid)
        ));
    }
    Ok(())
}

#[tokio::test]
async fn legacy_query_names() -> Result<(), Error> {
    let (shop, deployment) = session("shop", false)?;
    let registered = shop.authorize_query(
        &deployment,
        br#"{"model":"sales_metrics","query_name":"total"}"#,
    )?;
    let sql = shop.authorize_sql(
        &deployment,
        br#"{"sql":"SELECT region FROM SALES_METRICS"}"#,
    )?;
    let expected = Namespace::new("shop")?.resolve(&["local", "default", "sales_metrics"])?;
    assert_eq!(sql.model(), &expected);
    assert_eq!(registered.model(), &expected);
    let scoped = shop.authorize_scoped_sql(
        &deployment,
        br#"{"sql":"SELECT region FROM sales_metrics","namespace":{"catalog":"local","schema":"default"}}"#,
    )?;
    assert_eq!(scoped.model(), &expected);
    assert!(matches!(
        shop.authorize_scoped_sql(
            &deployment,
            br#"{"sql":"SELECT region FROM local.default.sales_metrics","namespace":{}}"#,
        ),
        Err(Error::NotFound)
    ));
    assert!(matches!(
        shop.authorize_query(
            &deployment,
            br#"{"model":"lab.sales_metrics","query_name":"total"}"#
        ),
        Err(Error::Invalid)
    ));
    assert!(matches!(
        shop.authorize_sql(
            &deployment,
            br#"{"sql":"SELECT region FROM lab.sales_metrics"}"#
        ),
        Err(Error::InvalidSql)
    ));
    let (other, target) = session("other", false)?;
    assert!(matches!(
        other.admit(&target, "unused", sql).await,
        Err(Error::NotAuthorized)
    ));
    Ok(())
}
