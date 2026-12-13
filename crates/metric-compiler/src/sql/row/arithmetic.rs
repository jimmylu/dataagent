use datafusion::arrow::compute::kernels::numeric;
use datafusion::arrow::datatypes::{DataType, Field, FieldRef};
use datafusion::common::{Result, internal_err};
use datafusion::logical_expr::{
    ColumnarValue, Expr, ReturnFieldArgs, ScalarFunctionArgs, ScalarUDF, ScalarUDFImpl, Signature,
    Volatility,
};
use datafusion::physical_expr_common::datum::apply;

#[derive(Debug, PartialEq, Eq, Hash)]
pub(super) enum CheckedOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl CheckedOp {
    pub(super) fn call(self, left: Expr, right: Expr) -> Expr {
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
