//! `POST /v1/interop/assess` 的成功应答与错误表。
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const DEFINITION: &str = "version: 0.1\nsource: sales\ndimensions:\n  - name: area\n    expr: region\nmeasures:\n  - name: revenue\n    expr: SUM(amount)\n";

fn catalog() -> Value {
    json!({"tables":[{"name":"sales","columns":[
        {"name":"region","type":"utf8","nullable":true},
        {"name":"amount","type":"decimal(12,2)","nullable":true}
    ]}]})
}

fn fixture(document: &str) -> Value {
    json!({"format":"unity_metric_view","document":document,"catalog":catalog()})
}

async fn post(
    app: &Router,
    body: String,
    media: &str,
    status: u16,
) -> Result<Value, Box<dyn std::error::Error>> {
    let request = Request::post("/v1/interop/assess")
        .header("content-type", media)
        .body(Body::from(body))?;
    let response = app.clone().oneshot(request).await?;
    let actual = response.status();
    let value: Value = serde_json::from_slice(&to_bytes(response.into_body(), 512 * 1024).await?)?;
    assert_eq!(actual, status, "{value}");
    Ok(value)
}

fn error(value: &Value, code: &str, stage: &str, path: &str) {
    assert_eq!(keys(value), ["error"], "{value}");
    let diagnostic = &value["error"];
    assert_eq!(diagnostic["code"], code, "{value}");
    assert_eq!(diagnostic["stage"], stage, "{value}");
    assert_eq!(diagnostic["path"], path, "{value}");
    assert!(
        diagnostic["message"]
            .as_str()
            .is_some_and(|text| !text.is_empty())
    );
}

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .map(|object| object.keys().map(String::as_str).collect())
        .unwrap_or_default()
}

