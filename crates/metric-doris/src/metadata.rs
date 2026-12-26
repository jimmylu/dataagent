use mysql::{Conn, Row, prelude::Queryable};
use serde::Serialize;

use super::{Error, LocalReader, query_error};

#[derive(Serialize)]
pub struct Metadata {
    database_id: i64,
    table_id: i64,
    model: String,
    columns: Vec<Field>,
}

#[derive(Serialize)]
struct Field {
    name: String,
    native_type: String,
    #[serde(rename = "type")]
    mapped: String,
    precision: Option<u16>,
    scale: Option<u16>,
    nullable: bool,
    key: bool,
    extra: String,
}

fn mapping(native: &str) -> (&str, Option<u16>, Option<u16>) {
    let decimal = native
        .strip_prefix("decimal(")
        .and_then(|value| value.strip_suffix(')'))
        .and_then(|value| value.split_once(','))
        .and_then(|(precision, scale)| {
            Some((precision.parse::<u16>().ok()?, scale.parse::<u16>().ok()?))
        });
    if let Some((precision, scale)) = decimal {
        let supported = (1..=38).contains(&precision)
            && scale <= precision
            && format!("decimal({precision},{scale})") == native;
        return (
            if supported { native } else { "unsupported" },
            Some(precision),
            Some(scale),
        );
    }
    let mapped = match native {
        "bigint" => "int64",
        "date" => "date",
        "datetime(6)" => "timestamp",
        _ => "unsupported",
    };
    (mapped, None, None)
}

fn valid_segment(value: &str) -> bool {
    let mut bytes = value.bytes();
    value.len() <= 63
        && matches!(bytes.next(), Some(b'a'..=b'z' | b'_'))
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn describe(row: Row) -> Result<Field, Error> {
    let text = |name: &str| {
        row.get_opt::<String, _>(name)
            .and_then(Result::ok)
            .ok_or(Error::Schema)
    };
    let native_type = text("Type")?;
    let (mapped, precision, scale) = mapping(&native_type);
    Ok(Field {
        name: text("Field")?,
        mapped: mapped.to_owned(),
        native_type,
        precision,
        scale,
        nullable: match text("Null")?.as_str() {
            "Yes" => true,
            "No" => false,
            _ => return Err(Error::Schema),
        },
        key: text("Key")?.parse().map_err(|_| Error::Schema)?,
        extra: text("Extra")?,
    })
}

fn identity(connection: &mut Conn, database: &str, table: &str) -> Result<(i64, i64), Error> {
    let rows = connection.query_opt::<(i64,i64),_>(format!(
        "SELECT DATABASE_ID,TABLE_ID FROM information_schema.metadata_name_ids
         WHERE CATALOG_NAME='internal' AND DATABASE_NAME='{database}' AND TABLE_NAME='{table}' LIMIT 2"
    )).map_err(query_error)?;
    match rows.as_slice() {
        [Ok((database_id, table_id))] if *database_id > 0 && *table_id > 0 => {
            Ok((*database_id, *table_id))
        }
        _ => Err(Error::Schema),
    }
}

impl LocalReader {
    pub fn metadata(&self, [catalog, database, table]: &[String; 3]) -> Result<Metadata, Error> {
        if catalog != "internal" || !valid_segment(database) || !valid_segment(table) {
            return Err(Error::InvalidRequest);
        }
        let mut connection = self.checkout()?;
        connection
            .query_drop(format!("SET query_timeout = {}", self.limits.timeout_secs))
            .map_err(query_error)?;
        let (database_id, table_id) = identity(&mut connection, database, table)?;
        let models = connection.query_opt::<String,_>(format!(
            "SELECT TABLE_MODEL FROM information_schema.table_options
             WHERE TABLE_CATALOG='internal' AND TABLE_SCHEMA='{database}' AND TABLE_NAME='{table}' LIMIT 2"
        )).map_err(query_error)?;
        let [Ok(model)] = models.as_slice() else {
            return Err(Error::Schema);
        };
        let mut columns = Vec::new();
        let mut bytes = 0;
        for row in connection
            .query_iter(format!("DESC `internal`.`{database}`.`{table}`"))
            .map_err(query_error)?
        {
            if columns.len() >= self.limits.rows {
                return Err(Error::RowLimit);
            }
            let field = describe(row.map_err(query_error)?)?;
            bytes += field.name.len() + field.native_type.len() + field.extra.len();
            if bytes > self.limits.bytes {
                return Err(Error::ByteLimit);
            }
            columns.push(field);
        }
        if columns.is_empty()
            || identity(&mut connection, database, table)? != (database_id, table_id)
        {
            return Err(Error::Schema);
        }
        Ok(Metadata {
            database_id,
            table_id,
            model: model.clone(),
            columns,
        })
    }
}

#[test]
fn metadata_contract() {
    assert_eq!(mapping("bigint"), ("int64", None, None));
    assert_eq!(
        mapping("decimal(10,2)"),
        ("decimal(10,2)", Some(10), Some(2))
    );
    assert_eq!(mapping("decimal(50,1)"), ("unsupported", Some(50), Some(1)));
    assert_eq!(mapping("float"), ("unsupported", None, None));
    assert!(!valid_segment("a`b"));
    assert!(!valid_segment("db.table"));
}
