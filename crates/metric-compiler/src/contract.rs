//! 传输合同；反序列化只校验形状，名称、类型标签和SQL由后续绑定器校验。
use crate::{CompileError, ErrorCode, Stage};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{MapAccess, Visitor, value::MapAccessDeserializer},
};

pub const MAX_REQUEST_BYTES: usize = 256 * 1024;

/// 首切片唯一接受的语义profile。
pub const SEMANTIC_PROFILE: &str = "metric_pg@1";
/// 响应中声明的能力范围；不是完整Spark能力下限。
pub const CAPABILITY_SET: &str = "semantic_compile_v1";
pub const SQL_SOURCE_CAPABILITY_SET: &str = "semantic_compile_sql_source_v1";

#[derive(Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
struct Object<T>(#[serde(deserialize_with = "object")] T);

pub fn object<'de, Data: Deserializer<'de>, Model: Deserialize<'de>>(
    data: Data,
) -> Result<Model, Data::Error> {
    struct ObjectVisitor<Model>(std::marker::PhantomData<Model>);

    impl<'de, Model: Deserialize<'de>> Visitor<'de> for ObjectVisitor<Model> {
        type Value = Model;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("JSON对象")
        }

        fn visit_map<Map: MapAccess<'de>>(self, map: Map) -> Result<Model, Map::Error> {
            Model::deserialize(MapAccessDeserializer::new(map))
        }
    }

    data.deserialize_map(ObjectVisitor(std::marker::PhantomData))
}

pub fn objects<'de, Data: Deserializer<'de>, Model: Deserialize<'de>>(
    data: Data,
) -> Result<Vec<Model>, Data::Error> {
    let items = Vec::<Object<Model>>::deserialize(data)?;
    Ok(items.into_iter().map(|item| item.0).collect())
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CompileRequest {
    pub input_dialect: String,
    pub semantic_profile: String,
    #[serde(deserialize_with = "object")]
    pub metric_view: MetricViewInput,
    #[serde(deserialize_with = "object")]
    pub catalog: Catalog,
    pub query: String,
}

impl CompileRequest {
    pub fn from_json(bytes: &[u8]) -> Result<Self, CompileError> {
        check_request_size(bytes.len())?;
        serde_json::from_slice::<Object<Self>>(bytes)
            .map(|request| request.0)
            .map_err(|error| invalid_json("", error))
    }
}

pub fn check_request_size(size: usize) -> Result<(), CompileError> {
    if size > MAX_REQUEST_BYTES {
        return Err(CompileError::new(
            ErrorCode::ResourceLimit,
            Stage::Request,
            "",
            "请求体超过256 KiB",
        ));
    }
    Ok(())
}

fn invalid_json(path: &str, error: serde_json::Error) -> CompileError {
    CompileError::new(
        ErrorCode::InvalidRequest,
        Stage::Request,
        path,
        error.to_string(),
    )
}

/// 视图名称与定义体；定义体是Spark metric view 0.1结构的YAML文本，由绑定器解析。
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MetricViewInput {
    pub name: String,
    pub definition: String,
}

/// 物理表元数据文档；生产环境由数据目录或元数据接口提供。
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    #[serde(deserialize_with = "objects")]
    pub tables: Vec<Table>,
}

impl Catalog {
    pub fn from_json(bytes: &[u8]) -> Result<Self, CompileError> {
        serde_json::from_slice::<Object<Self>>(bytes)
            .map(|catalog| catalog.0)
            .map_err(|error| invalid_json("/catalog", error))
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// 以点分隔的1—3段全名，例如`main.shop.sales`。
    pub name: String,
    #[serde(deserialize_with = "objects")]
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

impl From<CompileError> for ErrorResponse {
    fn from(error: CompileError) -> Self {
        let error = if error.code == ErrorCode::InternalError {
            CompileError::internal("编译器内部错误")
        } else {
            error
        };
        Self {
            error: Diagnostic {
                code: error.code.as_str().into(),
                stage: error.stage.as_str().into(),
                path: error.path,
                message: error.message,
            },
        }
    }
}
