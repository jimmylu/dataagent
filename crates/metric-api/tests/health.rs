use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use tower::ServiceExt;

#[tokio::test]
async fn liveness_returns_machine_readable_status() -> Result<(), Box<dyn std::error::Error>> {
    let response = metric_api::app()?
        .oneshot(Request::builder().uri("/healthz").body(Body::empty())?)
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let value: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1024).await?)?;
    assert_eq!(value["status"], "ok");
    Ok(())
}

#[tokio::test]
async fn readiness_reports_local_compiler_only() -> Result<(), Box<dyn std::error::Error>> {
    let response = metric_api::app()?
        .oneshot(Request::builder().uri("/readyz").body(Body::empty())?)
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let value: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1024).await?)?;
    assert_eq!(
        value,
        serde_json::json!({"status":"ready","capabilities":["compile"]})
    );
    Ok(())
}

#[tokio::test]
async fn compile_rejects_empty_json() -> Result<(), Box<dyn std::error::Error>> {
    let response = metric_api::app()?
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/compile")
                .header("content-type", "application/json")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let value: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1024).await?)?;
    assert_eq!(value["error"]["code"], "INVALID_REQUEST");
    Ok(())
}
