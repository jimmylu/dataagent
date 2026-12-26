use std::thread;
use std::time::{Duration, Instant};

use datafusion::common::ScalarValue;
use mysql::consts::{ColumnFlags, ColumnType};
use mysql::prelude::Queryable;
use mysql::{Conn, OptsBuilder, Row, Value};

use super::{
    BUILD, Budget, Case, Column, Outcome, Result, Rows, array_value_to_string, business, cluster,
    items, temporal_events,
};

use cluster::{Container, load_table, text};

pub struct Lab {
    connection: Conn,
    options: OptsBuilder,
    _container: Container,
}

fn schema(columns: &[mysql::Column]) -> Result<Vec<Column>> {
    columns
        .iter()
        .map(|column| {
            let length = column.column_length();
            let scale = column.decimals();
            let flags = column.flags();
            println!(
                "column={} {:?} length={length} scale={scale} flags={flags:?}",
                column.name_str(),
                column.column_type()
            );
            let data_type = match column.column_type() {
                ColumnType::MYSQL_TYPE_DATE => "date".into(),
                ColumnType::MYSQL_TYPE_DATETIME if scale == 6 => "timestamp".into(),
                ColumnType::MYSQL_TYPE_LONGLONG if !flags.contains(ColumnFlags::UNSIGNED_FLAG) => {
                    "int64".into()
                }
                ColumnType::MYSQL_TYPE_NEWDECIMAL => {
                    let precision = length
                        .checked_sub(1 + u32::from(scale > 0))
                        .ok_or("precision")?;
                    format!("decimal({precision},{scale})")
                }
                _ => return Err("unexpected result type".into()),
            };
            Ok(Column {
                name: column.name_str().into_owned(),
                data_type,
                nullable: !flags.contains(ColumnFlags::NOT_NULL_FLAG),
            })
        })
        .collect()
}

fn cell(value: &Value, data_type: &str) -> Result<Option<String>> {
    match value {
        Value::NULL => Ok(None),
        Value::Date(year, month, day, 0, 0, 0, 0) if data_type == "date" => {
            Ok(Some(format!("{year:04}-{month:02}-{day:02}")))
        }
        Value::Date(year, month, day, hour, minute, second, micros) if data_type == "timestamp" => {
            Ok(Some(format!(
                "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{micros:06}Z"
            )))
        }
        Value::Int(number) => Ok(Some(number.to_string())),
        Value::Bytes(bytes) => Ok(Some(std::str::from_utf8(bytes)?.into())),
        _ => Err(format!("unexpected wire value {value:?}").into()),
    }
}

impl Lab {
    pub fn start() -> Result<Self> {
        let (container, options, mut connection) = cluster::start(BUILD)?;
        connection.query_drop("CREATE DATABASE parity")?;
        connection.query_drop("USE parity")?;
        load_table(&mut connection, "items", items()?)?;
        load_table(&mut connection, "warehouse_moves", super::edges::moves()?)?;
        load_table(
            &mut connection,
            "inventory_snapshots",
            super::oracle::closing::snapshots()?,
        )?;
        load_table(&mut connection, "order_lines", business::order_lines()?)?;
        load_table(&mut connection, "period_sales", super::period::sales()?)?;
        load_table(
            &mut connection,
            "store_lines",
            super::oracle::fixed::lines()?,
        )?;
        load_table(
            &mut connection,
            "store_sales",
            super::oracle::ranking::sales()?,
        )?;
        load_table(
            &mut connection,
            "rolling_events",
            super::oracle::rolling::events()?,
        )?;
        load_table(
            &mut connection,
            "activity_events",
            super::oracle::to_date::events()?,
        )?;
        load_table(&mut connection, "ad_events", business::ad_events()?)?;
        load_table(&mut connection, "temporal_events", temporal_events()?)?;
        load_table(
            &mut connection,
            "calendar_events",
            super::calendar_events()?,
        )?;
        Ok(Self {
            connection,
            options,
            _container: container,
        })
    }

