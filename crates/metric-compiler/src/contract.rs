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
    pub definition: Definition,
    pub query: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub name: String,
    pub source: Source,
    pub filter: Option<String>,
    pub dimensions: Vec<NamedExpression>,
    pub measures: Vec<NamedExpression>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedExpression {
    pub name: String,
    pub expr: String,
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
