//! Metric View YAML（`0.1` 与 `1.1`）的结构评估与草稿生成。
use metric_compiler::contract::{Catalog, CompileRequest, MetricViewInput, SEMANTIC_PROFILE};
use metric_compiler::{CompileError, ErrorCode, validate_model};

use crate::document::Node;
use crate::expression::{self, Measures, Scope};
use crate::{Evaluation, Facts, Findings, child, rules, valid_name};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Version {
    V01,
    V11,
}

struct Item {
    name: String,
    expr: String,
}

struct Pass<'a> {
    version: Version,
    facts: Facts,
    root: &'a Node,
    out: Findings,
    /// 结构是否完整到可以写出草稿。
    complete: bool,
}

/// 来源写成表名时的各段。
fn table_name(text: &str) -> Option<Vec<&str>> {
    let name = !text.contains(|ch: char| ch.is_whitespace() || ch == '(');
    name.then(|| text.split('.').collect())
}

impl Pass<'_> {
    fn broken(&mut self, rule: &'static rules::Rule, path: &str, detail: &str) {
        self.out.add(rule, path, detail);
        self.complete = false;
    }

    fn keys(&mut self) {
        for (key, value) in self.root.map().unwrap_or_default() {
            let path = child("", key);
            match (key.as_str(), self.version) {
                ("version" | "source" | "filter" | "dimensions" | "measures", _)
                | ("fields", Version::V11) => {}
                ("comment" | "materialization" | "joins" | "parameters", Version::V11)
                    if *value == Node::Null => {}
                ("comment", Version::V11) => self.out.add(&rules::METADATA, &path, key),
                ("materialization", Version::V11) => {
                    self.out.add(&rules::MATERIALIZATION, &path, "");
                }
                ("joins", Version::V11) => self.broken(&rules::JOINS, &path, ""),
                ("parameters", Version::V11) => self.broken(&rules::PARAMETERS, &path, ""),
                _ => self.broken(&rules::UNKNOWN_KEY, &path, key),
            }
        }
    }

    fn items(&mut self, key: &str, measures: bool) -> Vec<Item> {
        let path = child("", key);
        let nodes = match self.root.get(key) {
            None | Some(Node::Null) => return Vec::new(),
            Some(Node::List(nodes)) => nodes,
            Some(_) => {
                self.broken(&rules::INVALID, &path, "必须是列表");
                return Vec::new();
            }
        };
        let scope = Scope::Columns {
            measures: match (measures, self.version) {
                (false, _) => Measures::Unknown,
                (true, Version::V01) => Measures::Unexecuted,
                (true, Version::V11) => Measures::Allowed,
            },
        };
        let mut items = Vec::new();
        for (index, node) in nodes.iter().enumerate() {
            let path = format!("{path}/{index}");
            let Some(entries) = node.map() else {
                self.broken(&rules::INVALID, &path, "必须是含 name 与 expr 的映射");
                continue;
            };
            for (key, value) in entries {
                let path = child(&path, key);
                match (key.as_str(), self.version) {
                    ("name" | "expr", _) => {}
                    (
                        "comment" | "display_name" | "format" | "synonyms" | "window",
                        Version::V11,
                    ) if *value == Node::Null => {}
                    ("comment" | "display_name" | "format" | "synonyms", Version::V11) => {
                        self.out.add(&rules::METADATA, &path, key);
                    }
                    ("window", Version::V11) if measures => {
                        self.broken(&rules::WINDOW, &path, "");
                    }
                    _ => self.broken(&rules::UNKNOWN_KEY, &path, key),
                }
            }
            let name = node.get("name").and_then(Node::text);
            let expr = node.get("expr").and_then(Node::text);
            let (Some(name), Some(expr)) = (name, expr) else {
                self.broken(&rules::INVALID, &path, "缺少文本的 name 或 expr");
                continue;
            };
            if !valid_name(name) {
                self.broken(&rules::NAME, &child(&path, "name"), name);
            }
            expression::check(
                expr,
                &child(&path, "expr"),
                &scope,
                &self.facts,
                &mut self.out,
            );
            items.push(Item {
                name: name.to_owned(),
                expr: expr.to_owned(),
            });
        }
        items
    }
}

