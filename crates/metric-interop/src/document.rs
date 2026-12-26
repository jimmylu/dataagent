//! 把外部文档读成受限的树：只有映射、序列与标量，不展开任何引用。
use metric_compiler::{CompileError, ErrorCode, Stage};
use yaml_rust2::Event;
use yaml_rust2::parser::Parser;
use yaml_rust2::scanner::TScalarStyle;

/// 文档原文的字节上限，与本地定义相同。
pub const MAX_DOCUMENT_BYTES: usize = 64 * 1024;
const MAX_DEPTH: usize = 16;
const MAX_NODES: usize = 4096;
const PATH: &str = "/document";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Node {
    /// 空值：`~`、`null` 或缺省。
    Null,
    /// 标量文本；`plain` 表示没有引号。
    Scalar {
        text: String,
        plain: bool,
    },
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Node {
    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Self::Scalar { text, .. } => Some(text),
            _ => None,
        }
    }

    pub(crate) fn list(&self) -> Option<&[Node]> {
        match self {
            Self::List(items) => Some(items),
            _ => None,
        }
    }

    pub(crate) fn map(&self) -> Option<&[(String, Node)]> {
        match self {
            Self::Map(entries) => Some(entries),
            _ => None,
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Node> {
        self.map()?
            .iter()
            .find_map(|(name, value)| (name == key).then_some(value))
    }
}

fn invalid(message: &str) -> CompileError {
    CompileError::new(
        ErrorCode::InvalidDefinition,
        Stage::Definition,
        PATH,
        message,
    )
}

fn limit(message: &str) -> CompileError {
    CompileError::new(ErrorCode::ResourceLimit, Stage::Definition, PATH, message)
}

struct Reader<'a> {
    parser: Parser<std::str::Chars<'a>>,
    nodes: usize,
}

impl Reader<'_> {
    fn next(&mut self) -> Result<Event, CompileError> {
        self.parser
            .next_token()
            .map(|(event, _)| event)
            .map_err(|_| invalid("文档不是合法的YAML或JSON"))
    }

    fn plain(anchor: usize, tagged: bool) -> Result<(), CompileError> {
        if anchor != 0 {
            return Err(invalid("不支持YAML锚点"));
        }
        if tagged {
            return Err(invalid("不支持YAML显式tag"));
        }
        Ok(())
    }

    fn node(&mut self, event: Event, depth: usize) -> Result<Node, CompileError> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err(limit("文档节点数超过4096"));
        }
        if depth > MAX_DEPTH {
            return Err(limit("文档嵌套超过16层"));
        }
        match event {
            Event::Scalar(text, style, anchor, tag) => {
                Self::plain(anchor, tag.is_some())?;
                let plain = style == TScalarStyle::Plain;
                if plain && matches!(text.as_str(), "" | "~" | "null" | "Null" | "NULL") {
                    Ok(Node::Null)
                } else {
                    Ok(Node::Scalar { text, plain })
                }
            }
            Event::SequenceStart(anchor, tag) => {
                Self::plain(anchor, tag.is_some())?;
                let mut items = Vec::new();
                loop {
                    let event = self.next()?;
                    if matches!(event, Event::SequenceEnd) {
                        return Ok(Node::List(items));
                    }
                    items.push(self.node(event, depth + 1)?);
                }
            }
            Event::MappingStart(anchor, tag) => {
                Self::plain(anchor, tag.is_some())?;
                let mut entries: Vec<(String, Node)> = Vec::new();
                loop {
                    let key = match self.next()? {
                        Event::MappingEnd => return Ok(Node::Map(entries)),
                        Event::Scalar(key, _, 0, None) => key,
                        _ => return Err(invalid("映射的键必须是没有锚点与tag的文本")),
                    };
                    if entries.iter().any(|(name, _)| *name == key) {
                        return Err(invalid("映射中有重复的键"));
                    }
                    let event = self.next()?;
                    let value = self.node(event, depth + 1)?;
                    entries.push((key, value));
                }
            }
            Event::Alias(_) => Err(invalid("不支持YAML别名")),
            _ => Err(invalid("文档结构不完整")),
        }
    }
}

