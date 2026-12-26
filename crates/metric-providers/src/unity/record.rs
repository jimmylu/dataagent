//! Unity Catalog 表描述到 `ObjectRecord` 的映射。纯函数；列表项与详情共用。

use std::collections::BTreeSet;

use metric_catalog::provider::{Fault, Field, ObjectRecord, ProviderError, Visibility};
use serde_json::Value;

pub const TABLE: &str = "table";
pub const VIEW: &str = "view";
pub const METRIC_VIEW: &str = "metric_view";
/// 定义原文的字节上限。
pub const MAX_DEFINITION_BYTES: usize = 128 << 10;
/// 字段类型文本的字节上限。
pub const MAX_TYPE_BYTES: usize = 1024;
const MAX_NAME_BYTES: usize = 255;
const MAX_POSITION: u64 = 9999;

fn plain(text: &str, limit: usize) -> bool {
    !text.is_empty() && text.len() <= limit && !text.chars().any(char::is_control)
}

/// 名称能否安全地成为全名的一段：全名以句点连接并整体作为一个路径段。
pub fn name(text: &str) -> bool {
    plain(text, MAX_NAME_BYTES) && !text.contains(['.', '/'])
}

/// `table_type` 对应的对象类型；未列出的类型不同步。
pub fn kind(table_type: &str) -> Option<&'static str> {
    match table_type {
        "MANAGED" | "EXTERNAL" => Some(TABLE),
        "VIEW" => Some(VIEW),
        "METRIC_VIEW" => Some(METRIC_VIEW),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mapped {
    /// 表类型不在映射表内。
    Skipped,
    /// 完整或部分可见的记录。
    Record(ObjectRecord),
    /// 身份可信但描述无法表达：字段、定义、依赖均未知的摘要。
    Defective(ObjectRecord),
}

fn fields(columns: &Value) -> Option<Vec<Field>> {
    let mut fields = Vec::new();
    for column in columns.as_array()? {
        let nullable = match column.get("nullable") {
            None | Some(Value::Null) => true,
            Some(Value::Bool(nullable)) => *nullable,
            Some(_) => return None,
        };
        let position = column["position"]
            .as_u64()
            .filter(|position| *position <= MAX_POSITION)
            .and_then(|position| u32::try_from(position + 1).ok())?;
        fields.push(Field {
            name: column["name"]
                .as_str()
                .filter(|text| plain(text, MAX_NAME_BYTES))?
                .to_owned(),
            native_type: column["type_text"]
                .as_str()
                .filter(|text| plain(text, MAX_TYPE_BYTES))?
                .to_owned(),
            nullable,
            position,
        });
    }
    Some(fields)
}

/// 外层的空表示缺陷，内层的空表示远端没有给出。
fn definition(table: &Value) -> Option<Option<String>> {
    match table.get("view_definition") {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(text)) if text.len() <= MAX_DEFINITION_BYTES => Some(Some(text.clone())),
        Some(_) => None,
    }
}

fn dependencies(table: &Value) -> Option<Option<Vec<Vec<String>>>> {
    let listed = match table.get("view_dependencies") {
        None | Some(Value::Null) => return Some(None),
        Some(Value::Object(entries)) => entries.get("dependencies"),
        Some(_) => return None,
    };
    let items = match listed {
        None | Some(Value::Null) => return Some(Some(Vec::new())),
        Some(Value::Array(items)) => items,
        Some(_) => return None,
    };
    let mut paths = Vec::with_capacity(items.len());
    for item in items {
        let full = item["table"]["table_full_name"]
            .as_str()
            .or_else(|| item["function"]["function_full_name"].as_str())?;
        let parts: Vec<&str> = full.split('.').collect();
        if parts.len() != 3 || !parts.iter().all(|part| name(part)) {
            return None;
        }
        paths.push(parts.into_iter().map(str::to_owned).collect());
    }
    Some(Some(paths))
}

