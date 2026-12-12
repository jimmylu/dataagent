use metric_compiler::contract::{Column, CompileRequest};
use serde_json::{Value, json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn request() -> Value {
    json!({"input_dialect":"postgresql", "semantic_profile":"metric_pg@1", "definition": {
        "name":"sales_metrics", "source":{"name":"sales", "columns":[{"name":"amount","type":"int64","nullable":true}]},
        "dimensions":[], "measures":[{"name":"revenue","expr":"SUM(amount)"}]
    }, "query":"SELECT MEASURE(revenue) AS revenue FROM sales_metrics"})
}

#[test]
fn rejects_unknown_fields_at_every_request_level() {
    for path in [
        "",
        "/definition",
        "/definition/source",
        "/definition/source/columns/0",
        "/definition/measures/0",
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
    assert!(parsed.definition.filter.is_none());
    let mut missing = request();
    missing
        .as_object_mut()
        .ok_or("请求不是对象")?
        .remove("query");
    assert!(serde_json::from_value::<CompileRequest>(missing).is_err());
    let mut input = request();
    input["definition"]["source"]["columns"][0]["type"] = json!("decimal");
    // 保留未知标签给绑定器产生UNSUPPORTED_TYPE，而不是反序列化时混为400。
    let parsed: CompileRequest = serde_json::from_value(input)?;
    assert_eq!(parsed.definition.source.columns[0].data_type, "decimal");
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
