//! Apache Ossie 文档的评估，形状以 Gravitino 2.0.0 导出的 `0.2.0.dev0` 为准。
use metric_compiler::contract::Catalog;

use crate::document::Node;
use crate::expression::{self, Measures, Scope};
use crate::{Evaluation, Facts, Findings, child, rules, valid_name};

const VERSION: &str = "0.2.0.dev0";
const DIALECT: &str = "ANSI_SQL";
/// 根部、数据集与指标可以带的描述性键。
const DESCRIPTIVE: [&str; 3] = ["description", "ai_context", "custom_extensions"];
/// 字段另有 `label`。`expression` 与 dialect 条目不接受任何描述性键。
const FIELD_DESCRIPTIVE: [&str; 4] = ["description", "ai_context", "custom_extensions", "label"];

/// 数据集名与它的字段；布尔值表示字段就是同名的来源列。
type Dataset = (String, Vec<(String, bool)>);

struct Pass<'a> {
    catalog: Option<&'a Catalog>,
    out: Findings,
}

impl Pass<'_> {
    fn invalid(&mut self, path: &str, detail: &str) {
        self.out.add(&rules::INVALID, path, detail);
    }

    /// 逐个键归类。Gravitino 2.0.0 对每个键都校验是否定义、是否非空以及取值形状：
    /// 未定义的键记 `structure.unknown_key`，值为 null 记 `structure.invalid`；
    /// 描述性键的取值形状符合时才记 `metadata.dropped`。
    fn keys(&mut self, node: &Node, path: &str, known: &[&str], descriptive: &[&str]) {
        for (key, value) in node.map().unwrap_or_default() {
            let path = child(path, key);
            let is_known = known.contains(&key.as_str());
            if !is_known && !descriptive.contains(&key.as_str()) {
                self.out.add(&rules::UNKNOWN_KEY, &path, key);
            } else if *value == Node::Null {
                self.invalid(&path, "不能为 null");
            } else if !is_known {
                let shaped = match key.as_str() {
                    "description" | "label" => matches!(value, Node::Scalar { .. }),
                    "ai_context" => matches!(value, Node::Scalar { .. } | Node::Map(_)),
                    _ => value
                        .list()
                        .is_some_and(|items| items.iter().all(|item| item.map().is_some())),
                };
                if shaped {
                    self.out.add(&rules::METADATA, &path, key);
                } else {
                    self.invalid(&path, "取值形状不符合 Apache Ossie");
                }
            }
        }
    }

    /// 取列表里的映射；键缺失时为空。
    fn maps<'n>(&mut self, parent: &'n Node, key: &str, path: &str) -> Vec<(String, &'n Node)> {
        let path = child(path, key);
        let nodes = match parent.get(key) {
            None | Some(Node::Null) => return Vec::new(),
            Some(Node::List(nodes)) => nodes,
            Some(_) => {
                self.invalid(&path, "必须是列表");
                return Vec::new();
            }
        };
        let mut maps = Vec::new();
        for (index, node) in nodes.iter().enumerate() {
            let path = format!("{path}/{index}");
            if node.map().is_some() {
                maps.push((path, node));
            } else {
                self.invalid(&path, "必须是映射");
            }
        }
        maps
    }

    /// 条目的名称；`seen` 用来发现重名。
    fn name<'n>(&mut self, node: &'n Node, path: &str, seen: &mut Vec<&'n str>) -> Option<&'n str> {
        let path = child(path, "name");
        let Some(name) = node.get("name").and_then(Node::text) else {
            self.invalid(&path, "缺少文本的 name");
            return None;
        };
        if !valid_name(name) {
            self.out.add(&rules::NAME, &path, name);
        }
        if seen.contains(&name) {
            self.invalid(&path, "名称重复");
        }
        seen.push(name);
        Some(name)
    }

    /// 取出 `ANSI_SQL` 方言的表达式文本与它的位置。
    fn expression<'n>(&mut self, node: &'n Node, path: &str) -> Option<(&'n str, String)> {
        let path = child(path, "expression");
        let Some(expression) = node.get("expression").filter(|value| value.map().is_some()) else {
            self.invalid(&path, "缺少 expression 映射");
            return None;
        };
        self.keys(expression, &path, &["dialects"], &[]);
        let mut found = None;
        for (path, entry) in self.maps(expression, "dialects", &path) {
            self.keys(entry, &path, &["dialect", "expression"], &[]);
            let dialect = entry.get("dialect").and_then(Node::text);
            let text = entry.get("expression").and_then(Node::text);
            match (dialect, text) {
                (Some(DIALECT), Some(text)) if found.is_none() => {
                    found = Some((text, child(&path, "expression")));
                }
                (Some(DIALECT), Some(_)) => self.invalid(&path, "ANSI_SQL 方言重复"),
                (Some(other), Some(_)) => self.out.add(&rules::OSSIE_DIALECT_IGNORED, &path, other),
                _ => self.invalid(&path, "缺少文本的 dialect 或 expression"),
            }
        }
        if found.is_none() {
            self.out.add(&rules::OSSIE_DIALECT_MISSING, &path, "");
        }
        found
    }

    fn datatype(&mut self, node: &Node, path: &str) {
        let path = child(path, "datatype");
        match node.get("datatype") {
            None | Some(Node::Null) => {}
            Some(Node::Scalar { text, .. }) => match text.as_str() {
                "String" | "Integer" | "Decimal" | "Boolean" | "Date" | "DateTime" => {
                    self.out.add(&rules::OSSIE_DECLARATION, &path, text);
                }
                "Float" | "Time" | "DateTimeTz" | "Opaque" => {
                    self.out.add(&rules::OSSIE_DATATYPE, &path, text);
                }
                _ => self.invalid(&path, "不认识的 datatype"),
            },
            Some(_) => self.invalid(&path, "datatype 必须是文本"),
        }
    }

    /// 只有声明作用的键：存在就记一条。
    fn declared(&mut self, node: &Node, path: &str, keys: &[&str]) {
        for key in keys {
            if node.get(key).is_some_and(|value| *value != Node::Null) {
                self.out
                    .add(&rules::OSSIE_DECLARATION, &child(path, key), key);
            }
        }
    }

    fn dataset(&mut self, node: &Node, path: &str, name: &str) -> (Dataset, Facts) {
        self.keys(
            node,
            path,
            &["name", "source", "primary_key", "unique_keys", "fields"],
            &DESCRIPTIVE,
        );
        self.declared(node, path, &["primary_key", "unique_keys"]);
        let source_path = child(path, "source");
        let source = node.get("source").and_then(Node::text);
        let table =
            source.filter(|text| text.split('.').count() == 3 && text.split('.').all(valid_name));
        match (source, table) {
            (None, _) => self.invalid(&source_path, "缺少文本的 source"),
            (Some(text), None) => self.out.add(&rules::OSSIE_SOURCE, &source_path, text),
            (Some(_), Some(_)) => {}
        }
        let facts = Facts::new(self.catalog, table);
        let scope = Scope::Columns {
            measures: Measures::Unknown,
        };
        let mut fields = Vec::new();
        let mut seen = Vec::new();
        for (path, field) in self.maps(node, "fields", path) {
            self.keys(
                field,
                &path,
                &["name", "expression", "dimension", "datatype"],
                &FIELD_DESCRIPTIVE,
            );
            self.declared(field, &path, &["dimension"]);
            self.datatype(field, &path);
            let name = self.name(field, &path, &mut seen);
            let expression = self.expression(field, &path);
            if let Some((text, path)) = &expression {
                expression::check(text, path, &scope, &facts, &mut self.out);
            }
            if let Some(name) = name {
                let column = expression.is_some_and(|(text, _)| expression::names(text, name));
                fields.push((name.to_owned(), column));
            }
        }
        ((name.to_owned(), fields), facts)
    }
}

