use datafusion::arrow::temporal_conversions::{date32_to_datetime, timestamp_us_to_datetime};
use datafusion::arrow::util::display::array_value_to_string;

use super::{Column, Error, QueryResult, ScalarValue};

impl QueryResult {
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