/// `namespace` 是 `[catalog, schema]`。身份不可信时整体畸形。
pub fn map(namespace: &[String], table: &Value) -> Result<Mapped, ProviderError> {
    let [catalog, schema] = namespace else {
        return Err(ProviderError::Malformed);
    };
    let text = |key: &str| table[key].as_str().ok_or(ProviderError::Malformed);
    let (listed, id, remote) = (text("name")?, text("table_id")?, text("table_type")?);
    if !name(listed)
        || !plain(id, MAX_NAME_BYTES)
        || table["catalog_name"] != catalog.as_str()
        || table["schema_name"] != schema.as_str()
    {
        return Err(ProviderError::Malformed);
    }
    let Some(kind) = kind(remote) else {
        return Ok(Mapped::Skipped);
    };
    let summary = ObjectRecord {
        namespace: namespace.to_vec(),
        kind: kind.to_owned(),
        name: listed.to_owned(),
        id: Some(id.to_owned()),
        version: table["updated_at"].as_u64().map(|at| at.to_string()),
        fields: None,
        definition: None,
        dependencies: None,
        unknown: ["definition", "dependencies", "fields"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        visibility: Visibility::Full,
    };
    let (Some(fields), Some(definition), Some(dependencies)) = (
        fields(&table["columns"]),
        definition(table),
        dependencies(table),
    ) else {
        return Ok(Mapped::Defective(summary));
    };
    let browsed = table["browse_only"] == true;
    let stored = kind == TABLE;
    let (definition, dependencies) = match (browsed, stored) {
        (true, _) => (None, None),
        (false, true) => (Some(String::new()), Some(Vec::new())),
        (false, false) => (definition, dependencies),
    };
    let record = ObjectRecord {
        fields: Some(fields),
        definition,
        dependencies,
        unknown: BTreeSet::new(),
        visibility: if browsed {
            Visibility::Partial
        } else {
            Visibility::Full
        },
        ..summary.clone()
    };
    // 规范化载荷超过单对象上限时引擎会判整页畸形，这里先降为对象缺陷。
    match record.payload() {
        Err(Fault::Page) => Ok(Mapped::Defective(summary)),
        _ => Ok(Mapped::Record(record)),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use metric_catalog::provider::{Field, Visibility};
    use serde_json::json;

    use super::*;

    const SAMPLES: &str = include_str!("../../tests/fixtures/unity-0.8.0-tables.json");
    const YAML: &str = "version: 1.1\nsource: lab.sales.orders\ndimensions:\n  - name: region\n    expr: region\nmeasures:\n  - name: total\n    expr: SUM(amount)\n";

    fn sales() -> Vec<String> {
        vec!["lab".to_owned(), "sales".to_owned()]
    }

    fn sample(group: &str, name: &str) -> Value {
        let samples: Value = serde_json::from_str(SAMPLES).unwrap_or_default();
        let found = samples[group]
            .as_array()
            .and_then(|tables| tables.iter().find(|table| table["name"] == name))
            .cloned();
        match found {
            Some(table) => table,
            None => panic!("样本缺少 {group}/{name}"),
        }
    }

    fn record(table: &Value) -> ObjectRecord {
        match map(&sales(), table) {
            Ok(Mapped::Record(record)) => record,
            other => panic!("期望记录，得到 {other:?}"),
        }
    }

    fn field(name: &str, native: &str, nullable: bool, position: u32) -> Field {
        Field {
            name: name.to_owned(),
            native_type: native.to_owned(),
            nullable,
            position,
        }
    }

    fn parts(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|part| (*part).to_owned()).collect()
    }

    /// 改写样本的一个键；`Value::Null` 以外的 `None` 表示删除该键。
    fn with(mut table: Value, key: &str, value: Option<Value>) -> Value {
        if let Some(entries) = table.as_object_mut() {
            match value {
                Some(value) => entries.insert(key.to_owned(), value),
                None => entries.remove(key),
            };
        }
        table
    }

    fn column(mut table: Value, key: &str, value: Option<Value>) -> Value {
        table["columns"][0] = with(table["columns"][0].clone(), key, value);
        table
    }

    #[test]
    fn unity_records() {
        // 规格“表类型”表，逐行。
        for (remote, local) in [
            ("MANAGED", Some(TABLE)),
            ("EXTERNAL", Some(TABLE)),
            ("VIEW", Some(VIEW)),
            ("METRIC_VIEW", Some(METRIC_VIEW)),
            ("MATERIALIZED_VIEW", None),
            ("STREAMING_TABLE", None),
            ("FOREIGN", None),
            ("MANAGED_SHALLOW_CLONE", None),
            ("EXTERNAL_SHALLOW_CLONE", None),
            ("view", None),
            ("TABLE", None),
            ("", None),
        ] {
            assert_eq!(kind(remote), local, "{remote}");
        }
        assert_eq!((TABLE, VIEW, METRIC_VIEW), ("table", "view", "metric_view"));

        // 0.8.0 实测样本，完全可见。
        let orders = record(&sample("full", "orders"));
        assert_eq!(
            orders,
            ObjectRecord {
                namespace: sales(),
                kind: TABLE.to_owned(),
                name: "orders".to_owned(),
                id: Some("087a1060-7c4e-4733-8391-150c4b076aea".to_owned()),
                version: Some("1797541235166".to_owned()),
                fields: Some(vec![
                    field("id", "bigint", false, 1),
                    field("region", "string", true, 2),
                    field("amount", "decimal(12,3)", true, 3),
                ]),
                definition: Some(String::new()),
                dependencies: Some(Vec::new()),
                unknown: BTreeSet::new(),
                visibility: Visibility::Full,
            }
        );
        let path = vec![vec![
            "lab".to_owned(),
            "sales".to_owned(),
            "orders".to_owned(),
        ]];
        let metric = record(&sample("full", "mv_sales"));
        assert_eq!(
            (
                metric.kind.as_str(),
                metric.definition.as_deref(),
                metric.dependencies.as_ref(),
                metric.id.as_deref(),
                metric.version.as_deref(),
                metric.visibility,
            ),
            (
                METRIC_VIEW,
                Some(YAML),
                Some(&path),
                Some("c2c2d6fb-0c38-4cf9-bd30-d6db89dad01f"),
                Some("1797541235267"),
                Visibility::Full,
            )
        );
        assert_eq!(
            metric.fields,
            Some(vec![
                field("region", "string", true, 1),
                field("total", "decimal(22,3)", true, 2),
            ])
        );
        let view = record(&sample("full", "v_orders"));
        assert_eq!(
            (
                view.kind.as_str(),
                view.definition.as_deref(),
                view.dependencies.as_ref()
            ),
            (VIEW, Some("SELECT id FROM lab.sales.orders"), Some(&path))
        );
        assert!(view.unknown.is_empty() && metric.unknown.is_empty());

        // 仅浏览：字段与身份照常，定义与依赖未知。
        for (name, full) in [
            ("orders", &orders),
            ("mv_sales", &metric),
            ("v_orders", &view),
        ] {
            let browsed = record(&sample("browse", name));
            assert_eq!(browsed.visibility, Visibility::Partial, "{name}");
            assert_eq!((&browsed.definition, &browsed.dependencies), (&None, &None));
            assert_eq!(
                (
                    &browsed.kind,
                    &browsed.id,
                    &browsed.version,
                    &browsed.fields
                ),
                (&full.kind, &full.id, &full.version, &full.fields),
                "{name}"
            );
            assert!(browsed.payload().is_ok_and(|payload| {
                payload.contains("\"unknown\":[\"definition\",\"dependencies\"]")
            }));
        }
        // 完全可见的身份带 `browse_only: true` 的定义也不外传。
        let claimed = record(&with(
            sample("full", "v_orders"),
            "browse_only",
            Some(json!(true)),
        ));
        assert_eq!((claimed.definition, claimed.dependencies), (None, None));
        assert_eq!(claimed.visibility, Visibility::Partial);

        // 可缺省的部分。
        let base = sample("full", "v_orders");
        for (label, table, definition, dependencies) in [
            (
                "定义为空值",
                with(base.clone(), "view_definition", Some(Value::Null)),
                None,
                Some(path.clone()),
            ),
            (
                "定义缺失",
                with(base.clone(), "view_definition", None),
                None,
                Some(path.clone()),
            ),
            (
                "依赖缺失",
                with(base.clone(), "view_dependencies", None),
                Some("SELECT id FROM lab.sales.orders"),
                None,
            ),
            (
                "依赖为空值",
                with(base.clone(), "view_dependencies", Some(Value::Null)),
                Some("SELECT id FROM lab.sales.orders"),
                None,
            ),
            (
                "依赖列表为空",
                with(
                    base.clone(),
                    "view_dependencies",
                    Some(json!({"dependencies":[]})),
                ),
                Some("SELECT id FROM lab.sales.orders"),
                Some(Vec::new()),
            ),
            (
                "函数依赖",
                with(
                    base.clone(),
                    "view_dependencies",
                    Some(json!({"dependencies":[
                        {"table":null,"function":{"function_full_name":"lab.sales.mask"}},
                        {"table":{"table_full_name":"lab.sales.orders"}}]})),
                ),
                Some("SELECT id FROM lab.sales.orders"),
                Some(vec![
                    vec!["lab".to_owned(), "sales".to_owned(), "mask".to_owned()],
                    path[0].clone(),
                ]),
            ),
        ] {
            let found = record(&table);
            assert_eq!(found.definition.as_deref(), definition, "{label}");
            assert_eq!(found.dependencies, dependencies, "{label}");
            assert_eq!(found.visibility, Visibility::Full, "{label}");
        }
        let base = sample("full", "orders");
        for (label, table, nullable) in [
            ("可空缺失", column(base.clone(), "nullable", None), true),
            (
                "可空为空值",
                column(base.clone(), "nullable", Some(Value::Null)),
                true,
            ),
            (
                "可空为真",
                column(base.clone(), "nullable", Some(json!(true))),
                true,
            ),
            ("样本原值", base.clone(), false),
        ] {
            let fields = record(&table).fields.unwrap_or_default();
            assert_eq!(fields[0].nullable, nullable, "{label}");
        }
        for (label, value, version) in [
            ("缺失", None, None),
            ("负数", Some(json!(-1)), None),
            ("文本", Some(json!("1797541235166")), None),
            ("小数", Some(json!(1.5)), None),
            ("零", Some(json!(0)), Some("0")),
        ] {
            let found = record(&with(base.clone(), "updated_at", value));
            assert_eq!(found.version.as_deref(), version, "版本{label}");
        }
        // 列名可含空格；表名含空格也可成为路径段。
        let spaced = record(&column(base.clone(), "name", Some(json!("Sel ect"))));
        assert_eq!(spaced.fields.unwrap_or_default()[0].name, "Sel ect");
        assert_eq!(
            record(&with(base.clone(), "name", Some(json!("my table")))).name,
            "my table"
        );

        // 未列出的类型被跳过，不论其余内容。
        for remote in ["MATERIALIZED_VIEW", "STREAMING_TABLE", "FOREIGN", "LATER"] {
            let table = with(base.clone(), "table_type", Some(json!(remote)));
            assert_eq!(map(&sales(), &table), Ok(Mapped::Skipped), "{remote}");
        }
        assert_eq!(
            map(
                &sales(),
                &with(
                    with(base.clone(), "table_type", Some(json!("FOREIGN"))),
                    "columns",
                    None
                )
            ),
            Ok(Mapped::Skipped)
        );

        // 身份不可信：整体畸形。
        let long = "n".repeat(256);
        for (label, table) in [
            ("不是对象", json!(["orders"])),
            ("名称缺失", with(base.clone(), "name", None)),
            ("名称不是文本", with(base.clone(), "name", Some(json!(7)))),
            ("名称为空", with(base.clone(), "name", Some(json!("")))),
            ("名称含句点", with(base.clone(), "name", Some(json!("a.b")))),
            ("名称含斜杠", with(base.clone(), "name", Some(json!("a/b")))),
            (
                "名称含控制字符",
                with(base.clone(), "name", Some(json!("a\nb"))),
            ),
            ("名称过长", with(base.clone(), "name", Some(json!(long)))),
            ("标识缺失", with(base.clone(), "table_id", None)),
            ("标识为空", with(base.clone(), "table_id", Some(json!("")))),
            (
                "标识不是文本",
                with(base.clone(), "table_id", Some(json!(12))),
            ),
            (
                "标识过长",
                with(base.clone(), "table_id", Some(json!(long))),
            ),
            (
                "标识含控制字符",
                with(base.clone(), "table_id", Some(json!("a\u{0}b"))),
            ),
            ("类型缺失", with(base.clone(), "table_type", None)),
            (
                "类型不是文本",
                with(base.clone(), "table_type", Some(json!(1))),
            ),
            (
                "目录不符",
                with(base.clone(), "catalog_name", Some(json!("other"))),
            ),
            ("目录缺失", with(base.clone(), "catalog_name", None)),
            (
                "Schema 不符",
                with(base.clone(), "schema_name", Some(json!("Sales"))),
            ),
            // 跳过之前先核对身份。
            (
                "被跳过的类型名称含句点",
                with(
                    with(base.clone(), "table_type", Some(json!("FOREIGN"))),
                    "name",
                    Some(json!("a.b")),
                ),
            ),
        ] {
            assert_eq!(
                map(&sales(), &table),
                Err(ProviderError::Malformed),
                "{label}"
            );
        }
        for namespace in [
            vec!["lab".to_owned()],
            vec!["lab".to_owned(), "sales".to_owned(), "x".to_owned()],
        ] {
            assert_eq!(map(&namespace, &base), Err(ProviderError::Malformed));
        }
        assert!(name("orders") && name("my table") && name(&"n".repeat(255)));
        assert!(!name("") && !name("a.b") && !name("a/b") && !name("a\tb") && !name(&long));

        // 对象缺陷：只有身份可信的摘要。
        let view = sample("full", "v_orders");
        let wide: Vec<Value> = (0..300)
            .map(|position| {
                json!({"name":format!("c{position}"),"type_text":"x".repeat(1024),
                    "position":position,"nullable":true})
            })
            .collect();
        for (label, table) in [
            ("字段缺失", with(base.clone(), "columns", None)),
            (
                "字段不是数组",
                with(base.clone(), "columns", Some(json!({}))),
            ),
            (
                "列不是对象",
                with(base.clone(), "columns", Some(json!([1]))),
            ),
            ("列名缺失", column(base.clone(), "name", None)),
            ("列名为空", column(base.clone(), "name", Some(json!("")))),
            (
                "列名含控制字符",
                column(base.clone(), "name", Some(json!("a\u{7}"))),
            ),
            ("列名过长", column(base.clone(), "name", Some(json!(long)))),
            ("列类型缺失", column(base.clone(), "type_text", None)),
            (
                "列类型为空",
                column(base.clone(), "type_text", Some(json!(""))),
            ),
            (
                "列类型过长",
                column(base.clone(), "type_text", Some(json!("x".repeat(1025)))),
            ),
            (
                "列类型含控制字符",
                column(base.clone(), "type_text", Some(json!("int\n"))),
            ),
            ("位置缺失", column(base.clone(), "position", None)),
            (
                "位置为负",
                column(base.clone(), "position", Some(json!(-1))),
            ),
            (
                "位置过大",
                column(base.clone(), "position", Some(json!(10_000))),
            ),
            (
                "位置是小数",
                column(base.clone(), "position", Some(json!(0.5))),
            ),
            (
                "位置是文本",
                column(base.clone(), "position", Some(json!("0"))),
            ),
            (
                "可空不是布尔",
                column(base.clone(), "nullable", Some(json!("yes"))),
            ),
            (
                "定义过大",
                with(
                    view.clone(),
                    "view_definition",
                    Some(json!("x".repeat(MAX_DEFINITION_BYTES + 1))),
                ),
            ),
            (
                "定义不是文本",
                with(view.clone(), "view_definition", Some(json!(1))),
            ),
            (
                "依赖不是对象",
                with(
                    view.clone(),
                    "view_dependencies",
                    Some(json!("lab.sales.orders")),
                ),
            ),
            (
                "依赖列表不是数组",
                with(
                    view.clone(),
                    "view_dependencies",
                    Some(json!({"dependencies":"x"})),
                ),
            ),
            (
                "依赖全名两段",
                with(
                    view.clone(),
                    "view_dependencies",
                    Some(json!({"dependencies":[{"table":{"table_full_name":"sales.orders"}}]})),
                ),
            ),
            (
                "依赖全名四段",
                with(
                    view.clone(),
                    "view_dependencies",
                    Some(json!({"dependencies":[{"table":{"table_full_name":"a.b.c.d"}}]})),
                ),
            ),
            (
                "依赖全名有空段",
                with(
                    view.clone(),
                    "view_dependencies",
                    Some(json!({"dependencies":[{"table":{"table_full_name":"a..c"}}]})),
                ),
            ),
            (
                "依赖项没有目标",
                with(
                    view.clone(),
                    "view_dependencies",
                    Some(json!({"dependencies":[{"table":null,"function":null}]})),
                ),
            ),
            (
                "规范化载荷超过单对象上限",
                with(base.clone(), "columns", Some(Value::Array(wide))),
            ),
        ] {
            let Ok(Mapped::Defective(summary)) = map(&sales(), &table) else {
                panic!("{label}: 期望对象缺陷，得到 {:?}", map(&sales(), &table));
            };
            let kind = if table["table_type"] == "VIEW" {
                VIEW
            } else {
                TABLE
            };
            assert_eq!(
                summary,
                ObjectRecord {
                    namespace: sales(),
                    kind: kind.to_owned(),
                    name: table["name"].as_str().unwrap_or_default().to_owned(),
                    id: table["table_id"].as_str().map(str::to_owned),
                    version: table["updated_at"].as_u64().map(|at| at.to_string()),
                    fields: None,
                    definition: None,
                    dependencies: None,
                    unknown: parts(&["definition", "dependencies", "fields"]),
                    visibility: Visibility::Full,
                },
                "{label}"
            );
        }
        // 恰好在上限内的定义可以表达。
        let edge = record(&with(
            view.clone(),
            "view_definition",
            Some(json!("x".repeat(MAX_DEFINITION_BYTES))),
        ));
        assert_eq!(
            edge.definition.map(|text| text.len()),
            Some(MAX_DEFINITION_BYTES)
        );
        let typed = record(&column(
            base,
            "type_text",
            Some(json!("x".repeat(MAX_TYPE_BYTES))),
        ));
        assert_eq!(
            typed.fields.unwrap_or_default()[0].native_type.len(),
            MAX_TYPE_BYTES
        );
    }
}
