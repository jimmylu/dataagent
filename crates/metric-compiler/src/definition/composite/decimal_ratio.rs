use std::sync::Arc;

use datafusion::arrow::array::{AsArray, Decimal128Builder};
use datafusion::arrow::datatypes::{DataType, Decimal256Type, i256};
use datafusion::common::{Result, exec_datafusion_err, internal_err};
use datafusion::logical_expr::{
    ColumnarValue, Expr, ScalarFunctionArgs, ScalarUDF, ScalarUDFImpl, Signature, Volatility,
    expr_fn::cast,
};

use super::{BoundColumn, ScalarType};

const SCALE: i8 = 6;
const RESULT: ScalarType = ScalarType::Decimal(38, SCALE);

pub(super) fn bind(left: Expr, first: i8, right: Expr, second: i8) -> BoundColumn {
    let numerator = DataType::Decimal256(76, first);
    let denominator = DataType::Decimal256(76, second);
    let function = ScalarUDF::from(DecimalRatio {
        signature: Signature::exact(
            vec![numerator.clone(), denominator.clone()],
            Volatility::Immutable,
        ),
        shift: SCALE + second - first,
    });
    BoundColumn {
        expr: function.call(vec![cast(left, numerator), cast(right, denominator)]),
        data_type: RESULT,
        nullable: true,
    }
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct DecimalRatio {
    signature: Signature,
    shift: i8,
}

fn rounded(left: i256, right: i256, factor: i256, scale_left: bool) -> Option<i128> {
    let negative = (left < i256::ZERO) != (right < i256::ZERO);
    let mut numerator = left.checked_abs()?;
    let mut denominator = right.checked_abs()?;
    if scale_left {
        numerator = numerator.checked_mul(factor)?;
    } else {
        denominator = denominator.checked_mul(factor)?;
    }
    let quotient = numerator.checked_div(denominator)?;
    let remainder = numerator.checked_sub(quotient.checked_mul(denominator)?)?;
    let increment = remainder >= denominator.checked_sub(remainder)?;
    let result = quotient.to_i128()?.checked_add(i128::from(increment))?;
    (result < 10_i128.pow(38)).then_some(if negative { -result } else { result })
}

impl ScalarUDFImpl for DecimalRatio {
    fn name(&self) -> &str {
        "checked_decimal_ratio"
    }

    fn signature(&self) -> &Signature {
        &self.signature
    }

    fn return_type(&self, _arg_types: &[DataType]) -> Result<DataType> {
        Ok(RESULT.data_type())
    }

    fn invoke_with_args(&self, args: ScalarFunctionArgs) -> Result<ColumnarValue> {
        let arrays = ColumnarValue::values_to_arrays(&args.args)?;
        let [left, right] = arrays.as_slice() else {
            return internal_err!("比例需要两个参数");
        };
        let (Some(left), Some(right)) = (
            left.as_primitive_opt::<Decimal256Type>(),
            right.as_primitive_opt::<Decimal256Type>(),
        ) else {
            return internal_err!("比例需要 Decimal256 参数");
        };
        let factor = i256::from_i128(10)
            .checked_pow(self.shift.unsigned_abs().into())
            .ok_or_else(|| exec_datafusion_err!("Decimal scale overflow"))?;
        let mut output =
            Decimal128Builder::with_capacity(left.len()).with_precision_and_scale(38, SCALE)?;
        for pair in left.iter().zip(right) {
            match pair {
                (Some(value), Some(divisor)) if divisor != i256::ZERO => {
                    let result = rounded(value, divisor, factor, self.shift >= 0)
                        .ok_or_else(|| exec_datafusion_err!("Decimal ratio overflow"))?;
                    output.append_value(result);
                }
                _ => output.append_null(),
            }
        }
        Ok(ColumnarValue::Array(Arc::new(output.finish())))
    }
}
