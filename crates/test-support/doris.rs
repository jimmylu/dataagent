use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use datafusion::arrow::array::{Decimal128Array, Int64Array};
use datafusion::arrow::datatypes::{DataType, TimeUnit};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::arrow::util::display::array_value_to_string;
use mysql::prelude::Queryable;
use mysql::{Conn, OptsBuilder, Row};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn docker(args: &[&str]) -> Result<String> {
    let output = Command::new("docker").args(args).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().into())
}

pub struct Container(String);

impl Drop for Container {
    fn drop(&mut self) {
        if let Err(error) = docker(&["rm", "-f", "-v", &self.0]) {
            eprintln!("container cleanup failed: {error}");
        }
    }
}

pub fn text(row: &Row, name: &str) -> Result<String> {
    Ok(row
        .get_opt(name)
        .ok_or_else(|| format!("missing {name}"))??)
}

fn wait_ready(options: &OptsBuilder, expected_build: &str) -> Result<Conn> {
    let deadline = Instant::now() + Duration::from_secs(150);
    while Instant::now() < deadline {
        if let Ok(mut connection) = Conn::new(options.clone())
            && let Ok(Some(backend)) = connection.query_first::<Row, _>("SHOW BACKENDS")
            && text(&backend, "Alive")? == "true"
            && text(&backend, "TotalCapacity")?
                .split_whitespace()
                .next()
                .and_then(|capacity| capacity.parse::<f64>().ok())
                .is_some_and(|capacity| capacity > 0.0)
        {
            let build = text(&backend, "Version")?;
            assert_eq!(build, expected_build);
            connection.query_drop("SET time_zone = '+00:00'")?;
            connection.query_drop("SET query_timeout = 15")?;
            let settings: (String, u64) = connection
                .query_first("SELECT @@time_zone, @@query_timeout")?
                .ok_or("settings")?;
            assert_eq!(settings, ("+00:00".into(), 15));
            println!("backend={build} settings={settings:?}");
            return Ok(connection);
        }
        thread::sleep(Duration::from_secs(2));
    }
    Err("Doris readiness deadline exceeded".into())
}

pub fn start(expected_build: &str) -> Result<(Container, OptsBuilder, Conn)> {
    let container = Container(docker(&[
        "run",
        "--pull=never",
        "--rm",
        "-d",
        "-p",
        "127.0.0.1::9030",
        "apache/doris:all-in-one-4.1.3",
    ])?);
    let address = docker(&["port", &container.0, "9030/tcp"])?;
    let port = address
        .strip_prefix("127.0.0.1:")
        .ok_or("expected loopback")?
        .parse()?;
    let options = OptsBuilder::new()
        .ip_or_hostname(Some("127.0.0.1"))
        .tcp_port(port)
        .prefer_socket(false)
        .user(Some("root"))
        .tcp_connect_timeout(Some(Duration::from_secs(2)))
        .read_timeout(Some(Duration::from_secs(20)))
        .write_timeout(Some(Duration::from_secs(5)));
    let connection = wait_ready(&options, expected_build)?;
    Ok((container, options, connection))
}

const DATA: [[Option<i64>; 6]; 5] = [
    [Some(1), Some(10), Some(1), Some(4), Some(7), Some(1005)],
    [Some(1), Some(20), Some(2), Some(9), Some(7), Some(2006)],
    [Some(2), Some(5), Some(7), Some(10), Some(7), None],
    [None, Some(-5), Some(0), Some(0), Some(8), Some(-1005)],
    [
        Some(2),
        Some(100),
        Some(10),
        Some(-1),
        Some(9),
        Some(100000),
    ],
];

pub fn items() -> Result<RecordBatch> {
    let integers = |index: usize| Arc::new(Int64Array::from_iter(DATA.map(|row| row[index])));
    let amounts = Decimal128Array::from_iter(DATA.map(|row| row[5].map(i128::from)))
        .with_precision_and_scale(12, 3)?;
    let batch = RecordBatch::try_from_iter_with_nullable([
        ("bucket", integers(0) as _, true),
        ("price", integers(1) as _, true),
        ("quantity", integers(2) as _, true),
        ("cost", integers(3) as _, false),
        ("buyer", integers(4) as _, true),
        ("amount", Arc::new(amounts) as _, true),
    ])?;
    Ok(batch)
}

pub fn load_table(connection: &mut Conn, name: &str, batch: RecordBatch) -> Result<()> {
    let schema = batch.schema();
    let key = schema.field(0).name();
    let mut columns = Vec::new();
    for field in schema.fields() {
        let data_type = match field.data_type() {
            DataType::Int64 => "BIGINT".to_owned(),
            DataType::Date32 => "DATE".into(),
            DataType::Timestamp(TimeUnit::Microsecond, Some(zone)) if zone.as_ref() == "UTC" => {
                "DATETIME(6)".into()
            }
            DataType::Decimal128(precision, scale) => format!("DECIMAL({precision},{scale})"),
            _ => return Err("unsupported fixture type".into()),
        };
        let nullable = if field.is_nullable() {
            "NULL"
        } else {
            "NOT NULL"
        };
        columns.push(format!("`{}` {data_type} {nullable}", field.name()));
    }
    connection.query_drop(format!(
        "CREATE TABLE `{name}` ({}) DUPLICATE KEY(`{key}`) DISTRIBUTED BY HASH(`{key}`) BUCKETS 1 PROPERTIES ('replication_num'='1')",
        columns.join(", ")
    ))?;
    let mut values = Vec::new();
    for index in 0..batch.num_rows() {
        let mut fields = Vec::new();
        for column in batch.columns() {
            fields.push(if column.is_null(index) {
                "NULL".to_owned()
            } else if matches!(
                column.data_type(),
                DataType::Date32 | DataType::Timestamp(..)
            ) {
                let text = array_value_to_string(column, index)?;
                format!("'{}'", text.trim_end_matches('Z').replace('T', " "))
            } else {
                array_value_to_string(column, index)?
            });
        }
        values.push(format!("({})", fields.join(", ")));
    }
    connection.query_drop(format!("INSERT INTO `{name}` VALUES {}", values.join(", ")))?;
    let count: Option<usize> = connection.query_first(format!("SELECT COUNT(*) FROM `{name}`"))?;
    assert_eq!(count, Some(batch.num_rows()));
    Ok(())
}
