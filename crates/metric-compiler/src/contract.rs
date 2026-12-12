//! 传输合同；反序列化只校验形状，名称、类型标签和SQL由后续绑定器校验。
use serde::{Deserialize, Serialize};

/// 首切片唯一接受的语义profile。
pub const SEMANTIC_PROFILE: &str = "metric_pg@1";
/// 响应中声明的能力范围；不是完整Spark能力下限。
pub const CAPABILITY_SET: &str = "semantic_compile_v1";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompileRequest {
    pub input_dialect: String,
    pub semantic_profile: String,
    pub metric_view: MetricViewInput,
    pub catalog: Catalog,
    pub query: String,
}

/// 视图名称与定义体；定义体是Spark metric view 0.1结构的YAML文本，由绑定器解析。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetricViewInput {
    pub name: String,
    pub definition: String,
}

/// 物理表元数据文档；生产环境由数据目录或元数据接口提供。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub tables: Vec<Table>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// 以点分隔的1—3段全名，例如`main.shop.sales`。
    pub name: String,
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Column {
    pub name: String,
    #[serde(rename = "type")]
    pub data_type: String,
    pub nullable: bool,
}

#[derive(Debug, Serialize)]
pub struct CompileResponse {
    pub semantic_profile: String,
    pub capability_set: String,
    pub output_schema: Vec<Column>,
    pub logical_plan: LogicalPlanDescription,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Serialize)]
pub struct LogicalPlanDescription {
    pub format: String,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub code: String,
    pub stage: String,
    pub path: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct ErrorResponse {
    pub error: Diagnostic,
}
