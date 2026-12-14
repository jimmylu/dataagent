use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, FromRequest, Path, Request, State, rejection::PathRejection},
    http::{Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use metric_compiler::contract::{CompileRequest, MAX_REQUEST_BYTES};
use metric_doris::{BoundReader, CancelHandle, Control, Error, control};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::{Uuid, Variant};

const CAPACITY: usize = 2;

pub fn query_routes(reader: BoundReader, token: &str) -> Result<Router, Error> {
    if !(32..=128).contains(&token.len()) || !token.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(Error::Configuration);
    }
    let service = Arc::new(Service {
        reader,
        token: Sha256::digest(token).into(),
        registry: Mutex::default(),
    });
    Ok(Router::new()
        .route("/v1/query/{source}/{id}", post(handle).delete(handle))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES))
        .with_state(service))
}

struct Service {
    reader: BoundReader,
    token: [u8; 32],
    registry: Mutex<Registry>,
}

#[derive(Default)]
struct Registry {
    active: HashMap<Uuid, Job>,
    blocked: bool,
}

struct Job {
    handle: CancelHandle,
    cancelled: bool,
}

struct Disconnect(CancelHandle);

impl Drop for Disconnect {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

fn failure(status: StatusCode, id: Option<Uuid>, code: &str, stage: &str) -> Response {
    let body = json!({
        "query_id":id.map(|id| id.to_string()),
        "error":{"code":code, "stage":stage}
    });
    (status, Json(body)).into_response()
}

fn execution_error(id: Uuid, error: Error) -> Response {
    let status = match error {
        Error::InvalidRequest | Error::Rejected(_) => StatusCode::UNPROCESSABLE_ENTITY,
        Error::Timeout => StatusCode::GATEWAY_TIMEOUT,
        Error::Cancelled => StatusCode::CONFLICT,
        _ => StatusCode::BAD_GATEWAY,
    };
    let (code, stage) = error.classification();
    failure(status, Some(id), code, stage)
}

fn internal(id: Uuid) -> Response {
    failure(
        StatusCode::INTERNAL_SERVER_ERROR,
        Some(id),
        "INTERNAL_ERROR",
        "internal",
    )
}

async fn handle(
    State(service): State<Arc<Service>>,
    path: Result<Path<(String, String)>, PathRejection>,
    request: Request,
) -> Response {
    let headers = request.headers();
    let mut credentials = headers.get_all(header::AUTHORIZATION).iter();
    let token = credentials
        .next()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    if credentials.next().is_some()
        || !token.is_some_and(|value| Sha256::digest(value)[..] == service.token)
    {
        return failure(StatusCode::UNAUTHORIZED, None, "UNAUTHORIZED", "auth");
    }
    let Ok(Path((source, raw))) = path else {
        return failure(StatusCode::BAD_REQUEST, None, "INVALID_REQUEST", "request");
    };
    if source != "local" {
        return failure(StatusCode::FORBIDDEN, None, "FORBIDDEN", "source");
    }
    let Some(id) = Uuid::parse_str(&raw).ok().filter(|id| {
        id.get_version_num() == 4 && id.get_variant() == Variant::RFC4122 && id.to_string() == raw
    }) else {
        return failure(StatusCode::BAD_REQUEST, None, "INVALID_QUERY_ID", "request");
    };
    if request.method() == Method::DELETE {
        return service.cancel(id);
    }
    if !super::is_json(headers) {
        return failure(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Some(id),
            "INVALID_REQUEST",
            "request",
        );
    }
    let deadline = tokio::time::Instant::now() + service.reader.timeout();
    match tokio::time::timeout_at(deadline, service.submit(id, request)).await {
        Ok(response) if tokio::time::Instant::now() < deadline => response,
        _ => execution_error(id, Error::Timeout),
    }
}

impl Service {
    fn cancel(&self, id: Uuid) -> Response {
        let Ok(mut registry) = self.registry.lock() else {
            return internal(id);
        };
        let Some(job) = registry.active.get_mut(&id) else {
            return failure(
                StatusCode::NOT_FOUND,
                Some(id),
                "QUERY_NOT_FOUND",
                "execute",
            );
        };
        job.cancelled = true;
        job.handle.cancel();
        (
            StatusCode::ACCEPTED,
            Json(json!({"query_id":id.to_string()})),
        )
            .into_response()
    }

    async fn submit(self: Arc<Self>, id: Uuid, request: Request) -> Response {
        let bytes = match Bytes::from_request(request, &()).await {
            Ok(bytes) => bytes,
            Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                return failure(error.status(), Some(id), "RESOURCE_LIMIT", "request");
            }
            Err(_) => {
                return failure(
                    StatusCode::BAD_REQUEST,
                    Some(id),
                    "INVALID_REQUEST",
                    "request",
                );
            }
        };
        let (handle, control) = control();
        {
            let Ok(mut registry) = self.registry.lock() else {
                return internal(id);
            };
            if registry.blocked {
                return failure(
                    StatusCode::SERVICE_UNAVAILABLE,
                    Some(id),
                    "CANCEL_UNCONFIRMED",
                    "execute",
                );
            }
            if registry.active.contains_key(&id) {
                return failure(
                    StatusCode::CONFLICT,
                    Some(id),
                    "DUPLICATE_QUERY_ID",
                    "request",
                );
            }
            if registry.active.len() >= CAPACITY {
                return failure(
                    StatusCode::SERVICE_UNAVAILABLE,
                    Some(id),
                    "QUERY_BUSY",
                    "request",
                );
            }
            registry.active.insert(
                id,
                Job {
                    handle: handle.clone(),
                    cancelled: false,
                },
            );
        }
        let _disconnect = Disconnect(handle);
        tokio::task::spawn_blocking(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.execute(id, bytes, control)
            }));
            let Ok(mut registry) = self.registry.lock() else {
                return internal(id);
            };
            let Some(job) = registry.active.remove(&id) else {
                return internal(id);
            };
            match result {
                Err(_) => {
                    registry.blocked = true;
                    internal(id)
                }
                Ok(Err(Error::CancelUnconfirmed)) => {
                    registry.blocked = true;
                    execution_error(id, Error::CancelUnconfirmed)
                }
                _ if job.cancelled => execution_error(id, Error::Cancelled),
                Ok(Err(error)) => execution_error(id, error),
                Ok(Ok(response)) => response,
            }
        })
        .await
        .unwrap_or_else(|_| internal(id))
    }

    fn execute(&self, id: Uuid, bytes: Bytes, control: Control) -> Result<Response, Error> {
        let request = match CompileRequest::from_json(&bytes) {
            Ok(request) => request,
            Err(error) => {
                return Ok(failure(
                    StatusCode::BAD_REQUEST,
                    Some(id),
                    error.code.as_str(),
                    error.stage.as_str(),
                ));
            }
        };
        let result = self.reader.execute_controlled(&request, control)?;
        Ok(Json(result.response(&id.to_string())?).into_response())
    }
}
