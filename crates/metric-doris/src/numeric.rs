use datafusion::arrow::compute::kernels::cast_utils::Parser;
use datafusion::arrow::datatypes::{DataType, Date32Type, FieldRef};
use datafusion::arrow::temporal_conversions::timestamp_us_to_datetime;
use datafusion::arrow::util::display::array_value_to_string;
use metric_compiler::CompiledQuery;
use metric_compiler::backend::DorisCandidate;
use mysql::Value;
use mysql::consts::{ColumnFlags, ColumnType};

use super::{Column, Error, Limits, QueryResult, ScalarValue};

pub(super) fn parameters(params: &[ScalarValue]) -> Result<Vec<Value>, Error> {
    params
        .iter()
        .map(|param| match param {
            ScalarValue::Int64(None) | ScalarValue::Decimal128(None, ..) => Ok(Value::NULL),
            ScalarValue::Int64(Some(number)) => Ok(Value::Int(*number)),
            ScalarValue::Decimal128(Some(_), ..) | ScalarValue::Date32(Some(_)) => {
                let array = param.to_array().map_err(|_| Error::Value)?;
                let text = array_value_to_string(&array, 0).map_err(|_| Error::Value)?;
                Ok(Value::Bytes(text.into_bytes()))
            }
            ScalarValue::TimestampMicrosecond(Some(micros), Some(zone))
                if zone.as_ref() == "UTC" =>
            {
                let instant = timestamp_us_to_datetime(*micros).ok_or(Error::Value)?;
                Ok(Value::from(
                    instant.format("%Y-%m-%d %H:%M:%S%.6f").to_string(),
                ))
            }
            ScalarValue::Utf8(Some(zone)) if zone == "America/New_York" => {
                Ok(Value::from(zone.as_str()))
            }
            _ => Err(Error::UnsupportedType),
        })
        .collect()
}

pub(super) fn wire_column(column: &mysql::Column) -> Result<Column, Error> {
    let flags = column.flags();
    if flags.contains(ColumnFlags::UNSIGNED_FLAG) {
        return Err(Error::Schema);
    }
    let data_type = match column.column_type() {
        ColumnType::MYSQL_TYPE_LONGLONG => "int64".into(),
        ColumnType::MYSQL_TYPE_DATE if column.column_length() == 10 && column.decimals() == 0 => {
            "date".into()
        }
        ColumnType::MYSQL_TYPE_NEWDECIMAL => {
            let scale = column.decimals();
            let precision = column
                .column_length()
                .checked_sub(1 + u32::from(scale > 0))
                .ok_or(Error::Schema)?;
            if !(1..=38).contains(&precision) || u32::from(scale) > precision {
                return Err(Error::Schema);
            }
            format!("decimal({precision},{scale})")
        }
        _ => return Err(Error::Schema),
    };
    Ok(Column {
        name: std::str::from_utf8(column.name_ref())
            .map_err(|_| Error::Schema)?
            .into(),
        data_type,
        nullable: !flags.contains(ColumnFlags::NOT_NULL_FLAG),
    })
}

pub(super) fn decimal(bytes: &[u8], precision: u8, scale: u8) -> Result<ScalarValue, Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| Error::Value)?;
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = match unsigned.split_once('.') {
        Some(parts) if scale > 0 => parts,
        None if scale == 0 => (unsigned, ""),
        _ => return Err(Error::Value),
    };
    if whole.is_empty()
        || fraction.len() != usize::from(scale)
        || whole.trim_start_matches('0').len() + fraction.len() > usize::from(precision)
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|byte| byte.is_ascii_digit())
    {
        return Err(Error::Value);
    }
    let coefficient = text.replace('.', "").parse().map_err(|_| Error::Value)?;
    Ok(ScalarValue::Decimal128(
        Some(coefficient),
        precision,
        scale as i8,
    ))
}

fn decode(kind: &DataType, value: &Value) -> Result<(Option<ScalarValue>, usize), Error> {
    match (kind, value) {
        (_, Value::NULL) => Ok((None, 1)),
        (DataType::Date32, Value::Date(year, month, day, 0, 0, 0, 0))
            if (1..=9999).contains(year) =>
        {
            let text = format!("{year:04}-{month:02}-{day:02}");
            let days = Date32Type::parse(&text).ok_or(Error::Value)?;
            Ok((Some(ScalarValue::Date32(Some(days))), text.len()))
        }
        (DataType::Int64, Value::Int(number)) => Ok((
            Some(ScalarValue::Int64(Some(*number))),
            number.to_string().len(),
        )),
        (DataType::Decimal128(precision, scale), Value::Bytes(bytes)) => {
            let scale = u8::try_from(*scale).map_err(|_| Error::Schema)?;
            Ok((Some(decimal(bytes, *precision, scale)?), bytes.len()))
        }
        _ => Err(Error::Value),
    }
}

pub(super) struct Output<'plan> {
    fields: &'plan [FieldRef],
    rows: Vec<Vec<Option<ScalarValue>>>,
    limits: Limits,
}

impl<'plan> Output<'plan> {
    pub(super) fn new(plan: &'plan CompiledQuery, limits: Limits) -> Result<Self, Error> {
        let fields = plan.logical_plan().schema().fields();
        if fields.iter().any(|field| {
            !matches!(
                field.data_type(),
                DataType::Int64 | DataType::Decimal128(..) | DataType::Date32
            )
        }) {
            return Err(Error::UnsupportedType);
        }
        Ok(Self {
            fields,
            rows: Vec::new(),
            limits,
        })
    }

    pub(super) fn push<'row>(
        &mut self,
        row: impl ExactSizeIterator<Item = Option<&'row Value>>,
    ) -> Result<(), Error> {
        if row.len() != self.fields.len() {
            return Err(Error::Schema);
        }
        if self.rows.len() >= self.limits.rows {
            return Err(Error::RowLimit);
        }
        let mut values = Vec::with_capacity(row.len());
        for (field, value) in self.fields.iter().zip(row) {
            let (cell, size) = decode(field.data_type(), value.ok_or(Error::Schema)?)?;
            self.limits.bytes = self
                .limits
                .bytes
                .checked_sub(size)
                .ok_or(Error::ByteLimit)?;
            values.push(cell);
        }
        self.rows.push(values);
        Ok(())
    }

    pub(super) fn finish(
        self,
        candidate: &DorisCandidate,
        wire: Vec<Column>,
    ) -> Result<QueryResult, Error> {
        let schema = candidate
            .validate_result(&wire, &self.rows)
            .map_err(|_| Error::Schema)?;
        Ok(QueryResult {
            wire,
            schema,
            rows: self.rows,
        })
    }
}
