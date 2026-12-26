use datafusion::arrow::temporal_conversions::{date32_to_datetime, timestamp_us_to_datetime};
use datafusion::arrow::util::display::array_value_to_string;
use metric_compiler::backend::Reason;

use super::{Column, Error, QueryResult, ScalarValue};

#[derive(serde::Serialize)]
pub struct QueryResponse<'id> {
    query_id: &'id str,
    schema: Vec<Column>,
    rows: Vec<Vec<Option<String>>>,
}

impl Error {
    pub fn classification(&self) -> (&'static str, &'static str) {
        let code = match self {
            Error::Configuration => return ("SOURCE_CONFIGURATION", "source"),
            Error::InvalidRequest => return ("INVALID_REQUEST", "compile"),
            // 拆分前编译语法拒绝同样走 `InvalidRequest`：码串与阶段保持不变。
            Error::Rejected(Reason::UnsupportedSyntax) => return ("INVALID_REQUEST", "compile"),
            Error::Rejected(reason) => {
                let code = match reason {
                    Reason::DataLoss => "DATA_LOSS",
                    Reason::MissingSourceFact => "MISSING_SOURCE_FACT",
                    Reason::ReadBlocked => "READ_BLOCKED",
                    // 拆分前这两个判定与读被阻断同为 `ReadBlocked`，码串与阶段保持不变。
                    Reason::MultiSourceUnsupported | Reason::SourceMismatch => "READ_BLOCKED",
                    Reason::UnknownBuild => "UNKNOWN_BUILD",
                    Reason::UnverifiedCombination => "UNVERIFIED_COMBINATION",
                    _ => "POLICY_BLOCKED",
                };
                return (code, "policy");
            }
            Error::Connection => "CONNECTION_FAILED",
            Error::Session => "SESSION_FAILED",
            Error::UnsupportedType => "UNSUPPORTED_TYPE",
            Error::Query => "QUERY_FAILED",
            Error::Timeout => "TIMEOUT",
            Error::Overflow => "OVERFLOW",
            Error::DivideByZero => "DIVIDE_BY_ZERO",
            Error::Schema => "SCHEMA_MISMATCH",
            Error::Value => "INVALID_VALUE",
            Error::RowLimit => "ROW_LIMIT",
            Error::ByteLimit => "BYTE_LIMIT",
            Error::Cancelled => "CANCELLED",
            Error::CancelUnconfirmed => "CANCEL_UNCONFIRMED",
        };
        (code, "execute")
    }
}

impl QueryResult {
    pub fn response(self, query_id: &str) -> Result<QueryResponse<'_>, Error> {
        let rows = self.text_rows()?;
        Ok(QueryResponse {
            query_id,
            schema: self.schema,
            rows,
        })
    }

    pub fn text_rows(&self) -> Result<Vec<Vec<Option<String>>>, Error> {
        self.rows
            .iter()
            .map(|row| {
                if row.len() != self.schema.len() {
                    return Err(Error::Schema);
                }
                self.schema
                    .iter()
                    .zip(row)
                    .map(|(column, cell)| encode(column, cell.as_ref()))
                    .collect()
            })
            .collect()
    }
}

fn encode(column: &Column, cell: Option<&ScalarValue>) -> Result<Option<String>, Error> {
    let Some(value) = cell else {
        return if column.nullable {
            Ok(None)
        } else {
            Err(Error::Schema)
        };
    };
    let kind = column.data_type.as_str();
    let text = match value {
        ScalarValue::Int64(Some(number)) if kind == "int64" => number.to_string(),
        ScalarValue::Decimal128(Some(number), precision, scale) => {
            if !(1..=38).contains(precision)
                || !(0..=*precision as i8).contains(scale)
                || kind != format!("decimal({precision},{scale})")
            {
                return Err(Error::Schema);
            }
            if number.unsigned_abs() >= 10_u128.pow(u32::from(*precision)) {
                return Err(Error::Value);
            }
            let array = value.to_array().map_err(|_| Error::Value)?;
            array_value_to_string(&array, 0).map_err(|_| Error::Value)?
        }
        ScalarValue::Date32(Some(days)) if kind == "date" => date32_to_datetime(*days)
            .ok_or(Error::Value)?
            .format("%Y-%m-%d")
            .to_string(),
        ScalarValue::TimestampMicrosecond(Some(micros), Some(zone))
            if kind == "timestamp" && zone.as_ref() == "UTC" =>
        {
            timestamp_us_to_datetime(*micros)
                .ok_or(Error::Value)?
                .format("%Y-%m-%dT%H:%M:%S%.6fZ")
                .to_string()
        }
        _ => return Err(Error::UnsupportedType),
    };
    if (kind == "date" && text.len() != 10) || (kind == "timestamp" && text.len() != 27) {
        return Err(Error::Value);
    }
    Ok(Some(text))
}
