use std::{collections::BTreeMap, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Path, Query, Request, State, rejection::PathRejection},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use metric_catalog::{Directory, Error};
use metric_compiler::contract::MAX_REQUEST_BYTES;
use serde_json::json;
use tokio::{sync::Semaphore, time::timeout};

mod managed;
use managed::Managed;
pub use managed::managed_routes;

struct Service {
    directory: Arc<Directory>,
    managed: Option<Arc<Managed>>,
    slots: Semaphore,
}

pub async fn catalog_routes(directory: Directory) -> Result<Router, Error> {
    routes(directory, None).await
}

async fn routes(directory: Directory, managed: Option<Arc<Managed>>) -> Result<Router, Error> {
    timeout(Duration::from_secs(5), directory.check())
        .await
        .map_err(|_| Error::Unavailable)??;
    let mut router = Router::new()
        .route("/v1/assets/models", get(handle).post(handle))
        .route("/v1/assets/models/{name}/revisions", post(handle))
        .route("/v1/assets/models/{name}/revisions/{revision}", get(handle))
        .route(
            "/v1/assets/models/{name}/revisions/{revision}/lineage",
            get(handle),
        )
        .route("/v1/assets/models/{name}/check", post(handle));
    if managed.is_some() {
        router = router
            .route(
                "/v1/assets/models/{name}/publications",
                get(handle).post(handle),
            )
            .route("/v1/assets/models/{name}/rollback", post(handle))
            .route("/v1/assets/queries/{id}", post(handle));
    }
    Ok(router.with_state(Arc::new(Service {
        directory: Arc::new(directory),
        managed,
        slots: Semaphore::new(8),
    })))
}

fn failure(status: StatusCode, code: &str) -> Response {
    (status, Json(json!({"error":{"code":code}}))).into_response()
}

fn error_response(error: Error) -> Response {
    let (status, code) = match error {
        Error::Invalid => (StatusCode::BAD_REQUEST, "INVALID_REQUEST"),
        Error::Unauthorized => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
        Error::Forbidden => (StatusCode::FORBIDDEN, "FORBIDDEN"),
        Error::NotFound => (StatusCode::NOT_FOUND, "NOT_FOUND"),
        Error::Conflict => (StatusCode::CONFLICT, "CONFLICT"),
        Error::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "RESOURCE_LIMIT"),
        Error::Model => (StatusCode::UNPROCESSABLE_ENTITY, "INVALID_MODEL"),
        Error::Policy => (StatusCode::UNPROCESSABLE_ENTITY, "POLICY_BLOCKED"),
        Error::Binding => (StatusCode::UNPROCESSABLE_ENTITY, "BINDING_MISMATCH"),
        Error::Breaking => (StatusCode::UNPROCESSABLE_ENTITY, "BREAKING_CHANGE"),
        Error::Review => (StatusCode::UNPROCESSABLE_ENTITY, "REVIEW_REQUIRED"),
        Error::Backend => (StatusCode::BAD_GATEWAY, "BACKEND_FAILED"),
        Error::Timeout => (StatusCode::GATEWAY_TIMEOUT, "TIMEOUT"),
        Error::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "CATALOG_UNAVAILABLE"),
    };
    failure(status, code)
}

fn unique<'header>(headers: &'header HeaderMap, name: &str) -> Option<&'header str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

type Params = BTreeMap<String, String>;

async fn handle(
    State(service): State<Arc<Service>>,
    path: Result<Path<Params>, PathRejection>,
    request: Request,
) -> Response {
    let operation = async {
        let token = unique(request.headers(), header::AUTHORIZATION.as_str())
            .and_then(|value| value.strip_prefix("Bearer "))
            .ok_or(Error::Unauthorized)?;
        let session = service.directory.session(token)?;
        let _slot = service
            .slots
            .try_acquire()
            .map_err(|_| Error::Unavailable)?;
        let Path(path) = path.map_err(|_| Error::Invalid)?;
        let name = path.get("name").map(String::as_str);
        let Query(mut params) =
            Query::<Params>::try_from_uri(request.uri()).map_err(|_| Error::Invalid)?;
        if request.method() != Method::POST && name.is_none() {
            let after = params.remove("after");
            if !params.is_empty() {
                return Err(Error::Invalid);
            }
            let models = session.list(after.as_deref()).await?;
            return Ok(Json(json!({"models":models})).into_response());
        }
        if !params.is_empty() {
            return Err(Error::Invalid);
        }
        if request.method() != Method::POST && request.uri().path().ends_with("/publications") {
            let managed = service.managed.as_ref().ok_or(Error::NotFound)?;
            let publications = session
                .history(&managed.deployment, name.ok_or(Error::Invalid)?)
                .await?;
            return Ok(Json(json!({"publications":publications})).into_response());
        }
        if let Some(revision) = path.get("revision") {
            let number = revision.parse().map_err(|_| Error::Invalid)?;
            let name = name.ok_or(Error::Invalid)?;
            if request.uri().path().ends_with("/lineage") {
                return Ok(Json(session.lineage(name, number).await?).into_response());
            }
            let result = session.show(name, number).await?;
            return Ok(Json(result).into_response());
        }
        if !super::is_json(request.headers()) {
            return Ok(failure(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "INVALID_MEDIA_TYPE",
            ));
        }
        let (parts, body) = request.into_parts();
        let bytes = to_bytes(body, MAX_REQUEST_BYTES)
            .await
            .map_err(|_| Error::TooLarge)?;
        if let Some(raw) = path.get("id") {
            let managed = service.managed.as_ref().ok_or(Error::NotFound)?;
            return managed.submit(session, raw, bytes).await;
        }
        if parts.uri.path().ends_with("/check") {
            return Ok(
                Json(session.check(name.ok_or(Error::Invalid)?, &bytes).await?).into_response(),
            );
        }
        let key = unique(&parts.headers, "idempotency-key").ok_or(Error::Invalid)?;
        let rollback = parts.uri.path().ends_with("/rollback");
        if rollback || parts.uri.path().ends_with("/publications") {
            let managed = service.managed.as_ref().ok_or(Error::NotFound)?;
            let result = managed
                .publish(&session, name.ok_or(Error::Invalid)?, key, rollback, &bytes)
                .await?;
            return Ok((StatusCode::CREATED, Json(result)).into_response());
        }
        let result = session.write(name, key, &bytes).await?;
        Ok((StatusCode::CREATED, Json(result)).into_response())
    };
    match timeout(Duration::from_secs(10), operation).await {
        Ok(Ok(response)) => response,
        Ok(Err(error)) => error_response(error),
        Err(_) => failure(StatusCode::GATEWAY_TIMEOUT, "TIMEOUT"),
    }
}