pub(crate) fn assess(root: &Node, catalog: Option<&Catalog>) -> Evaluation {
    let mut pass = Pass {
        catalog,
        out: Findings::default(),
    };
    pass.out.add(&rules::OSSIE_UNEXECUTED, "", "");
    let version = root.get("version").and_then(Node::text);
    match version {
        Some(VERSION) => {}
        Some(other) => pass.out.add(&rules::OSSIE_VERSION, "/version", other),
        None => pass.invalid("/version", "缺少文本的 version"),
    }
    pass.keys(
        root,
        "",
        &["version", "name", "datasets", "relationships", "metrics"],
        &DESCRIPTIVE,
    );
    pass.name(root, "", &mut Vec::new());

    let nodes = pass.maps(root, "datasets", "");
    match nodes.len() {
        0 => pass.invalid("/datasets", "至少需要一个数据集"),
        1 => {}
        count => pass.out.add(
            &rules::OSSIE_DATASETS,
            "/datasets",
            format_args!("共 {count} 个"),
        ),
    }
    let mut datasets = Vec::new();
    let mut facts = Facts::new(catalog, None);
    let mut seen = Vec::new();
    for (path, node) in nodes {
        if let Some(name) = pass.name(node, &path, &mut seen) {
            let (dataset, known) = pass.dataset(node, &path, name);
            // 指标的标度与平均值只按第一个数据集判断；多个数据集另有规则拒绝。
            if datasets.is_empty() {
                facts = known;
            }
            datasets.push(dataset);
        }
    }

    if root
        .get("relationships")
        .is_some_and(|value| !matches!(value, Node::Null) && value.list() != Some(&[]))
    {
        pass.out
            .add(&rules::OSSIE_RELATIONSHIPS, "/relationships", "");
    }

    let scope = Scope::Fields(&datasets);
    let mut seen = Vec::new();
    for (path, metric) in pass.maps(root, "metrics", "") {
        pass.keys(
            metric,
            &path,
            &["name", "expression", "datatype"],
            &DESCRIPTIVE,
        );
        pass.datatype(metric, &path);
        pass.name(metric, &path, &mut seen);
        if let Some((text, path)) = pass.expression(metric, &path) {
            expression::check(text, &path, &scope, &facts, &mut pass.out);
        }
    }
    Evaluation {
        version: version.map(str::to_owned),
        findings: pass.out,
        draft: None,
    }
}
