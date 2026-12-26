//! 外部语义定义与本地模型格式的互操作评估。
//!
//! 评估只读、无状态：读入一份外部定义，按规则目录列出与本地模型的差异并给出判定。
//! 只有两侧都执行过且结果相同的写法才得到 `equivalent` 与本地定义草稿。
mod document;
mod expression;
mod ossie;
pub mod rules;
mod unity;

use std::fmt::Display;

use metric_compiler::contract::{Catalog, check_request_size, object};
use metric_compiler::{CompileError, ErrorCode, Stage};
use serde::{Deserialize, Deserializer, Serialize};

pub use document::MAX_DOCUMENT_BYTES;
pub use rules::{Applies, Kind, RULES, Rule};

/// 条目说明里引用原文的字符上限。
const MAX_DETAIL_CHARS: usize = 160;

/// 外部定义的格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// Unity Catalog 与 Spark 的 Metric View YAML。
    UnityMetricView,
    /// Apache Ossie 文档，Gravitino 2.0.0 导出的形状。
    Ossie,
}

impl Format {
    /// 判定所依据的参考。
    pub fn basis(self) -> &'static str {
        match self {
            Self::UnityMetricView => "differential:apache-spark-4.3.0",
            Self::Ossie => "specification:gravitino-2.0.0",
        }
    }
}

#[derive(Deserialize)]
struct Described(#[serde(deserialize_with = "object")] Catalog);

fn catalog<'de, Data: Deserializer<'de>>(data: Data) -> Result<Option<Catalog>, Data::Error> {
    Ok(Option::<Described>::deserialize(data)?.map(|described| described.0))
}

/// 评估请求。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssessRequest {
    pub format: Format,
    /// 外部定义的原文。
    pub document: String,
    /// 来源表的元数据；提供时草稿经本地模型校验。
    #[serde(default, deserialize_with = "catalog")]
    pub catalog: Option<Catalog>,
}

#[derive(Deserialize)]
struct Root(#[serde(deserialize_with = "object")] AssessRequest);

impl AssessRequest {
    /// 读取 JSON 请求体；根必须是对象，不接受未知键。
    pub fn from_json(bytes: &[u8]) -> Result<Self, CompileError> {
        check_request_size(bytes.len())?;
        serde_json::from_slice::<Root>(bytes)
            .map(|root| root.0)
            .map_err(|error| {
                CompileError::new(
                    ErrorCode::InvalidRequest,
                    Stage::Request,
                    "",
                    error.to_string(),
                )
            })
    }
}

/// 判定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// 没有任何差异条目，并且草稿通过了本地模型校验。
    Equivalent,
    /// 没有已知差异，但缺少执行依据或本地校验。
    Unverified,
    /// 至少一条 `divergent` 或 `unsupported`。
    Rejected,
}

/// 一条差异。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// 规则标识，稳定的机器合同。
    pub rule: &'static str,
    pub kind: Kind,
    /// 指向外部文档的 JSON Pointer；文档级条目为空串。
    pub path: String,
    pub message: String,
}

/// 评估结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Assessment {
    pub format: Format,
    /// 文档声明的版本文本。
    pub version: Option<String>,
    pub basis: &'static str,
    pub verdict: Verdict,
    pub findings: Vec<Finding>,
    /// 本地定义文本；只在 `equivalent` 时给出。
    pub draft: Option<String>,
}

/// 评估过程中累积的条目；同一规则在同一路径只记一次。
#[derive(Default)]
pub(crate) struct Findings(Vec<Finding>);

impl Findings {
    pub(crate) fn add(&mut self, rule: &'static Rule, path: &str, detail: impl Display) {
        if self
            .0
            .iter()
            .any(|finding| finding.rule == rule.id && finding.path == path)
        {
            return;
        }
        let detail = detail.to_string();
        let message = if detail.is_empty() {
            rule.summary.to_owned()
        } else if detail.chars().count() > MAX_DETAIL_CHARS {
            let head = detail.chars().take(MAX_DETAIL_CHARS).collect::<String>();
            format!("{}：{head}…", rule.summary)
        } else {
            format!("{}：{detail}", rule.summary)
        };
        self.0.push(Finding {
            rule: rule.id,
            kind: rule.kind,
            path: path.to_owned(),
            message,
        });
    }
}