/// H6206：成功应答的键集合与取值、错误表的每一行。并发满时的 503 见
/// `src/tests.rs` 的 `assess_shares_compiler_capacity`。
#[tokio::test]
async fn assess_endpoint() -> TestResult {
    let app = metric_api::app()?;
    let media = "application/json";
    let all = ["basis", "draft", "findings", "format", "verdict", "version"];

    // 等价：没有条目，给出草稿。
    let value = post(&app, fixture(DEFINITION).to_string(), media, 200).await?;
    assert_eq!(keys(&value), all);
    assert_eq!(value["format"], "unity_metric_view");
    assert_eq!(value["version"], "0.1");
    assert_eq!(value["basis"], "differential:apache-spark-4.3.0");
    assert_eq!(value["verdict"], "equivalent");
    assert_eq!(value["findings"], json!([]));
    assert_eq!(
        value["draft"],
        "version: 0.1\nsource: \"sales\"\ndimensions:\n  - name: area\n    expr: \"region\"\nmeasures:\n  - name: revenue\n    expr: \"SUM(amount)\"\n"
    );

    // 拒绝也是成功的评估：200，条目带规则、种类与位置，没有草稿。
    let divided = DEFINITION.replace("SUM(amount)", "SUM(amount) / COUNT(*)");
    let value = post(
        &app,
        fixture(&divided).to_string(),
        "Application/JSON; charset=utf-8",
        200,
    )
    .await?;
    assert_eq!(keys(&value), all);
    assert_eq!(value["verdict"], "rejected");
    assert_eq!(value["draft"], Value::Null);
    let findings = value["findings"].as_array().ok_or("findings")?;
    assert_eq!(findings.len(), 1);
    assert_eq!(keys(&findings[0]), ["kind", "message", "path", "rule"]);
    assert_eq!(findings[0]["rule"], "division.operator");
    assert_eq!(findings[0]["kind"], "divergent");
    assert_eq!(findings[0]["path"], "/measures/0/expr");

    // 不带 catalog（缺省或 null）：未经本地校验，至多未验证。
    for body in [
        json!({"format":"unity_metric_view","document":DEFINITION}),
        json!({"format":"unity_metric_view","document":DEFINITION,"catalog":null}),
    ] {
        let value = post(&app, body.to_string(), media, 200).await?;
        assert_eq!(value["verdict"], "unverified");
        assert_eq!(value["findings"][0]["rule"], "local.unvalidated");
        assert_eq!(value["findings"][0]["kind"], "unverified");
        assert_eq!(value["findings"][0]["path"], "");
        assert_eq!(value["draft"], Value::Null);
    }

    // Ossie：依据不同，版本缺失时为 null。
    let ossie = json!({"format":"ossie","document":"{\"name\": \"m\", \"datasets\": []}"});
    let value = post(&app, ossie.to_string(), media, 200).await?;
    assert_eq!(keys(&value), all);
    assert_eq!(value["format"], "ossie");
    assert_eq!(value["version"], Value::Null);
    assert_eq!(value["basis"], "specification:gravitino-2.0.0");
    assert_eq!(value["verdict"], "rejected");

    // 415：不是 application/json。
    for media in ["text/plain", "application/yaml", ""] {
        let value = post(&app, fixture(DEFINITION).to_string(), media, 415).await?;
        error(&value, "INVALID_REQUEST", "request", "");
    }
    // 413：请求体超过 256 KiB；恰好 256 KiB 不算超限。
    let padded = |size: usize| {
        let body = fixture(DEFINITION).to_string();
        format!("{}{body}", " ".repeat(size - body.len()))
    };
    post(&app, padded(256 * 1024), media, 200).await?;
    let value = post(&app, padded(256 * 1024 + 1), media, 413).await?;
    error(&value, "RESOURCE_LIMIT", "request", "");
    // 400：JSON 形状不符、未知键、未知 format。
    for body in [
        "{".to_owned(),
        "[]".to_owned(),
        "{}".to_owned(),
        json!({"format":"unity_metric_view"}).to_string(),
        json!({"format":"unity_metric_view","document":7}).to_string(),
        json!({"format":"lookml","document":DEFINITION}).to_string(),
        json!({"format":"unity_metric_view","document":DEFINITION,"name":"m"}).to_string(),
        json!({"format":"unity_metric_view","document":DEFINITION,"catalog":[]}).to_string(),
        json!({"format":"unity_metric_view","document":DEFINITION,"catalog":{"tables":{}}})
            .to_string(),
    ] {
        error(
            &post(&app, body.clone(), media, 400).await?,
            "INVALID_REQUEST",
            "request",
            "",
        );
    }
    // 422：文档超限或读不成映射。
    let long = format!("version: 0.1\nsource: '{}'\n", "x".repeat(64 * 1024));
    let value = post(&app, fixture(&long).to_string(), media, 422).await?;
    error(&value, "RESOURCE_LIMIT", "definition", "/document");
    for document in [
        "",
        "- a\n",
        "a: [",
        "a: &x 1\nb: *x\n",
        "a: 1\na: 2\n",
        "a: 1\n---\nb: 2\n",
    ] {
        let value = post(&app, fixture(document).to_string(), media, 422).await?;
        error(&value, "INVALID_DEFINITION", "definition", "/document");
    }
    // 422：catalog 不合法，码与路径来自本地校验。
    let mut broken = fixture(DEFINITION);
    broken["catalog"]["tables"][0]["columns"][1]["type"] = json!("float8");
    let value = post(&app, broken.to_string(), media, 422).await?;
    error(
        &value,
        "UNSUPPORTED_TYPE",
        "catalog",
        "/catalog/tables/0/columns/1/type",
    );
    let mut repeated = fixture(DEFINITION);
    let table = repeated["catalog"]["tables"][0].clone();
    repeated["catalog"]["tables"]
        .as_array_mut()
        .ok_or("tables")?
        .push(table);
    let value = post(&app, repeated.to_string(), media, 422).await?;
    error(
        &value,
        "INVALID_CATALOG",
        "catalog",
        "/catalog/tables/1/name",
    );

    // 既有入口与能力声明不变。
    let request = Request::get("/readyz").body(Body::empty())?;
    let response = app.clone().oneshot(request).await?;
    let ready: Value = serde_json::from_slice(&to_bytes(response.into_body(), 1024).await?)?;
    assert_eq!(ready, json!({"status":"ready","capabilities":["compile"]}));
    Ok(())
}
