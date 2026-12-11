//! API传输层；指标编译能力尚未实现。
use axum::{Json, Router, http::StatusCode, routing::get};
use serde_json::{Value, json};

/// 构造可独立测试的HTTP接口。
pub fn app() -> Router {
    Router::new()
        .route("/healthz", get(health))
        .route("/readyz", get(readiness))
}

async fn health() -> Json<Value> {
    Json(json!({"status": "ok"}))
}

async fn readiness() -> (StatusCode, Json<Value>) {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({"status": "not_configured", "reason": "semantic_engine_not_implemented"})),
    )
}
