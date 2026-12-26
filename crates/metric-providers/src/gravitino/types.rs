//! Gravitino 类型的规范文本，以及它在 `jdbc-doris` 目录下期望对应的 Doris 类型。
//! 文本只用于展示与摘要；对照只用于核对，不参与同步。

use serde_json::Value;

const MAX_DEPTH: usize = 16;
const MAX_ATOM_BYTES: usize = 255;
/// 类型文本的字节上限。
pub const MAX_TYPE_BYTES: usize = 1024;

/// 类型 JSON 的规范文本；形状不在规格表内、嵌套过深或文本过长时为空。
pub fn render(value: &Value) -> Option<String> {
    let mut text = String::new();
    write(value, 0, &mut text)?;
    (text.len() <= MAX_TYPE_BYTES).then_some(text)
}

fn write(value: &Value, depth: usize, out: &mut String) -> Option<()> {
    if depth >= MAX_DEPTH || out.len() > MAX_TYPE_BYTES {
        return None;
    }
    let shape = match value {
        Value::String(text) => {
            out.push_str(atom(text)?);
            return Some(());
        }
        Value::Object(shape) => shape,
        _ => return None,
    };
    match shape.get("type")?.as_str()? {
        "struct" => {
            out.push_str("struct<");
            for (index, field) in shape.get("fields")?.as_array()?.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                let name = atom(field.get("name")?.as_str()?)?;
                if name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                {
                    out.push_str(name);
                } else {
                    out.push_str(&serde_json::to_string(name).ok()?);
                }
                out.push(':');
                write(field.get("type")?, depth + 1, out)?;
            }
            out.push('>');
        }
        "list" => {
            out.push_str("list<");
            write(shape.get("elementType")?, depth + 1, out)?;
            out.push('>');
        }
        "map" => {
            out.push_str("map<");
            write(shape.get("keyType")?, depth + 1, out)?;
            out.push(',');
            write(shape.get("valueType")?, depth + 1, out)?;
            out.push('>');
        }
        "union" => {
            out.push_str("union<");
            for (index, member) in shape.get("types")?.as_array()?.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write(member, depth + 1, out)?;
            }
            out.push('>');
        }
        "unparsed" => {
            out.push_str("unparsed(");
            out.push_str(atom(shape.get("unparsedType")?.as_str()?)?);
            out.push(')');
        }
        "external" => {
            out.push_str("external(");
            out.push_str(atom(shape.get("catalogString")?.as_str()?)?);
            out.push(')');
        }
        _ => return None,
    }
    Some(())
}

fn atom(text: &str) -> Option<&str> {
    (!text.is_empty() && text.len() <= MAX_ATOM_BYTES && !text.chars().any(char::is_control))
        .then_some(text)
}

/// 类型文本在 `jdbc-doris` 目录下期望的 Doris `DESC` 类型；未列出的返回空。
pub fn doris_type(native: &str) -> Option<String> {
    let fixed = match native {
        "boolean" => "boolean",
        "byte" => "tinyint",
        "short" => "smallint",
        "integer" => "int",
        "long" => "bigint",
        "float" => "float",
        "double" => "double",
        "date" => "date",
        "string" => "text",
        "timestamp(0)" => "datetime",
        "external(largeint)" => "largeint",
        "external(json)" => "json",
        _ => return sized(native),
    };
    Some(fixed.to_owned())
}

fn sized(native: &str) -> Option<String> {
    let (head, rest) = native.split_once('(')?;
    let arguments = rest.strip_suffix(')')?;
    match head {
        "decimal" => {
            let (precision, scale) = arguments.split_once(',')?;
            let (precision, scale) = (number(precision)?, number(scale)?);
            ((1..=38).contains(&precision) && scale <= precision).then(|| native.to_owned())
        }
        "char" => (1..=255)
            .contains(&number(arguments)?)
            .then(|| native.to_owned()),
        "varchar" => (1..=65533)
            .contains(&number(arguments)?)
            .then(|| native.to_owned()),
        "timestamp" => {
            let precision = number(arguments)?;
            (1..=6)
                .contains(&precision)
                .then(|| format!("datetime({precision})"))
        }
        _ => None,
    }
}

