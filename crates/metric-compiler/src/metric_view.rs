//! Spark metric view 0.1定义体的YAML读取。
//!
//! 按字段结构直接消费事件流，不构建通用YAML树；标量一律按文本读取，
//! 因此`version: 0.1`与`version: "0.1"`等价。SQL文本和名称由绑定器校验。

use std::str::Chars;

use yaml_rust2::Event;
use yaml_rust2::parser::{Parser, Tag};
use yaml_rust2::scanner::{ScanError, TScalarStyle};

use crate::{CompileError, ErrorCode, Stage};

/// 定义体在请求中的JSON Pointer；内部节点在其后继续寻址。
pub(crate) const PATH: &str = "/metric_view/definition";
/// 定义体YAML文本的最大字节数。
pub(crate) const MAX_DEFINITION_BYTES: usize = 64 * 1024;
/// 维度、度量各自的数量上限。
pub(crate) const MAX_ITEMS: usize = 32;
const VERSION: &str = "0.1";

/// 维度或度量的声明：公开名称与SQL表达式文本。
pub(crate) struct NamedExpr {
    pub name: String,
    pub expr: String,
}

/// 结构已校验的定义体。
pub(crate) struct MetricView {
    pub source: String,
    pub filter: Option<String>,
    pub dimensions: Vec<NamedExpr>,
    pub measures: Vec<NamedExpr>,
}

fn invalid(path: &str, message: impl Into<String>) -> CompileError {
    CompileError::new(
        ErrorCode::InvalidDefinition,
        Stage::Definition,
        path,
        message,
    )
}

fn syntax(error: &ScanError) -> CompileError {
    let marker = error.marker();
    invalid(
        PATH,
        format!(
            "YAML语法错误（第{}行第{}列）: {}",
            marker.line(),
            marker.col() + 1,
            error.info()
        ),
    )
}

/// 在JSON Pointer后追加一段，按RFC 6901转义。
fn child(path: &str, key: &str) -> String {
    format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"))
}

/// 值节点的形状；容器只报告开始，内容由调用方继续读取。
enum Node {
    Null,
    Text(String),
    Sequence,
    Mapping,
}

fn check_plain(anchor: usize, tag: Option<&Tag>, path: &str) -> Result<(), CompileError> {
    if anchor != 0 {
        return Err(invalid(path, "不支持YAML锚点"));
    }
    if tag.is_some() {
        return Err(invalid(path, "不支持显式YAML tag"));
    }
    Ok(())
}

/// 只有plain风格的空值写法表示null；带引号的同名文本仍是文本。
fn classify(event: Event, path: &str) -> Result<Node, CompileError> {
    match event {
        Event::Scalar(value, style, anchor, tag) => {
            check_plain(anchor, tag.as_ref(), path)?;
            let null = style == TScalarStyle::Plain
                && matches!(value.as_str(), "" | "~" | "null" | "Null" | "NULL");
            Ok(if null { Node::Null } else { Node::Text(value) })
        }
        Event::SequenceStart(anchor, tag) => {
            check_plain(anchor, tag.as_ref(), path)?;
            Ok(Node::Sequence)
        }
        Event::MappingStart(anchor, tag) => {
            check_plain(anchor, tag.as_ref(), path)?;
            Ok(Node::Mapping)
        }
        Event::Alias(_) => Err(invalid(path, "不支持YAML别名")),
        _ => Err(CompileError::internal("YAML事件流不符合预期")),
    }
}

fn optional_text(event: Event, path: &str) -> Result<Option<String>, CompileError> {
    match classify(event, path)? {
        Node::Null => Ok(None),
        Node::Text(value) => Ok(Some(value)),
        Node::Sequence | Node::Mapping => Err(invalid(path, "必须是标量")),
    }
}

fn required_text(event: Event, path: &str) -> Result<String, CompileError> {
    optional_text(event, path)?.ok_or_else(|| invalid(path, "不能为空"))
}

