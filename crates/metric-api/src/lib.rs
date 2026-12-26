//! HTTP传输层与本地语义编译任务的并发控制。
use std::sync::Arc;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State, rejection::BytesRejection},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use metric_compiler::{
    CompileError, ErrorCode, Stage,
    contract::{
        CompileRequest, CompileResponse, ErrorResponse, MAX_REQUEST_BYTES, SEMANTIC_PROFILE,
    },
};
use metric_interop::{AssessRequest, Assessment};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::Semaphore;

const COMPILER_CAPACITY: usize = 4;

mod query;
pub use query::query_routes;
mod catalog;
pub use catalog::{
    Discovery, ManagedSetup, RegisteredReader, catalog_routes, managed_routes,
    managed_with_discovery,
};

/// 在开放路由前验证本地绑定与规划路径，不访问任何后端。
pub fn app() -> Result<Router, CompileError> {
    let probe = json!({
        "input_dialect":"postgresql", "semantic_profile":SEMANTIC_PROFILE,
        "metric_view":{"name":"metrics","definition":"version: 0.1\nsource: sales\nmeasures: [{name: orders, expr: COUNT(*)}]"},
        "catalog":{"tables":[{"name":"sales","columns":[{"name":"id","type":"int64","nullable":false}]}]},
        "query":"SELECT MEASURE(orders) AS orders FROM metrics"
    });
    compile_json(probe.to_string().as_bytes())?;
    Ok(router(Arc::new(Semaphore::new(COMPILER_CAPACITY))))
}

fn router(slots: Arc<Semaphore>) -> Router {
    Router::new()
        .route("/healthz", get(health))
        .route("/readyz", get(readiness))
        .route("/v1/compile", post(compile))
        .route("/v1/interop/assess", post(assess))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES))
        .with_state(slots)
}

async fn health() -> Json<Value> {
    Json(json!({"status": "ok"}))
}

async fn readiness() -> Json<Value> {
    Json(json!({"status":"ready","capabilities":["compile"]}))
}

fn failure(status: StatusCode, error: CompileError) -> Response {
    (status, Json(ErrorResponse::from(error))).into_response()
}

fn compile_json(bytes: &[u8]) -> Result<CompileResponse, CompileError> {
    let request = CompileRequest::from_json(bytes)?;
    Ok(metric_compiler::compile(&request)?.response())
}

fn is_json(headers: &HeaderMap) -> bool {
    let media = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next());
    media.is_some_and(|value| value.trim().eq_ignore_ascii_case("application/json"))
}

fn assess_json(bytes: &[u8]) -> Result<Assessment, CompileError> {
    metric_interop::assess(&AssessRequest::from_json(bytes)?)
}

/// 取出 JSON 请求体；媒体类型不符、超限或读取失败时给出状态与错误。
fn payload(
    headers: &HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Bytes, (StatusCode, CompileError)> {
    let invalid =
        |message| CompileError::new(ErrorCode::InvalidRequest, Stage::Request, "", message);
    if !is_json(headers) {
        return Err((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            invalid("需要application/json"),
        ));
    }
    body.map_err(|error| {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            let limit = CompileError::new(
                ErrorCode::ResourceLimit,
                Stage::Request,
                "",
                "请求体超过256 KiB",
            );
            (error.status(), limit)
        } else {
            (StatusCode::BAD_REQUEST, invalid("无法读取请求体"))
        }
    })
}

async fn compile(
    State(slots): State<Arc<Semaphore>>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    match payload(&headers, body) {
        Ok(bytes) => run(slots, move || compile_json(&bytes)).await,
        Err((status, error)) => failure(status, error),
    }
}

/// 外部语义文档的互操作评估。与编译共用请求体上限和并发名额，不访问任何后端。
async fn assess(
    State(slots): State<Arc<Semaphore>>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    match payload(&headers, body) {
        Ok(bytes) => run(slots, move || assess_json(&bytes)).await,
        Err((status, error)) => failure(status, error),
    }
}

async fn run<T: Serialize + Send + 'static>(
    slots: Arc<Semaphore>,
    job: impl FnOnce() -> Result<T, CompileError> + Send + 'static,
) -> Response {
    let Ok(permit) = slots.try_acquire_owned() else {
        return failure(
            StatusCode::SERVICE_UNAVAILABLE,
            CompileError::new(ErrorCode::CompilerBusy, Stage::Request, "", "编译任务已满"),
        );
    };
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        job()
    })
    .await;
    match result {
        Ok(Ok(response)) => Json(response).into_response(),
        Ok(Err(error)) => {
            let status = match error.code {
                ErrorCode::InvalidRequest => StatusCode::BAD_REQUEST,
                ErrorCode::InternalError => StatusCode::INTERNAL_SERVER_ERROR,
                _ => StatusCode::UNPROCESSABLE_ENTITY,
            };
            failure(status, error)
        }
        Err(_) => failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            CompileError::internal("编译任务异常"),
        ),
    }
}

#[cfg(test)]
mod tests;