/// 十进制无符号整数，不接受前导零、符号与空白。
fn number(text: &str) -> Option<u32> {
    let plain = !text.is_empty()
        && text.len() <= 5
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    if plain { text.parse().ok() } else { None }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn text(value: Value) -> Option<String> {
        render(&value)
    }

    #[test]
    fn gravitino_types() {
        // 规格“类型文本”表，逐行。
        let rendered = [
            (json!("long"), "long"),
            (json!("decimal(12,3)"), "decimal(12,3)"),
            (json!("timestamp(6)"), "timestamp(6)"),
            (
                json!({"type":"struct","fields":[
                    {"name":"a","type":"integer","nullable":true},
                    {"name":"b c","type":"string","nullable":false}]}),
                "struct<a:integer,\"b c\":string>",
            ),
            (
                json!({"type":"list","elementType":"integer","containsNull":true}),
                "list<integer>",
            ),
            (
                json!({"type":"map","keyType":"string","valueType":
                    {"type":"list","elementType":"long","containsNull":false},
                    "valueContainsNull":true}),
                "map<string,list<long>>",
            ),
            (
                json!({"type":"union","types":["integer","string"]}),
                "union<integer,string>",
            ),
            (
                json!({"type":"unparsed","unparsedType":"geometry"}),
                "unparsed(geometry)",
            ),
            (
                json!({"type":"external","catalogString":"largeint"}),
                "external(largeint)",
            ),
        ];
        for (value, expected) in rendered {
            assert_eq!(text(value.clone()).as_deref(), Some(expected), "{value}");
        }

        // 形状不在表内、缺键、空文本、控制字符、过长、过深。
        let mut deep = json!("integer");
        for _ in 0..MAX_DEPTH {
            deep = json!({"type":"list","elementType":deep,"containsNull":true});
        }
        let mut nested = json!("integer");
        for _ in 0..MAX_DEPTH - 1 {
            nested = json!({"type":"list","elementType":nested,"containsNull":true});
        }
        assert!(text(nested).is_some());
        let rejected = [
            json!(null),
            json!(7),
            json!(""),
            json!("a\nb"),
            json!("x".repeat(MAX_ATOM_BYTES + 1)),
            json!(["long"]),
            json!({}),
            json!({"type":"tuple","types":["long"]}),
            json!({"type":"struct"}),
            json!({"type":"struct","fields":[{"type":"long"}]}),
            json!({"type":"struct","fields":[{"name":"","type":"long"}]}),
            json!({"type":"struct","fields":[{"name":"a"}]}),
            json!({"type":"list"}),
            json!({"type":"map","keyType":"string"}),
            json!({"type":"union","types":"long"}),
            json!({"type":"unparsed"}),
            json!({"type":"unparsed","unparsedType":""}),
            json!({"type":"external","catalogString":7}),
            json!({"type":"external","catalogString":"a\u{0}b"}),
            json!({"type":"external","catalogString":"x".repeat(MAX_TYPE_BYTES)}),
            json!({"type":"union","types":vec!["x".repeat(200); 6]}),
            deep,
        ];
        for value in rejected {
            assert_eq!(text(value.clone()), None, "{value}");
        }
        assert_eq!(
            text(json!("x".repeat(MAX_ATOM_BYTES))).map(|text| text.len()),
            Some(MAX_ATOM_BYTES)
        );

        // 规格“对照”表，逐行；未列出的一律为空。
        let mapped = [
            ("boolean", "boolean"),
            ("byte", "tinyint"),
            ("short", "smallint"),
            ("integer", "int"),
            ("long", "bigint"),
            ("float", "float"),
            ("double", "double"),
            ("date", "date"),
            ("decimal(12,3)", "decimal(12,3)"),
            ("decimal(38,10)", "decimal(38,10)"),
            ("char(8)", "char(8)"),
            ("varchar(32)", "varchar(32)"),
            ("timestamp(0)", "datetime"),
            ("timestamp(3)", "datetime(3)"),
            ("timestamp(6)", "datetime(6)"),
            ("string", "text"),
            ("external(largeint)", "largeint"),
            ("external(json)", "json"),
        ];
        for (native, expected) in mapped {
            assert_eq!(doris_type(native).as_deref(), Some(expected), "{native}");
        }
        for native in [
            "",
            "Long",
            "long ",
            "binary",
            "uuid",
            "timestamp",
            "timestamp(7)",
            "timestamp(06)",
            "timestamp_tz(6)",
            "decimal(12)",
            "decimal(0,0)",
            "decimal(39,1)",
            "decimal(5,6)",
            "decimal(012,3)",
            "decimal(12, 3)",
            "char(0)",
            "char(256)",
            "varchar(0)",
            "varchar(65534)",
            "varchar(x)",
            "external(unknown)",
            "external(bit)",
            "external(bitmap)",
            "unparsed(bigint)",
            "list<integer>",
            "struct<a:integer>",
        ] {
            assert_eq!(doris_type(native), None, "{native}");
        }

        // 2.0.0 实测样本：列顺序、文本与对照。数组、映射、结构体列被远端报告为 integer，
        // 这里只证明渲染忠实于远端；与 Doris 的差异由真实核对（H6006）给出。
        let sample: Value = match serde_json::from_str(include_str!(
            "../../tests/fixtures/gravitino-2.0.0-types.json"
        )) {
            Ok(sample) => sample,
            Err(error) => panic!("fixture: {error}"),
        };
        let observed: Vec<(String, Option<String>, Option<String>)> = sample["table"]["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|column| {
                let native = render(&column["type"]);
                let doris = native.as_deref().and_then(doris_type);
                (
                    column["name"].as_str().unwrap_or_default().to_owned(),
                    native,
                    doris,
                )
            })
            .collect();
        let expected = [
            ("k", "long", Some("bigint")),
            ("c_bool", "boolean", Some("boolean")),
            ("c_tiny", "byte", Some("tinyint")),
            ("c_small", "short", Some("smallint")),
            ("c_int", "integer", Some("int")),
            ("c_big", "long", Some("bigint")),
            ("c_large", "external(largeint)", Some("largeint")),
            ("c_float", "float", Some("float")),
            ("c_double", "double", Some("double")),
            ("c_dec", "decimal(12,3)", Some("decimal(12,3)")),
            ("c_dec38", "decimal(38,10)", Some("decimal(38,10)")),
            ("c_date", "date", Some("date")),
            ("c_dt", "timestamp(0)", Some("datetime")),
            ("c_dt3", "timestamp(3)", Some("datetime(3)")),
            ("c_dt6", "timestamp(6)", Some("datetime(6)")),
            ("c_char", "char(8)", Some("char(8)")),
            ("c_varchar", "varchar(32)", Some("varchar(32)")),
            ("c_string", "string", Some("text")),
            ("c_json", "external(json)", Some("json")),
            ("c_variant", "external(unknown)", None),
            ("c_ipv4", "external(unknown)", None),
            ("c_ipv6", "external(unknown)", None),
            ("c_array", "integer", Some("int")),
            ("c_map", "integer", Some("int")),
            ("c_struct", "integer", Some("int")),
        ];
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(name, native, doris)| {
                (
                    name.to_owned(),
                    Some(native.to_owned()),
                    doris.map(str::to_owned),
                )
            })
            .collect();
        assert_eq!(observed, expected);
    }
}