struct Reader<'a> {
    parser: Parser<Chars<'a>>,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            parser: Parser::new_from_str(text),
        }
    }

    fn next(&mut self) -> Result<Event, CompileError> {
        self.parser
            .next_token()
            .map(|(event, _)| event)
            .map_err(|error| syntax(&error))
    }

    /// 读取mapping的下一个键及其路径；mapping结束时返回None。
    /// 未知键与重复键都定位到该键。
    fn key(
        &mut self,
        path: &str,
        allowed: &[&str],
        seen: &mut Vec<String>,
    ) -> Result<Option<(String, String)>, CompileError> {
        let key = match self.next()? {
            Event::MappingEnd => return Ok(None),
            Event::Scalar(key, _, 0, None) => key,
            _ => return Err(invalid(path, "键必须是不带锚点和tag的标量")),
        };
        let key_path = child(path, &key);
        if !allowed.contains(&key.as_str()) {
            return Err(invalid(&key_path, format!("未知字段{key}")));
        }
        if seen.contains(&key) {
            return Err(invalid(&key_path, format!("字段{key}重复")));
        }
        seen.push(key.clone());
        Ok(Some((key, key_path)))
    }

    /// 读取维度或度量列表；省略值（null）等同空列表。
    fn items(&mut self, path: &str) -> Result<Vec<NamedExpr>, CompileError> {
        match classify(self.next()?, path)? {
            Node::Null => return Ok(Vec::new()),
            Node::Sequence => {}
            Node::Text(_) | Node::Mapping => return Err(invalid(path, "必须是列表")),
        }
        let mut items = Vec::new();
        loop {
            let event = self.next()?;
            if matches!(event, Event::SequenceEnd) {
                return Ok(items);
            }
            if items.len() == MAX_ITEMS {
                return Err(CompileError::new(
                    ErrorCode::ResourceLimit,
                    Stage::Request,
                    path,
                    format!("元素数量超过上限{MAX_ITEMS}"),
                ));
            }
            let item_path = format!("{path}/{}", items.len());
            if !matches!(classify(event, &item_path)?, Node::Mapping) {
                return Err(invalid(&item_path, "必须是包含name和expr的mapping"));
            }
            let (mut name, mut expr) = (None, None);
            let mut seen = Vec::new();
            while let Some((key, key_path)) = self.key(&item_path, &["name", "expr"], &mut seen)? {
                let value = required_text(self.next()?, &key_path)?;
                if key == "name" {
                    name = Some(value);
                } else {
                    expr = Some(value);
                }
            }
            let (Some(name), Some(expr)) = (name, expr) else {
                return Err(invalid(&item_path, "缺少name或expr"));
            };
            items.push(NamedExpr { name, expr });
        }
    }

    fn document(&mut self) -> Result<MetricView, CompileError> {
        if !matches!(self.next()?, Event::StreamStart) {
            return Err(CompileError::internal("YAML事件流缺少起始事件"));
        }
        if !matches!(self.next()?, Event::DocumentStart) {
            return Err(invalid(PATH, "定义体为空"));
        }
        if !matches!(classify(self.next()?, PATH)?, Node::Mapping) {
            return Err(invalid(PATH, "定义体根节点必须是mapping"));
        }
        let fields = ["version", "source", "filter", "dimensions", "measures"];
        let mut seen = Vec::new();
        let (mut source, mut filter) = (None, None);
        let (mut dimensions, mut measures) = (Vec::new(), Vec::new());
        while let Some((key, path)) = self.key(PATH, &fields, &mut seen)? {
            match key.as_str() {
                "version" => {
                    if required_text(self.next()?, &path)? != VERSION {
                        return Err(invalid(&path, format!("只支持version {VERSION}")));
                    }
                }
                "source" => source = Some(required_text(self.next()?, &path)?),
                "filter" => filter = optional_text(self.next()?, &path)?,
                "dimensions" => dimensions = self.items(&path)?,
                _ => measures = self.items(&path)?,
            }
        }
        if !seen.iter().any(|key| key == "version") {
            return Err(invalid(PATH, "缺少version"));
        }
        let Some(source) = source else {
            return Err(invalid(PATH, "缺少source"));
        };
        if measures.is_empty() {
            return Err(invalid(&child(PATH, "measures"), "至少需要一个度量"));
        }
        if !matches!(self.next()?, Event::DocumentEnd) {
            return Err(CompileError::internal("YAML文档未正常结束"));
        }
        if !matches!(self.next()?, Event::StreamEnd) {
            return Err(invalid(PATH, "只支持单个YAML文档"));
        }
        Ok(MetricView {
            source,
            filter,
            dimensions,
            measures,
        })
    }
}

/// 定义体尺寸预算；属于请求阶段，先于任何定义校验。
pub(crate) fn check_size(text: &str) -> Result<(), CompileError> {
    if text.len() > MAX_DEFINITION_BYTES {
        return Err(CompileError::new(
            ErrorCode::ResourceLimit,
            Stage::Request,
            PATH,
            format!("定义体超过{MAX_DEFINITION_BYTES}字节"),
        ));
    }
    Ok(())
}

/// 读取并校验定义体结构：单文档、根为mapping、无未知键/重复键/锚点/别名/tag。
///
/// 调用方先用[`check_size`]核对尺寸预算。
pub(crate) fn parse(text: &str) -> Result<MetricView, CompileError> {
    // 读取器以NUL作为流结束哨兵，放行会让其后的内容不经校验就被丢弃。
    if text.contains('\0') {
        return Err(invalid(PATH, "定义体不能包含NUL字符"));
    }
    // 语法错误优先于结构错误：先完整扫描一遍，再按字段结构读取。
    let text = strip_bom(text);
    let mut scan = Reader::new(text);
    while !matches!(scan.next()?, Event::StreamEnd) {}
    Reader::new(text).document()
}

/// 流首BOM不属于内容；读取器会把它并入第一个键。
fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}
