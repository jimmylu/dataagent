use std::sync::Arc;

use datafusion::arrow::array::{Date32Array, TimestampMicrosecondArray};
use datafusion::arrow::datatypes::{DataType, TimeUnit};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::arrow::util::display::array_value_to_string;
use datafusion::datasource::MemTable;
use datafusion::prelude::SessionContext;
use metric_compiler::backend::{BackendTarget, DorisCandidate, Engine, Policy};
use metric_compiler::contract::{Column, CompileRequest};
use metric_compiler::{CompiledQuery, compile_with_source};

#[path = "oracle/business.rs"]
pub mod business;
#[path = "oracle/calendar.rs"]
pub mod calendar;
#[path = "oracle/closing.rs"]
pub mod closing;
#[path = "oracle/fixed.rs"]
pub mod fixed;
#[path = "oracle/period.rs"]
pub mod period;
#[path = "oracle/ranking.rs"]
pub mod ranking;
#[path = "oracle/rolling.rs"]
pub mod rolling;
#[path = "oracle/to_date.rs"]
pub mod to_date;

pub type Result<Value> = std::result::Result<Value, Box<dyn std::error::Error>>;
pub type Rows = Vec<Vec<Option<String>>>;
pub const BUILD: &str = "doris-4.1.3-rc02-7126cf65d96";
#[derive(Debug)]
pub enum Outcome {
    Rows(Rows),
    Error(&'static str),
}

pub struct Case {
    pub request: String,
    pub name: &'static str,
    pub candidate: DorisCandidate,
    pub expected: Outcome,
}

impl Case {
    pub fn compare(&self, schema: &[Column], rows: &Rows) -> Result<()> {
        let Outcome::Rows(expected) = &self.expected else {
            return Err("unexpected success".into());
        };
        if self.candidate.output_schema != schema || expected != rows {
            return Err(format!(
                "{} expected {:?} {expected:?}, got {schema:?} {rows:?}",
                self.name, self.candidate.output_schema
            )
            .into());
        }
        Ok(())
    }
}

pub fn rows(text: &str) -> Outcome {
    Outcome::Rows(
        text.lines()
            .map(|line| {
                line.split_whitespace()
                    .map(|value| (value != "NULL").then(|| value.to_owned()))
                    .collect()
            })
            .collect(),
    )
}

fn batch_schema(batch: &RecordBatch) -> Result<Vec<Column>> {
    batch
        .schema()
        .fields()
        .iter()
        .map(|field| {
            let data_type = match field.data_type() {
                DataType::Int64 => "int64".to_owned(),
                DataType::Date32 => "date".into(),
                DataType::Timestamp(TimeUnit::Microsecond, Some(zone))
                    if zone.as_ref() == "UTC" =>
                {
                    "timestamp".into()
                }
                DataType::Decimal128(precision, scale) => format!("decimal({precision},{scale})"),
                _ => return Err("unexpected Arrow type".into()),
            };
            Ok(Column {
                name: field.name().clone(),
                data_type,
                nullable: field.is_nullable(),
            })
        })
        .collect()
}

pub fn temporal_events() -> Result<RecordBatch> {
    let dates = Date32Array::from(vec![
        Some(19792),
        Some(19792),
        Some(19792),
        Some(19792),
        Some(19793),
        Some(20030),
        Some(20030),
        Some(20030),
        Some(20031),
        None,
    ]);
    let instants = TimestampMicrosecondArray::from(vec![
        Some(1710046799999999),
        Some(1710046800000000),
        Some(1710053999999999),
        Some(1710054000000000),
        Some(1710131400000000),
        Some(1730608200000000),
        Some(1730611800000000),
        Some(1730615400000000),
        Some(1730694600000000),
        None,
    ])
    .with_timezone("UTC");
    Ok(RecordBatch::try_from_iter_with_nullable([
        ("recorded_on", Arc::new(dates) as _, true),
        ("occurred_at", Arc::new(instants) as _, true),
    ])?)
}

pub async fn check_case(
    name: &'static str,
    request: &CompileRequest,
    table: Arc<MemTable>,
    expected: Outcome,
) -> Result<Case> {
    check_compiled(
        name,
        request,
        compile_with_source(request, table)?,
        expected,
    )
    .await
}

pub async fn check_compiled(
    name: &'static str,
    request: &CompileRequest,
    compiled: CompiledQuery,
    expected: Outcome,
) -> Result<Case> {
    let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
    target.build = Some(BUILD.into());
    target.time_zone = Some("+00:00".into());
    let candidate = compiled.emit_doris(&target)?;
    let execution = SessionContext::new()
        .execute_logical_plan(compiled.logical_plan().clone())
        .await?
        .collect()
        .await;
    let case = Case {
        request: serde_json::to_string(request)?,
        name,
        candidate,
        expected,
    };
    match (&case.expected, execution) {
        (Outcome::Rows(_), Ok(batches)) => {
            let mut actual = Vec::new();
            for batch in batches {
                assert_eq!(batch_schema(&batch)?, compiled.output_schema());
                for index in 0..batch.num_rows() {
                    let mut values = Vec::new();
                    for column in batch.columns() {
                        values.push(if column.is_null(index) {
                            None
                        } else if let Some(times) =
                            column.as_any().downcast_ref::<TimestampMicrosecondArray>()
                        {
                            Some(
                                times
                                    .value_as_datetime(index)
                                    .ok_or("timestamp range")?
                                    .format("%Y-%m-%dT%H:%M:%S%.6fZ")
                                    .to_string(),
                            )
                        } else {
                            Some(array_value_to_string(column, index)?)
                        });
                    }
                    actual.push(values);
                }
            }
            case.compare(compiled.output_schema(), &actual)?;
        }
        (Outcome::Error("overflow"), Err(error))
            if matches!(&error, datafusion::common::DataFusionError::ArrowError(inner, _)
                if matches!(inner.as_ref(), datafusion::arrow::error::ArrowError::CastError(message)
                    if message == "value of 9223372036854775808 is out of range Int64")) =>
        {
            println!("{name} DataFusion {error}");
        }
        (Outcome::Error(kind), Err(error)) if error.to_string().to_lowercase().contains(kind) => {
            println!("{name} DataFusion {error}");
        }
        (_, other) => {
            return Err(format!("{name}: unexpected DataFusion outcome {other:?}").into());
        }
    }
    println!(
        "{name} local={:?} sql={} params={:?}",
        case.expected, case.candidate.sql, case.candidate.params
    );
    Ok(case)
}