/// 读取单个文档，根必须是映射。JSON 作为 YAML 的流式写法读取。
pub(crate) fn read(text: &str) -> Result<Node, CompileError> {
    if text.len() > MAX_DOCUMENT_BYTES {
        return Err(limit("文档超过64 KiB"));
    }
    // 读取器以 NUL 作为流结束哨兵，放行会让其后的内容不经检查就被丢弃。
    if text.contains('\0') {
        return Err(invalid("文档不能包含NUL字符"));
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = Reader {
        parser: Parser::new_from_str(text),
        nodes: 0,
    };
    if !matches!(reader.next()?, Event::StreamStart) {
        return Err(invalid("文档结构不完整"));
    }
    if !matches!(reader.next()?, Event::DocumentStart) {
        return Err(invalid("文档为空"));
    }
    let event = reader.next()?;
    let root = reader.node(event, 1)?;
    if !matches!(reader.next()?, Event::DocumentEnd) {
        return Err(invalid("文档结构不完整"));
    }
    if !matches!(reader.next()?, Event::StreamEnd) {
        return Err(invalid("只接受单个文档"));
    }
    if root.map().is_none() {
        return Err(invalid("文档的根必须是映射"));
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(text: &str) -> Option<ErrorCode> {
        read(text).err().map(|error| {
            assert_eq!(
                (error.stage, error.path.as_str()),
                (Stage::Definition, PATH)
            );
            error.code
        })
    }

    /// H6203 的文档读取部分：受限树与每一种读取错误。
    #[test]
    fn reads_restricted_tree() -> Result<(), CompileError> {
        let root = read("a: 1\nb: 'x'\nc: [~, {d: null}]\ne:\n")?;
        assert_eq!(
            root,
            Node::Map(vec![
                (
                    "a".into(),
                    Node::Scalar {
                        text: "1".into(),
                        plain: true
                    }
                ),
                (
                    "b".into(),
                    Node::Scalar {
                        text: "x".into(),
                        plain: false
                    }
                ),
                (
                    "c".into(),
                    Node::List(vec![Node::Null, Node::Map(vec![("d".into(), Node::Null)])])
                ),
                ("e".into(), Node::Null),
            ])
        );
        // JSON 与带 BOM 的文本同样读成映射；加引号的 null 是文本。
        let json = read("\u{feff}{\"a\": \"x\\\"y\\u00e9\", \"b\": [1, null, \"null\"]}")?;
        assert_eq!(json.get("a").and_then(Node::text), Some("x\"y\u{e9}"));
        assert_eq!(
            json.get("b").and_then(Node::list).map(<[Node]>::len),
            Some(3)
        );
        assert_eq!(
            json.get("b").and_then(Node::list).map(|items| &items[2]),
            Some(&Node::Scalar {
                text: "null".into(),
                plain: false
            })
        );

        let invalid = ErrorCode::InvalidDefinition;
        for text in [
            "",
            "# 只有注释\n",
            "a: [",
            "- a\n",
            "text",
            "a: &x 1\n",
            "a: &x [1]\nb: *x\n",
            "a: !!str 1\n",
            "a: !custom {b: 1}\n",
            "a: 1\na: 2\n",
            "{\"a\": 1, \"a\": 2}",
            "[a]: 1\n",
            "a: 1\n---\nb: 2\n",
            "a: 1\n\0b: [",
        ] {
            assert_eq!(code(text), Some(invalid), "{text:?}");
        }

        // 上限：字节、嵌套与节点数，边界内通过。
        let limit = ErrorCode::ResourceLimit;
        let padded = |size: usize| format!("a: '{}'\n", "x".repeat(size - 6));
        assert_eq!(code(&padded(MAX_DOCUMENT_BYTES)), None);
        assert_eq!(code(&padded(MAX_DOCUMENT_BYTES + 1)), Some(limit));
        let nested = |depth: usize| format!("{}1{}", "{a: ".repeat(depth), "}".repeat(depth));
        assert_eq!(code(&nested(MAX_DEPTH - 1)), None);
        assert_eq!(code(&nested(MAX_DEPTH)), Some(limit));
        let wide = |count: usize| format!("a: [{}]\n", vec!["1"; count].join(","));
        assert_eq!(code(&wide(MAX_NODES - 2)), None);
        assert_eq!(code(&wide(MAX_NODES - 1)), Some(limit));
        Ok(())
    }
}