/// Decimal 列的精度与标度；其他类型为 `None`。
type Shape = Option<(u8, u8)>;

/// 来源表里与规则有关的事实：各列的 Decimal 精度与标度。
pub(crate) struct Facts {
    /// `None` 表示不知道来源有哪些列：没有提供 catalog，或其中没有这张表。
    columns: Option<Vec<(String, Shape)>>,
}

fn decimal(tag: &str) -> Shape {
    let (precision, scale) = tag
        .strip_prefix("decimal(")?
        .strip_suffix(')')?
        .split_once(',')?;
    Some((precision.parse().ok()?, scale.parse().ok()?))
}

impl Facts {
    pub(crate) fn new(catalog: Option<&Catalog>, table: Option<&str>) -> Self {
        let found = catalog.and_then(|catalog| {
            catalog
                .tables
                .iter()
                .find(|candidate| Some(candidate.name.as_str()) == table)
        });
        let columns = found.map(|table| {
            table
                .columns
                .iter()
                .map(|column| (column.name.clone(), decimal(&column.data_type)))
                .collect()
        });
        Self { columns }
    }

    /// 是否知道来源的列。
    pub(crate) fn known(&self) -> bool {
        self.columns.is_some()
    }

    fn column(&self, name: &str) -> Option<Shape> {
        self.columns
            .as_ref()?
            .iter()
            .find_map(|(column, shape)| column.eq_ignore_ascii_case(name).then_some(*shape))
    }

    /// 列的标度；不是 Decimal 的列为 0，不认识的名称为 `None`。
    pub(crate) fn scale(&self, name: &str) -> Option<usize> {
        self.column(name)
            .map(|shape| shape.map_or(0, |(_, scale)| usize::from(scale)))
    }

    /// 列的平均值是否在两侧相同：精度不超过 34 的 Decimal。
    pub(crate) fn averages(&self, name: &str) -> bool {
        matches!(self.column(name), Some(Some((precision, _))) if precision <= 34)
    }
}

/// 两种格式各自的评估产物。
pub(crate) struct Evaluation {
    pub(crate) version: Option<String>,
    pub(crate) findings: Findings,
    /// 结构完整时写出的本地定义。
    pub(crate) draft: Option<String>,
}

/// 本地名称：小写 ASCII 标识符，1—63 字节。
pub(crate) fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    matches!(bytes.next(), Some(b'a'..=b'z' | b'_'))
        && bytes.all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_'))
        && name.len() <= 63
}

/// 在 JSON Pointer 后追加一个键。
pub(crate) fn child(path: &str, key: &str) -> String {
    format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"))
}

fn verdict(findings: &[Finding]) -> Verdict {
    let blocked = |finding: &Finding| matches!(finding.kind, Kind::Divergent | Kind::Unsupported);
    if findings.iter().any(blocked) {
        Verdict::Rejected
    } else if findings.is_empty() {
        Verdict::Equivalent
    } else {
        Verdict::Unverified
    }
}

/// 评估一份外部定义。
///
/// 文档读不成映射、超过上限或 `catalog` 不合法时返回错误；此后的任何问题都是条目。
pub fn assess(request: &AssessRequest) -> Result<Assessment, CompileError> {
    let root = document::read(&request.document)?;
    let catalog = request.catalog.as_ref();
    let evaluation = match request.format {
        Format::UnityMetricView => unity::assess(&root, catalog)?,
        Format::Ossie => ossie::assess(&root, catalog),
    };
    let findings = evaluation.findings.0;
    let verdict = verdict(&findings);
    Ok(Assessment {
        format: request.format,
        version: evaluation.version,
        basis: request.format.basis(),
        verdict,
        draft: evaluation.draft.filter(|_| verdict == Verdict::Equivalent),
        findings,
    })
}
