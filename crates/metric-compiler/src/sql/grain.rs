use std::sync::Arc;

use datafusion::arrow::array::{Array, ArrayRef, Date32Array, TimestampMicrosecondArray};
use datafusion::arrow::compute::kernels::arity::try_binary;
use datafusion::arrow::compute::kernels::temporal::{DatePart, date_part};
use datafusion::arrow::datatypes::{DataType, Date32Type, Field, FieldRef};
use datafusion::arrow::error::ArrowError;
use datafusion::common::cast::{as_date32_array, as_int32_array, as_timestamp_microsecond_array};
use datafusion::common::{Result, ScalarValue, exec_err, internal_err};
use datafusion::logical_expr::{
    ColumnarValue, Expr, ReturnFieldArgs, ScalarFunctionArgs, ScalarUDF, ScalarUDFImpl, Signature,
    Volatility,
};

const MICROS_PER_DAY: i64 = 86_400_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimeGrain {
    Day,
    Week,
    Month,
    Quarter,
    Year,
}

impl TimeGrain {
    pub(crate) fn period_interval(self) -> Option<ScalarValue> {
        match self {
            TimeGrain::Day => Some(ScalarValue::new_interval_dt(1, 0)),
            TimeGrain::Month => Some(ScalarValue::new_interval_ym(0, 1)),
            TimeGrain::Year => Some(ScalarValue::new_interval_ym(1, 0)),
            _ => None,
        }
    }

    pub(super) fn parse(unit: &str) -> Option<Self> {
        [
            Self::Day,
            Self::Week,
            Self::Month,
            Self::Quarter,
            Self::Year,
        ]
        .into_iter()
        .find(|grain| grain.unit().eq_ignore_ascii_case(unit))
    }

    pub(crate) fn unit(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Quarter => "quarter",
            Self::Year => "year",
        }
    }

    pub(crate) fn call(self, input: Expr, data_type: DataType) -> Expr {
        ScalarUDF::from(DateTrunc {
            grain: self,
            name: format!("date_trunc_{}", self.unit()),
            signature: Signature::exact(vec![data_type], Volatility::Immutable),
        })
        .call(vec![input])
    }

    pub(crate) fn start(self, dates: &Date32Array) -> Result<Date32Array> {
        let part = match self {
            Self::Day => return Ok(dates.clone()),
            Self::Week => DatePart::DayOfWeekMonday1,
            Self::Month => DatePart::Day,
            Self::Quarter | Self::Year => DatePart::DayOfYear,
        };
        let positions = date_part(dates, part)?;
        if positions.null_count() != dates.null_count() {
            return exec_err!("DATE_TRUNC calendar date out of range");
        }
        let starts: Date32Array =
            try_binary(dates, as_int32_array(&positions)?, |day, position| {
                Ok(day - (position - 1))
            })?;
        if self != Self::Quarter {
            return Ok(starts);
        }
        let quarters = date_part(dates, DatePart::Quarter)?;
        Ok(try_binary(
            &starts,
            as_int32_array(&quarters)?,
            |first, quarter| {
                Date32Type::add_year_months_opt(first, (quarter - 1) * 3).ok_or_else(out_of_range)
            },
        )?)
    }

    fn truncate(self, input: &ArrayRef) -> Result<ArrayRef> {
        if input.data_type() == &DataType::Date32 {
            return Ok(Arc::new(self.start(as_date32_array(input)?)?));
        }
        let timestamps = as_timestamp_microsecond_array(input)?;
        let days: Date32Array = timestamps.unary(|time| time.div_euclid(MICROS_PER_DAY) as i32);
        let starts: TimestampMicrosecondArray = self.start(&days)?.try_unary(|day| {
            i64::from(day)
                .checked_mul(MICROS_PER_DAY)
                .ok_or_else(out_of_range)
        })?;
        Ok(Arc::new(starts.with_timezone("UTC")))
    }
}

fn out_of_range() -> ArrowError {
    ArrowError::ComputeError("DATE_TRUNC result out of range".into())
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub(crate) struct DateTrunc {
    pub(crate) grain: TimeGrain,
    name: String,
    signature: Signature,
}

impl ScalarUDFImpl for DateTrunc {
    fn name(&self) -> &str {
        &self.name
    }

    fn signature(&self) -> &Signature {
        &self.signature
    }

    fn return_type(&self, arg_types: &[DataType]) -> Result<DataType> {
        Ok(arg_types[0].clone())
    }

    fn return_field_from_args(&self, args: ReturnFieldArgs) -> Result<FieldRef> {
        let input = &args.arg_fields[0];
        Ok(Field::new(self.name(), input.data_type().clone(), input.is_nullable()).into())
    }

    fn invoke_with_args(&self, args: ScalarFunctionArgs) -> Result<ColumnarValue> {
        let [value] = args.args.as_slice() else {
            return internal_err!("DATE_TRUNC needs one bound temporal argument");
        };
        match value {
            ColumnarValue::Array(array) => self.grain.truncate(array).map(ColumnarValue::Array),
            ColumnarValue::Scalar(scalar) => {
                let array = self.grain.truncate(&scalar.to_array()?)?;
                Ok(ColumnarValue::Scalar(ScalarValue::try_from_array(
                    &array, 0,
                )?))
            }
        }
    }
}
