use datafusion::arrow::compute::kernels::numeric;
use datafusion::arrow::datatypes::{DataType, Field, FieldRef};
use datafusion::common::{Result, internal_err};
use datafusion::logical_expr::expr_fn::cast;
use datafusion::logical_expr::{
    ColumnarValue, Expr, ReturnFieldArgs, ScalarFunctionArgs, ScalarUDF, ScalarUDFImpl, Signature,
    Volatility,
};
use datafusion::physical_expr_common::datum::apply;

use super::{CompileError, ScalarType, Scope};

#[derive(Debug, PartialEq, Eq, Hash)]
pub(crate) enum CheckedOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl CheckedOp {
    pub(super) fn decimal(
        self,
        left: (Expr, ScalarType),
        right: (Expr, ScalarType),
        scope: &Scope<'_>,
    ) -> Result<(Expr, ScalarType), CompileError> {
        let widen = |(value, kind)| {
            let (precision, scale) = match kind {
                ScalarType::Decimal(precision, scale) => (precision, scale),
                ScalarType::Int64 => (19, 0),
                _ => return Err(scope.type_error("Decimal算术需要数值".into())),
            };
            Ok((
                cast(value, DataType::Decimal256(precision, scale)),
                precision,
                scale,
            ))
        };
        let (left, first, first_scale) = widen(left)?;
        let (right, second, second_scale) = widen(right)?;
        let (value, precision, scale) = match self {
            Self::Add | Self::Sub => {
                let scale = first_scale.max(second_scale);
                let whole = (first - first_scale as u8).max(second - second_scale as u8);
                let value = if self == Self::Add {
                    left + right
                } else {
                    left - right
                };
                (value, whole + scale as u8 + 1, scale)
            }
            Self::Mul => (left * right, first + second, first_scale + second_scale),
            _ => return Err(scope.type_error("Decimal不支持行级除法或取余".into())),
        };
        let kind = ScalarType::decimal(precision.min(38), scale)
            .ok_or_else(|| scope.type_error("Decimal计算结果小数位超过38".into()))?;
        Ok((cast(value, kind.data_type()), kind))
    }

    pub(crate) fn call(self, left: Expr, right: Expr) -> Expr {
        ScalarUDF::from(CheckedArithmetic {
            operation: self,
            signature: Signature::exact(vec![DataType::Int64; 2], Volatility::Immutable),
        })
        .call(vec![left, right])
    }
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct CheckedArithmetic {
    operation: CheckedOp,
    signature: Signature,
}

impl ScalarUDFImpl for CheckedArithmetic {
    fn name(&self) -> &str {
        match self.operation {
            CheckedOp::Add => "checked_add",
            CheckedOp::Sub => "checked_sub",
            CheckedOp::Mul => "checked_mul",
            CheckedOp::Div => "checked_div",
            CheckedOp::Rem => "checked_rem",
        }
    }

    fn signature(&self) -> &Signature {
        &self.signature
    }

    fn return_type(&self, _arg_types: &[DataType]) -> Result<DataType> {
        Ok(DataType::Int64)
    }

    fn return_field_from_args(&self, args: ReturnFieldArgs) -> Result<FieldRef> {
        let nullable = args.arg_fields.iter().any(|field| field.is_nullable());
        Ok(Field::new(self.name(), DataType::Int64, nullable).into())
    }

    fn invoke_with_args(&self, args: ScalarFunctionArgs) -> Result<ColumnarValue> {
        let [left, right] = args.args.as_slice() else {
            return internal_err!("{}需要两个整数参数", self.name());
        };
        let kernel = match self.operation {
            CheckedOp::Add => numeric::add,
            CheckedOp::Sub => numeric::sub,
            CheckedOp::Mul => numeric::mul,
            CheckedOp::Div => numeric::div,
            CheckedOp::Rem => numeric::rem,
        };
        apply(left, right, kernel)
    }
}
