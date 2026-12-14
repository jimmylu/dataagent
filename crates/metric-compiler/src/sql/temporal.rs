use datafusion::arrow::array::timezone::Tz;
use datafusion::arrow::compute::kernels::cast_utils::{Parser, string_to_datetime};
use datafusion::arrow::datatypes::Date32Type;
use datafusion::sql::sqlparser::ast::{DataType, TimezoneInfo, TypedString, Value};

use super::{Expr, ScalarType, ScalarValue, lit};

pub(super) enum TemporalLiteral<'text> {
    Date(&'text str),
    Timestamp(&'text str),
    Zoned(&'text str),
}

impl<'text> TemporalLiteral<'text> {
    pub(super) fn new(value: &'text TypedString) -> Option<Self> {
        let Value::SingleQuotedString(text) = &value.value.value else {
            return None;
        };
        if value.uses_odbc_syntax {
            return None;
        }
        match value.data_type {
            DataType::Date => Some(Self::Date(text)),
            DataType::Timestamp(None, TimezoneInfo::None) => Some(Self::Timestamp(text)),
            DataType::Timestamp(None, TimezoneInfo::Tz | TimezoneInfo::WithTimeZone) => {
                Some(Self::Zoned(text))
            }
            _ => None,
        }
    }

    pub(super) fn bind(self) -> Option<(Expr, ScalarType)> {
        let text = match self {
            Self::Date(text) if text.len() == 10 => text,
            Self::Timestamp(text) if valid_clock(text, false) => text,
            Self::Zoned(text) if valid_clock(text, true) => text,
            _ => return None,
        };
        if text.starts_with("0000") {
            return None;
        }
        let utc = "UTC".parse::<Tz>().ok()?;
        let instant = string_to_datetime(&utc, text).ok()?;
        let day = Date32Type::from_naive_date(instant.date_naive());
        if matches!(self, Self::Date(_)) {
            return Some((lit(ScalarValue::Date32(Some(day))), ScalarType::Date));
        }
        if !(Date32Type::parse("0001-01-01")?..=Date32Type::parse("9999-12-31")?).contains(&day) {
            return None;
        }
        let value =
            ScalarValue::TimestampMicrosecond(Some(instant.timestamp_micros()), Some("UTC".into()));
        Some((lit(value), ScalarType::Timestamp))
    }
}

fn valid_clock(text: &str, zoned: bool) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() < 19
        || !matches!(bytes[10], b' ' | b'T')
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[17] > b'5'
    {
        return false;
    }
    let mut suffix = &bytes[19..];
    if let Some(fraction) = suffix.strip_prefix(b".") {
        let digits = fraction
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if !(1..=6).contains(&digits) {
            return false;
        }
        suffix = &fraction[digits..];
    }
    if !zoned {
        return suffix.is_empty();
    }
    match suffix {
        b"Z" => true,
        [
            b'+' | b'-',
            b'0'..=b'9',
            b'0'..=b'9',
            b':',
            b'0'..=b'5',
            b'0'..=b'9',
        ] => suffix[1..] <= b"14:00"[..],
        _ => false,
    }
}