/// YAML 双引号标量：任何文本都能原样读回。
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            ch if ch.is_control()
                || matches!(ch, '\u{85}' | '\u{2028}' | '\u{2029}' | '\u{feff}') =>
            {
                out.push_str(&format!("\\U{:08X}", u32::from(ch)));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn draft(source: &str, filter: Option<&str>, dimensions: &[Item], measures: &[Item]) -> String {
    let mut text = format!("version: 0.1\nsource: {}\n", quoted(source));
    if let Some(filter) = filter {
        text.push_str(&format!("filter: {}\n", quoted(filter)));
    }
    for (key, items) in [("dimensions", dimensions), ("measures", measures)] {
        if items.is_empty() {
            continue;
        }
        text.push_str(&format!("{key}:\n"));
        for item in items {
            // 名称已核对为小写标识符，不需要引号。
            text.push_str(&format!(
                "  - name: {}\n    expr: {}\n",
                item.name,
                quoted(&item.expr)
            ));
        }
    }
    text
}

/// 用本地模型校验草稿。`catalog` 自身的问题是请求错误，其余失败记为条目。
fn validate(
    draft: &str,
    catalog: &Catalog,
    dimensions: &str,
    out: &mut Findings,
) -> Result<(), CompileError> {
    // 视图名只用于校验；与 catalog 中的表同名会被本地拒绝，所以避开。
    let mut name = String::from("candidate");
    while name.len() < 63 && catalog.tables.iter().any(|table| table.name == name) {
        name.push('_');
    }
    let request = CompileRequest {
        input_dialect: "postgresql".to_owned(),
        semantic_profile: SEMANTIC_PROFILE.to_owned(),
        metric_view: MetricViewInput {
            name,
            definition: draft.to_owned(),
        },
        catalog: Catalog {
            tables: catalog.tables.clone(),
        },
        query: String::new(),
    };
    let Err(error) = validate_model((&request).into()) else {
        return Ok(());
    };
    if error.path.starts_with("/catalog") || error.code == ErrorCode::InternalError {
        return Err(error);
    }
    // 草稿与外部文档的条目顺序相同，本地路径去掉前缀后就是外部文档里的位置。
    let local = error
        .path
        .split_once("/definition")
        .map_or("", |(_, rest)| rest);
    let path = match local.strip_prefix("/dimensions") {
        Some(rest) => format!("{dimensions}{rest}"),
        None => local.to_owned(),
    };
    out.add(
        &rules::LOCAL_VALIDATION,
        &path,
        format_args!("{} {}", error.code.as_str(), error.message),
    );
    Ok(())
}

pub(crate) fn assess(root: &Node, catalog: Option<&Catalog>) -> Result<Evaluation, CompileError> {
    let mut out = Findings::default();
    let declared = root.get("version").and_then(Node::text).map(str::to_owned);
    let version = match declared.as_deref() {
        Some("0.1") => Some(Version::V01),
        Some("1.1") => {
            out.add(&rules::VERSION_UNEXECUTED, "/version", "");
            Some(Version::V11)
        }
        Some(other) => {
            out.add(&rules::VERSION_UNKNOWN, "/version", other);
            None
        }
        None => {
            out.add(&rules::INVALID, "/version", "缺少文本的 version");
            None
        }
    };
    // 不认识版本就不知道该按哪一套键来读，到此为止。
    let Some(version) = version else {
        return Ok(Evaluation {
            version: declared,
            findings: out,
            draft: None,
        });
    };
    let mut pass = Pass {
        version,
        facts: Facts::new(catalog, None),
        root,
        out,
        complete: true,
    };
    pass.keys();

    let source = root
        .get("source")
        .and_then(Node::text)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    match source {
        None => pass.broken(&rules::INVALID, "/source", "缺少文本的 source"),
        Some(text) => match table_name(text) {
            Some(parts) if parts.len() <= 3 && parts.iter().all(|part| valid_name(part)) => {
                pass.facts = Facts::new(catalog, Some(text));
            }
            Some(_) => pass.broken(&rules::NAME, "/source", text),
            None => {
                if let Some(query) = expression::query(text, "/source", &mut pass.out) {
                    pass.facts = Facts::new(catalog, Some(&query.table));
                    query.check("/source", &pass.facts, &mut pass.out);
                }
            }
        },
    }

    let filter = match root.get("filter") {
        None | Some(Node::Null) => None,
        Some(Node::Scalar { text, .. }) => {
            let scope = Scope::Columns {
                measures: Measures::Unknown,
            };
            expression::check(text, "/filter", &scope, &pass.facts, &mut pass.out);
            Some(text.as_str())
        }
        Some(_) => {
            pass.broken(&rules::INVALID, "/filter", "必须是文本");
            None
        }
    };

    let fields = version == Version::V11 && root.get("fields").is_some();
    if fields && root.get("dimensions").is_some() {
        pass.broken(
            &rules::INVALID,
            "/fields",
            "fields 与 dimensions 不能同时出现",
        );
    }
    let dimensions_key = if fields { "fields" } else { "dimensions" };
    let dimensions = pass.items(dimensions_key, false);
    let measures = pass.items("measures", true);

    let draft = match source {
        Some(source) if pass.complete => Some(draft(source, filter, &dimensions, &measures)),
        _ => None,
    };
    match (&draft, catalog) {
        (Some(draft), Some(catalog)) => {
            validate(draft, catalog, &child("", dimensions_key), &mut pass.out)?;
        }
        (Some(_), None) => pass.out.add(&rules::LOCAL_UNVALIDATED, "", ""),
        (None, _) => {}
    }
    Ok(Evaluation {
        version: declared,
        findings: pass.out,
        draft,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Node, read};

    /// 草稿里的引号文本经文档读取器读回原文，包括各种需要转义的字符。
    #[test]
    fn quoted_text_round_trips() -> Result<(), Box<dyn std::error::Error>> {
        for text in [
            "",
            "SUM(amount)",
            "a \"b\" 'c'",
            "back\\slash \\n",
            "line\nbreak\r\n\ttab",
            "bell\u{7} escape\u{1b} delete\u{7f}",
            "next\u{85}line sep\u{2028}para\u{2029}bom\u{feff}",
            "中文 – é 😀",
            ": # - { } [ ] , & * ! | > % @ `",
            " leading and trailing ",
        ] {
            let Node::Map(entries) = read(&format!("key: {}\n", quoted(text)))? else {
                return Err("根不是映射".into());
            };
            assert!(
                matches!(entries.as_slice(), [(key, Node::Scalar { text: value, plain: false })] if key == "key" && value == text),
                "{text:?} -> {entries:?}"
            );
        }
        Ok(())
    }
}
