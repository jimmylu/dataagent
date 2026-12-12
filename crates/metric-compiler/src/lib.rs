//! 语义编译基座；尚无公共请求编译入口。

pub mod contract;

use datafusion::arrow::datatypes::DataType;
use datafusion::functions_aggregate::expr_fn::sum;
use datafusion::logical_expr::{Expr, expr_fn::cast};

/// 为已绑定的int64列构造精确SUM，最终转换超出int64范围时返回执行错误。
///
/// 使用Decimal256的宽累加器避免原生int64 SUM绕回；调用方负责验证输入列类型。
/// 此规则只处理聚合表达式，不提供公开字段绑定或MEASURE展开。
pub fn checked_int64_sum(column: Expr) -> Expr {
    cast(
        sum(cast(column, DataType::Decimal256(76, 0))),
        DataType::Int64,
    )
}
