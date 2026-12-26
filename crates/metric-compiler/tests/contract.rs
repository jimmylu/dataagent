use metric_compiler::contract::{Column, CompileRequest, SEMANTIC_PROFILE};
use serde_json::{Value, json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn rejects_positional_arrays_in_place_of_json_objects() -> TestResult {
    for (path, keys) in [
        (
            "",
            &[
                "input_dialect",
                "semantic_profile",
                "metric_view",
                "catalog",
                "query",
            ][..],
        ),
        ("/metric_view", &["name", "definition"]),
        ("/catalog", &["tables"]),
        ("/catalog/tables/0", &["name", "columns"]),
        ("/catalog/tables/0/columns/0", &["name", "type", "nullable"]),
    ] {
        let mut input = request();
        let object = input.pointer_mut(path).ok_or("fixture缺少字段")?;
        *object = Value::Array(keys.iter().map(|key| object[*key].clone()).collect());
        let result = CompileRequest::from_json(&serde_json::to_vec(&input)?);
        assert!(
            result.is_err_and(|error| error.code == metric_compiler::ErrorCode::InvalidRequest),
            "{path}接受了数组"
        );
    }
    Ok(())
}

fn request() -> Value {
    json!({
        "input_dialect": "postgresql",
        "semantic_profile": SEMANTIC_PROFILE,
        "metric_view": {
            "name": "sales_metrics",
            "definition": "version: \"0.1\"\nsource: sales\nmeasures:\n  - name: revenue\n    expr: SUM(amount)\n"
        },
        "catalog": {"tables": [
            {"name": "sales", "columns": [{"name": "amount", "type": "int64", "nullable": true}]}
        ]},
        "query": "SELECT MEASURE(revenue) AS revenue FROM sales_metrics"
    })
}

#[test]
fn rejects_unknown_fields_at_every_request_level() {
    for path in [
        "",
        "/metric_view",
        "/catalog",
        "/catalog/tables/0",
        "/catalog/tables/0/columns/0",
    ] {
        let mut input = request();
        if let Some(Value::Object(object)) = input.pointer_mut(path) {
            object.insert("unexpected".into(), json!(true));
        } else {
            panic!("测试fixture缺少路径: {path}");
        }
        let error = serde_json::from_value::<CompileRequest>(input).err();
        assert!(
            error
                .as_ref()
                .is_some_and(|e| e.to_string().contains("unknown field")),
            "路径{path}未拒绝未知字段: {error:?}"
        );
    }
}

#[test]
fn validates_shape_without_claiming_semantic_validation() -> TestResult {
    let parsed: CompileRequest = serde_json::from_value(request())?;
    assert_eq!(parsed.metric_view.name, "sales_metrics");
    for field in ["query", "catalog", "metric_view"] {
        let mut missing = request();
        missing.as_object_mut().ok_or("请求不是对象")?.remove(field);
        assert!(
            serde_json::from_value::<CompileRequest>(missing).is_err(),
            "缺少{field}未被拒绝"
        );
    }
    // 嵌套层级的必填字段与标量形状同样在反序列化时拒绝。
    for (parent, field) in [
        ("/metric_view", "name"),
        ("/metric_view", "definition"),
        ("/catalog", "tables"),
        ("/catalog/tables/0", "name"),
        ("/catalog/tables/0", "columns"),
        ("/catalog/tables/0/columns/0", "type"),
        ("/catalog/tables/0/columns/0", "nullable"),
    ] {
        let mut missing = request();
        missing
            .pointer_mut(parent)
            .and_then(Value::as_object_mut)
            .ok_or("测试fixture缺少路径")?
            .remove(field);
        assert!(
            serde_json::from_value::<CompileRequest>(missing).is_err(),
            "缺少{parent}/{field}未被拒绝"
        );
    }
    let mut structured = request();
    structured["metric_view"]["definition"] = json!({"version": "0.1", "source": "sales"});
    assert!(
        serde_json::from_value::<CompileRequest>(structured).is_err(),
        "definition必须是YAML文本而不是JSON对象"
    );
    let mut input = request();
    input["catalog"]["tables"][0]["columns"][0]["type"] = json!("decimal");
    input["metric_view"]["definition"] = json!("source: [");
    // 类型标签和定义体YAML留给绑定器分类诊断，而不是反序列化时混为400。
    let parsed: CompileRequest = serde_json::from_value(input)?;
    assert_eq!(parsed.catalog.tables[0].columns[0].data_type, "decimal");
    assert_eq!(parsed.metric_view.definition, "source: [");
    assert_eq!(
        serde_json::to_value(Column {
            name: "revenue".into(),
            data_type: "int64".into(),
            nullable: true
        })?,
        json!({"name":"revenue","type":"int64","nullable":true})
    );
    Ok(())
}
