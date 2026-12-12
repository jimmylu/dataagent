use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const QUERY: &str = "SELECT MEASURE(revenue) AS total FROM metrics";
const DEFINITION: &str = "version: 0.1\nsource: sales\ndimensions: [{name: area, expr: region}]\nmeasures: [{name: revenue, expr: SUM(amount)}]\n";

fn fixture() -> Value {
    json!({
        "input_dialect":"postgresql", "semantic_profile":"metric_pg@1",
        "metric_view":{"name":"metrics","definition":DEFINITION},
        "catalog":{"tables":[{"name":"sales","columns":[
            {"name":"region","type":"utf8","nullable":true},
            {"name":"amount","type":"int64","nullable":true}
        ]}]},
        "query":QUERY
    })
}

async fn post(
    app: &Router,
    body: String,
    media: &str,
    status: u16,
) -> Result<Value, Box<dyn std::error::Error>> {
    let request = Request::post("/v1/compile")
        .header("content-type", media)
        .body(Body::from(body))?;
    let response = app.clone().oneshot(request).await?;
    let actual = response.status();
    let value: Value = serde_json::from_slice(&to_bytes(response.into_body(), 256 * 1024).await?)?;
    assert_eq!(actual, status, "{value}");
    Ok(value)
}

fn error(value: &Value, code: &str, stage: &str, path: &str) {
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

#[tokio::test]
async fn rejects_json_shape_media_and_unsupported_inputs() -> TestResult {
    let app = metric_api::app()?;
    let media = "application/json";
    for body in ["{", "{}", "[]", r#"{"unknown":true}"#, r#"{"query":null}"#] {
        error(
            &post(&app, body.into(), media, 400).await?,
            "INVALID_REQUEST",
            "request",
            "",
        );
    }
    let mut extra = fixture();
    extra["metric_view"]["unknown"] = json!(true);
    error(
        &post(&app, extra.to_string(), media, 400).await?,
        "INVALID_REQUEST",
        "request",
        "",
    );
    error(
        &post(&app, fixture().to_string(), "text/plain", 415).await?,
        "INVALID_REQUEST",
        "request",
        "",
    );
    for field in ["input_dialect", "semantic_profile"] {
        let mut input = fixture();
        input[field] = json!("other");
        error(
            &post(&app, input.to_string(), media, 422).await?,
            "UNSUPPORTED_PROFILE",
            "request",
            &format!("/{field}"),
        );
    }
    let mut input = fixture();
    input["catalog"]["tables"][0]["columns"][0]["type"] = json!("double");
    error(
        &post(&app, input.to_string(), media, 422).await?,
        "UNSUPPORTED_TYPE",
        "catalog",
        "/catalog/tables/0/columns/0/type",
    );
    Ok(())
}

async fn boundary(app: &Router, path: &str, body: impl Fn(usize) -> String) -> TestResult {
    let media = "application/json; charset=utf-8";
    post(app, body(0), media, 200).await?;
    let status = if path.is_empty() { 413 } else { 422 };
    error(
        &post(app, body(1), media, status).await?,
        "RESOURCE_LIMIT",
        "request",
        path,
    );
    Ok(())
}

#[tokio::test]
async fn enforces_request_budgets() -> TestResult {
    let app = metric_api::app()?;
    boundary(&app, "", |extra| {
        let mut body = fixture().to_string();
        body.push_str(&" ".repeat(256 * 1024 + extra - body.len()));
        body
    })
    .await?;
    boundary(&app, "/metric_view/definition", |extra| {
        let mut input = fixture();
        input["metric_view"]["definition"] = json!(format!(
            "{DEFINITION}#{}",
            "x".repeat(64 * 1024 - DEFINITION.len() - 1 + extra)
        ));
        input.to_string()
    })
    .await?;
    boundary(&app, "/query", |extra| {
        let mut input = fixture();
        input["query"] = json!(format!("{QUERY:<width$}", width = 16 * 1024 + extra));
        input.to_string()
    })
    .await?;
    for (path, text) in [
        ("source", "sales"),
        ("filter", "amount > 0"),
        ("dimensions/0/expr", "region"),
        ("measures/0/expr", "SUM(amount)"),
    ] {
        boundary(&app, &format!("/metric_view/definition/{path}"), |extra| {
            let definition = format!("{DEFINITION}filter: amount > 0\n");
            let mut input = fixture();
            input["metric_view"]["definition"] = json!(definition.replace(
                text,
                &format!("\"{text:<width$}\"", width = 16 * 1024 + extra)
            ));
            input.to_string()
        })
        .await?;
    }
    for (kind, expression) in [("dimensions", "region"), ("measures", "SUM(amount)")] {
        boundary(&app, &format!("/metric_view/definition/{kind}"), |extra| {
            let mut input = fixture();
            let items = (1..32 + extra)
                .map(|index| format!(", {{name: field{index}, expr: {expression}}}"))
                .collect::<String>();
            input["metric_view"]["definition"] = json!(DEFINITION.replace(
                &format!("{expression}}}]"),
                &format!("{expression}}}{items}]")
            ));
            input.to_string()
        })
        .await?;
    }
    boundary(&app, "/catalog/tables/0/columns", |extra| {
        let mut input = fixture();
        if let Value::Array(columns) = &mut input["catalog"]["tables"][0]["columns"] {
            columns.extend(
                (2..128 + extra).map(
                    |index| json!({"name":format!("c{index}"),"type":"int64","nullable":true}),
                ),
            );
        }
        input.to_string()
    })
    .await?;
    for nested in [false, true] {
        boundary(&app, "/query", |extra| {
            let mut input = fixture();
            let depth = 62 + extra;
            let predicate = if nested {
                format!("{}area IS NULL{}", "(".repeat(depth), ")".repeat(depth))
            } else {
                format!("{}area IS NULL", "area IS NULL OR ".repeat(depth))
            };
            input["query"] = json!(format!("{QUERY} WHERE {predicate}"));
            input.to_string()
        })
        .await?;
    }
    let mut input = fixture();
    input["query"] = json!(format!("SELECT {}1 FROM metrics", "1+".repeat(8000)));
    error(
        &post(&app, input.to_string(), "application/json", 422).await?,
        "RESOURCE_LIMIT",
        "request",
        "/query",
    );
    Ok(())
}

#[tokio::test]
async fn grouping_ordering_and_compile_readiness_contract() -> TestResult {
    let app = metric_api::app()?;
    let response = app
        .clone()
        .oneshot(Request::get("/readyz").body(Body::empty())?)
        .await?;
    assert_eq!(response.status(), 200);
    let ready: Value = serde_json::from_slice(&to_bytes(response.into_body(), 1024).await?)?;
    assert_eq!(ready, json!({"status":"ready","capabilities":["compile"]}));
    let mut input = fixture();
    let grouped = "SELECT area, MEASURE(revenue) AS total FROM metrics";
    input["query"] = json!(grouped);
    error(
        &post(&app, input.to_string(), "application/json", 422).await?,
        "INVALID_QUERY",
        "query_bind",
        "/query",
    );
    input["query"] = json!(format!(
        "{grouped} GROUP BY area ORDER BY area ASC NULLS LAST LIMIT 2"
    ));
    let result = post(&app, input.to_string(), "application/json", 200).await?;
    assert_eq!(
        result["output_schema"],
        json!([
            {"name":"area","type":"utf8","nullable":true},
            {"name":"total","type":"int64","nullable":true}
        ])
    );
    let plan = result["logical_plan"]["text"].as_str().ok_or("缺少计划")?;
    assert!(
        plan.contains("Sort") && plan.contains("Limit") && !plan.contains("MEASURE"),
        "{plan}"
    );
    Ok(())
}