    fn execute(&mut self, case: &Case, mut budget: Budget) -> Result<(Vec<Column>, Rows)> {
        let params = case
            .candidate
            .params
            .iter()
            .map(|value| match value {
                ScalarValue::Int64(None)
                | ScalarValue::Decimal128(None, ..)
                | ScalarValue::Date32(None)
                | ScalarValue::TimestampMicrosecond(None, _) => Ok(Value::NULL),
                ScalarValue::Int64(Some(number)) => Ok(Value::Int(*number)),
                ScalarValue::Utf8(Some(zone)) => Ok(Value::Bytes(zone.as_bytes().to_vec())),
                ScalarValue::Decimal128(Some(_), ..) | ScalarValue::Date32(Some(_)) => {
                    let array = value.to_array().map_err(|_| "parameter array")?;
                    let text = array_value_to_string(&array, 0).map_err(|_| "parameter")?;
                    Ok(Value::Bytes(text.into_bytes()))
                }
                ScalarValue::TimestampMicrosecond(Some(micros), Some(zone))
                    if zone.as_ref() == "UTC" =>
                {
                    let time =
                        datafusion::arrow::temporal_conversions::timestamp_us_to_datetime(*micros)
                            .ok_or("timestamp parameter")?;
                    Ok(Value::Bytes(
                        time.format("%Y-%m-%d %H:%M:%S%.6f")
                            .to_string()
                            .into_bytes(),
                    ))
                }
                _ => Err("unexpected parameter"),
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let result = self.connection.exec_iter(&case.candidate.sql, params)?;
        let columns = schema(result.columns().as_ref())?;
        let mut rows = Vec::new();
        for row in result {
            let row = row?;
            let mut values = Vec::new();
            for (index, column) in columns.iter().enumerate() {
                values.push(cell(
                    row.as_ref(index).ok_or("missing value")?,
                    &column.data_type,
                )?);
            }
            budget.charge(
                values
                    .iter()
                    .map(|value| value.as_ref().map_or(1, String::len))
                    .sum(),
            )?;
            rows.push(values);
        }
        println!("{} Doris {rows:?}", case.name);
        Ok((columns, rows))
    }

    pub fn compare(&mut self, case: &Case) -> Result<()> {
        let (wire, rows) = match self.execute(case, Budget::new(10, 1024)) {
            Err(error) => {
                if let Outcome::Error(expected) = case.expected
                    && let Some(mysql::Error::MySqlError(server)) =
                        error.downcast_ref::<mysql::Error>()
                    && server.code == 1105
                    && arithmetic_error(&server.message) == Some(expected)
                {
                    println!("{} Doris {server}", case.name);
                    return Ok(());
                }
                return Err(error);
            }
            Ok(result) => result,
        };
        let schema = case.candidate.validate_result(&wire, &rows)?;
        case.compare(&schema, &rows)?;
        if wire != schema {
            println!("{} WIRE_MISMATCH {wire:?} validated={schema:?}", case.name);
            if std::env::var_os("DORIS_STRICT_WIRE").is_some() {
                case.compare(&wire, &rows)?;
            }
        }
        Ok(())
    }

    pub fn check_budget(&mut self, case: &Case, budget: Budget) -> Result<()> {
        let error = self.execute(case, budget).err().ok_or("limit missed")?;
        assert!(error.to_string().contains("budget exceeded"), "{error}");
        Ok(())
    }

    pub fn check_timeout(&mut self) -> Result<()> {
        let mut worker = Conn::new(self.options.clone())?;
        worker.query_drop("SET query_timeout = 1")?;
        let result = worker.query_drop("SELECT SLEEP(8)");
        println!("timeout {result:?}");
        let error = result.err().ok_or("timeout missed")?;
        assert!(matches!(error, mysql::Error::MySqlError(_)));
        assert!(error.to_string().to_lowercase().contains("timeout"));
        assert!(!self.running(worker.connection_id())?);
        Ok(())
    }

    fn running(&mut self, id: u32) -> Result<bool> {
        for row in self.connection.query::<Row, _>("SHOW PROCESSLIST")? {
            if text(&row, "Id")? == id.to_string() {
                return Ok(
                    text(&row, "Command")? == "Query" && text(&row, "Info")?.contains("SLEEP(8)")
                );
            }
        }
        Ok(false)
    }

    pub fn check_cancel(&mut self) -> Result<()> {
        let mut worker = Conn::new(self.options.clone())?;
        let id = worker.connection_id();
        assert_ne!(id, self.connection.connection_id());
        thread::scope(|scope| {
            let task = scope.spawn(move || worker.query_drop("SELECT SLEEP(8)"));
            let deadline = Instant::now() + Duration::from_secs(4);
            while !self.running(id)? {
                if Instant::now() >= deadline {
                    return Err("query not observed".into());
                }
                thread::sleep(Duration::from_millis(100));
            }
            self.connection.query_drop(format!("KILL QUERY {id}"))?;
            let result = task.join().map_err(|_| "worker panic")?;
            println!("cancel {id} {result:?}");
            let Err(mysql::Error::MySqlError(error)) = result else {
                return Err("missing server cancellation".into());
            };
            assert!(
                error
                    .message
                    .to_lowercase()
                    .contains("cancel query by user")
            );
            assert!(!self.running(id)?);
            Ok(())
        })
    }
}

fn arithmetic_error(message: &str) -> Option<&'static str> {
    if message.trim_end().ends_with("[E-255]Arithmetic overflow when converting value 9223372036854775808 from type DECIMAL128I to type bigint") {
        return Some("overflow");
    }
    if let Some((_, detail)) =
        message.split_once("[E-255]Arithmetic overflow when converting value ")
        && detail.contains(" from type decimal(")
        && detail.trim_end().ends_with(") to decimal(38, 6)")
    {
        return Some("overflow");
    }
    if let Some((_, detail)) = message.split_once("[E-255]Arithmetic overflow: ")
        && detail.contains(" multiply ")
        && detail.trim_end().ends_with(", result type: Decimal(38, 3)")
    {
        return Some("overflow");
    }
    let (_, detail) = message.split_once("[INVALID_ARGUMENT]")?;
    let detail = detail.trim();
    if detail == "metric divide by zero" {
        Some("divide by zero")
    } else if detail.starts_with("Value ") && detail.ends_with(" out of range for type bigint") {
        Some("overflow")
    } else {
        None
    }
}
