use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use tower::ServiceExt;

#[tokio::test]
async fn liveness_returns_machine_readable_status() -> Result<(), Box<dyn std::error::Error>> {
    let response = metric_api::app()
        .oneshot(Request::builder().uri("/healthz").body(Body::empty())?)
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let value: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1024).await?)?;
    assert_eq!(value["status"], "ok");
    Ok(())
}

#[tokio::test]
async fn readiness_does_not_claim_an_unimplemented_engine_is_ready()
-> Result<(), Box<dyn std::error::Error>> {
    let response = metric_api::app()
        .oneshot(Request::builder().uri("/readyz").body(Body::empty())?)
        .await?;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    Ok(())
}

#[tokio::test]
async fn missing_compiler_is_not_a_successful_stub() -> Result<(), Box<dyn std::error::Error>> {
    let response = metric_api::app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/compile")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    Ok(())
}
