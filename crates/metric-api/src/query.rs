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

pub(crate) mod registry;
use registry::{Admission, Cancellation, Registry};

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

pub(crate) struct Disconnect(pub(crate) CancelHandle);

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
    let presented = credentials
        .next()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    // 令牌只以 SHA-256 摘要形式保存；同一摘要既是鉴权凭据，也是任务的提交方标记。
    let identity: Option<[u8; 32]> = presented.map(|value| Sha256::digest(value).into());
    let Some(identity) = identity.filter(|digest| *digest == service.token) else {
        return failure(StatusCode::UNAUTHORIZED, None, "UNAUTHORIZED", "auth");
    };
    if credentials.next().is_some() {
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
        return service.cancel(id, identity);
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
    match tokio::time::timeout_at(deadline, service.submit(id, request, identity)).await {
        Ok(response) if tokio::time::Instant::now() < deadline => response,
        _ => execution_error(id, Error::Timeout),
    }
}

impl Service {
    /// 取消仅对提交该任务的身份生效；他人任务与未知任务同样返回 404。
    fn cancel(&self, id: Uuid, identity: [u8; 32]) -> Response {
        let Ok(outcome) = self
            .registry
            .lock()
            .map(|mut registry| registry.cancel(id, identity))
        else {
            return internal(id);
        };
        if outcome != Cancellation::Accepted {
            return failure(
                StatusCode::NOT_FOUND,
                Some(id),
                "QUERY_NOT_FOUND",
                "execute",
            );
        }
        (
            StatusCode::ACCEPTED,
            Json(json!({"query_id":id.to_string()})),
        )
            .into_response()
    }

    async fn submit(self: Arc<Self>, id: Uuid, request: Request, identity: [u8; 32]) -> Response {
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
        let admission = self
            .registry
            .lock()
            .map_err(|_| ())
            .map(|mut registry| registry.register(id, handle.clone(), identity));
        match admission {
            Err(_) => return internal(id),
            Ok(Ok(())) => {}
            Ok(Err(Admission::Blocked)) => {
                return failure(
                    StatusCode::SERVICE_UNAVAILABLE,
                    Some(id),
                    "CANCEL_UNCONFIRMED",
                    "execute",
                );
            }
            Ok(Err(Admission::Duplicate)) => {
                return failure(
                    StatusCode::CONFLICT,
                    Some(id),
                    "DUPLICATE_QUERY_ID",
                    "request",
                );
            }
            Ok(Err(Admission::Busy)) => {
                return failure(
                    StatusCode::SERVICE_UNAVAILABLE,
                    Some(id),
                    "QUERY_BUSY",
                    "request",
                );
            }
        }
        let _disconnect = Disconnect(handle);
        tokio::task::spawn_blocking(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.execute(id, bytes, control)
            }));
            let finished = self
                .registry
                .lock()
                .ok()
                .and_then(|mut registry| registry.finish(id, result.ok()));
            match finished {
                None => internal(id),
                Some(Err(error)) => execution_error(id, error),
                Some(Ok(response)) => response,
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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use metric_doris::{ItemsBinding, Limits, LocalReader};
    use serde_json::Value;
    use tower::ServiceExt;

    const TOKEN: &str = "0123456789abcdefghijklmnopqrstuvwxyz";

    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    /// 绑定不建立连接，可在离线状态下构造服务。
    fn reader() -> Result<BoundReader, Error> {
        LocalReader::new(
            1,
            "secret",
            Limits {
                rows: 10,
                bytes: 4096,
                timeout_secs: 3,
            },
        )?
        .bind_items(ItemsBinding {
            table: "sales_detail".into(),
            grain: Some(true),
            columns: ["bucket", "price", "quantity", "cost", "buyer", "amount"]
                .into_iter()
                .map(|name| (name.to_string(), true))
                .collect(),
        })
    }

    fn service() -> TestResult<Arc<Service>> {
        Ok(Arc::new(Service {
            reader: reader()?,
            token: Sha256::digest(TOKEN).into(),
            registry: Mutex::default(),
        }))
    }

    async fn body(response: Response) -> TestResult<Value> {
        Ok(serde_json::from_slice(
            &to_bytes(response.into_body(), 1024).await?,
        )?)
    }

    /// 提交方可取消；非同一方被拒且任务保持活动；未知任务返回 404。
    #[test]
    fn cancel_binds_to_submitter() -> TestResult {
        let service = service()?;
        let submitter = service.token;
        let other: [u8; 32] = Sha256::digest("another-token").into();
        let id = Uuid::new_v4();
        let unknown = Uuid::new_v4();
        service
            .registry
            .lock()
            .map_err(|_| "registry")?
            .register(id, control().0, submitter)
            .map_err(|_| "register")?;

        let rejected = service.cancel(id, other);
        assert_eq!(rejected.status(), StatusCode::NOT_FOUND);
        assert!(service.registry.lock().map_err(|_| "registry")?.active(id));

        let accepted = service.cancel(id, submitter);
        assert_eq!(accepted.status(), StatusCode::ACCEPTED);

        let missing = service.cancel(unknown, submitter);
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        Ok(())
    }

    /// 路由层：有效令牌对未知任务返回 404，且不回显令牌。
    #[tokio::test]
    async fn delete_unknown_query_is_not_found() -> TestResult {
        let app = query_routes(reader()?, TOKEN)?;
        let id = Uuid::new_v4();
        let request = Request::builder()
            .method(Method::DELETE)
            .uri(format!("/v1/query/local/{id}"))
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .body(Body::empty())?;
        let response = app.oneshot(request).await?;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let value = body(response).await?;
        assert_eq!(value["query_id"], id.to_string());
        assert_eq!(value["error"]["code"], "QUERY_NOT_FOUND");
        assert_eq!(value["error"]["stage"], "execute");
        assert!(!value.to_string().contains(TOKEN));
        Ok(())
    }
}
