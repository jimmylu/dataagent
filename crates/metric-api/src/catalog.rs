use std::{collections::BTreeMap, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Path, Query, Request, State, rejection::PathRejection},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use metric_catalog::{CatalogRead, DdlResult, Dependents, Directory, Error};
use metric_compiler::contract::MAX_REQUEST_BYTES;
use serde_json::json;
use tokio::{sync::Semaphore, time::timeout};

mod external;
mod managed;
use managed::Managed;
pub use managed::{
    Discovery, ManagedSetup, RegisteredReader, managed_routes, managed_with_discovery,
};

struct Service {
    directory: Arc<Directory>,
    managed: Option<Arc<Managed>>,
    slots: Semaphore,
    controls: Semaphore,
    status: Semaphore,
}

pub async fn catalog_routes(directory: Directory) -> Result<Router, Error> {
    routes(directory, None).await
}

async fn routes(directory: Directory, managed: Option<Arc<Managed>>) -> Result<Router, Error> {
    if managed.is_none() {
        timeout(Duration::from_secs(5), directory.check())
            .await
            .map_err(|_| Error::Unavailable)??;
    }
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
            .route("/v1/catalog/tables", post(handle))
            .route("/v1/catalog/catalogs", get(handle))
            .route("/v1/catalog/schemas", get(handle))
            .route("/v1/catalog/objects", get(handle))
            .route("/v1/catalog/objects/{target}", get(handle))
            .route("/v1/catalog/objects/{target}/dependents", get(handle))
            .route("/v1/catalog/external/{instance}", get(handle))
            .route("/v1/catalog/external/{instance}/sync", post(handle))
            .route(
                "/v1/catalog/external/{instance}/sync/{run}",
                get(handle).delete(handle),
            )
            .route("/v1/catalog/external/{instance}/events", get(handle))
            .route("/v1/catalog/external/{instance}/objects", get(handle))
            .route("/v1/assets/session", get(handle))
            .route("/v1/assets/published", get(handle))
            .route("/v1/assets/published/{name}", get(handle))
            .route("/v1/assets/sql/{id}", post(handle))
            .route("/v2/assets/sql/{id}", post(handle))
            .route("/v1/assets/ddl", post(handle))
            .route(
                "/v1/assets/models/{name}/publications",
                get(handle).post(handle),
            )
            .route("/v1/assets/models/{name}/rollback", post(handle))
            .route("/v1/assets/models/{name}/revoke", post(handle))
            .route(
                "/v1/assets/queries/{id}",
                post(handle).get(handle).delete(handle),
            )
            .route("/v1/assets/queries/{id}/recover", post(handle))
            .route("/v1/assets/audit", get(handle));
    }
    Ok(router.with_state(Arc::new(Service {
        directory: Arc::new(directory),
        managed,
        slots: Semaphore::new(8),
        controls: Semaphore::new(2),
        status: Semaphore::new(2),
    })))
}

fn failure(status: StatusCode, code: &str) -> Response {
    (status, Json(json!({"error":{"code":code}}))).into_response()
}

fn classification(error: Error) -> (StatusCode, &'static str) {
    match error {
        Error::Invalid => (StatusCode::BAD_REQUEST, "INVALID_REQUEST"),
        Error::InvalidSql => (StatusCode::BAD_REQUEST, "INVALID_SQL"),
        Error::InvalidQuery => (StatusCode::UNPROCESSABLE_ENTITY, "INVALID_QUERY"),
        Error::DdlSyntax(_) => (StatusCode::BAD_REQUEST, "INVALID_DDL"),
        Error::RetirementBlocked { .. } => (StatusCode::CONFLICT, "RETIREMENT_BLOCKED"),
        Error::Unauthorized => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
        Error::Forbidden => (StatusCode::FORBIDDEN, "FORBIDDEN"),
        Error::NotFound | Error::NotAuthorized | Error::HiddenNotFound | Error::Retired => {
            (StatusCode::NOT_FOUND, "NOT_FOUND")
        }
        Error::Conflict => (StatusCode::CONFLICT, "CONFLICT"),
        Error::Cancelled => (StatusCode::CONFLICT, "CANCELLED"),
        Error::TooLarge
        | Error::ReaderRowLimit
        | Error::ReaderByteLimit
        | Error::ResponseByteLimit => (StatusCode::PAYLOAD_TOO_LARGE, "RESOURCE_LIMIT"),
        Error::Model => (StatusCode::UNPROCESSABLE_ENTITY, "INVALID_MODEL"),
        Error::Policy(_) => (StatusCode::UNPROCESSABLE_ENTITY, "POLICY_BLOCKED"),
        Error::Binding => (StatusCode::UNPROCESSABLE_ENTITY, "BINDING_MISMATCH"),
        Error::Breaking => (StatusCode::UNPROCESSABLE_ENTITY, "BREAKING_CHANGE"),
        Error::Review => (StatusCode::UNPROCESSABLE_ENTITY, "REVIEW_REQUIRED"),
        Error::Backend => (StatusCode::BAD_GATEWAY, "BACKEND_FAILED"),
        Error::Timeout => (StatusCode::GATEWAY_TIMEOUT, "TIMEOUT"),
        Error::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "CATALOG_UNAVAILABLE"),
    }
}

fn catalog_error(status: StatusCode, code: &str, error: Error) -> Response {
    let detail = match error {
        Error::DdlSyntax(offset) => json!({"code":code,"offset":offset}),
        Error::RetirementBlocked {
            publication,
            dependency,
            query,
        } => {
            let blockers: Vec<_> = [
                (publication, "publication"),
                (dependency, "dependency"),
                (query, "query"),
            ]
            .into_iter()
            .filter_map(|(blocked, label)| blocked.then_some(label))
            .collect();
            json!({"code":code,"blockers":blockers})
        }
        _ => return failure(status, code),
    };
    (status, Json(json!({"error":detail}))).into_response()
}

fn unique<'header>(headers: &'header HeaderMap, name: &str) -> Option<&'header str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

type Params = BTreeMap<String, String>;

fn number(params: &Params, key: &str) -> Result<Option<i64>, Error> {
    params
        .get(key)
        .map(|raw| {
            if !raw.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(Error::Invalid);
            }
            raw.parse::<i64>().map_err(|_| Error::Invalid)
        })
        .transpose()
}

/// 表依赖查询的路径在目标后还有一段；其余目录读取返回 `None`。
fn dependents<'input>(
    route: &str,
    path: &'input Params,
    params: &'input Params,
) -> Result<Option<Dependents<'input>>, Error> {
    if !route
        .strip_prefix("/v1/catalog/objects/")
        .is_some_and(|rest| rest.contains('/'))
    {
        return Ok(None);
    }
    if !params
        .keys()
        .all(|key| matches!(key.as_str(), "version" | "compare" | "model"))
    {
        return Err(Error::Invalid);
    }
    Ok(Some(Dependents {
        target: path.get("target").ok_or(Error::Invalid)?,
        version: number(params, "version")?,
        compare: number(params, "compare")?,
        model: params.get("model").map(String::as_str),
    }))
}

fn catalog_read<'input>(
    route: &str,
    path: &'input Params,
    params: &'input Params,
) -> Result<CatalogRead<'input>, Error> {
    let value = |key: &str| params.get(key).map(String::as_str);
    let number = |key: &str| number(params, key);
    let only = |keys: &[&str]| params.keys().all(|key| keys.contains(&key.as_str()));
    match route {
        "/v1/catalog/catalogs" if params.is_empty() => Ok(CatalogRead::Catalogs),
        "/v1/catalog/schemas" if only(&["catalog"]) => Ok(CatalogRead::Schemas(
            value("catalog").ok_or(Error::Invalid)?,
        )),
        "/v1/catalog/objects"
            if only(&["catalog", "schema", "kind", "name", "limit", "cursor"]) =>
        {
            Ok(CatalogRead::Objects {
                catalog: value("catalog").unwrap_or("local"),
                schema: value("schema").unwrap_or("default"),
                kind: value("kind"),
                name: value("name"),
                limit: number("limit")?.unwrap_or(100),
                cursor: value("cursor"),
            })
        }
        _ if only(&["version"]) => Ok(CatalogRead::Describe {
            target: path.get("target").ok_or(Error::Invalid)?,
            version: number("version")?,
        }),
        _ => Err(Error::Invalid),
    }
}

async fn handle(
    State(service): State<Arc<Service>>,
    path: Result<Path<Params>, PathRejection>,
    request: Request,
) -> Response {
    let started = std::time::Instant::now();
    let Some(session) = unique(request.headers(), header::AUTHORIZATION.as_str())
        .and_then(|value| value.strip_prefix("Bearer "))
        .and_then(|token| service.directory.session(token).ok())
    else {
        return failure(StatusCode::UNAUTHORIZED, "UNAUTHORIZED");
    };
    let controls = request.method() == Method::DELETE;
    let slots = if controls {
        &service.controls
    } else if request.method() == Method::GET
        && path
            .as_ref()
            .is_ok_and(|path| path.contains_key("id") || path.contains_key("run"))
    {
        &service.status
    } else {
        &service.slots
    };
    let Ok(_slot) = slots.try_acquire() else {
        return failure(StatusCode::SERVICE_UNAVAILABLE, "CATALOG_UNAVAILABLE");
    };
    let path_end = request.uri().path().rsplit('/').next().unwrap_or_default();
    let action = match (request.method(), path_end) {
        (&Method::DELETE, _) => "cancel",
        (&Method::POST, "models") => "create",
        (&Method::POST, "tables") => "register",
        (&Method::POST, "ddl") => "ddl",
        (&Method::POST, "revisions") => "save",
        (&Method::POST, "publications") => "publish",
        (&Method::POST, "rollback") => "rollback",
        (&Method::POST, "check") => "check",
        (&Method::POST, "revoke") => "revoke",
        (&Method::POST, "recover") => "recover",
        (&Method::POST, "sync") => "sync",
        (&Method::POST, _) => "query",
        (_, "audit") => "audit",
        _ => "read",
    };
    // 失败分支拿不到 path（下一行开始消费），先取出路径里的查询 ID 与模型名供审计使用。
    let (path_id, path_name) = match &path {
        Ok(Path(params)) => (params.get("id").cloned(), params.get("name").cloned()),
        Err(_) => (None, None),
    };
    let operation = async {
        let Path(path) = path.map_err(|_| Error::Invalid)?;
        let name = path.get("name").map(String::as_str);
        if request.uri().path().starts_with(external::PREFIX) {
            let (parts, body) = request.into_parts();
            return external::respond(&session, &path, parts, body).await;
        }
        let route = request.uri().path();
        if request.method() != Method::POST && route.starts_with("/v1/catalog/") {
            let managed = service.managed.as_ref().ok_or(Error::NotFound)?;
            let Query(pairs) = Query::<Vec<(String, String)>>::try_from_uri(request.uri())
                .map_err(|_| Error::Invalid)?;
            let mut params = Params::new();
            for (key, value) in pairs {
                if params.insert(key, value).is_some() {
                    return Err(Error::Invalid);
                }
            }
            let body = match dependents(route, &path, &params)? {
                Some(request) => session.dependents(&managed.deployment, request).await?,
                None => {
                    let read = catalog_read(route, &path, &params)?;
                    session.catalog_read(&managed.deployment, read).await?
                }
            };
            return Ok(Json(body).into_response());
        }
        let Query(mut params) =
            Query::<Params>::try_from_uri(request.uri()).map_err(|_| Error::Invalid)?;
        if route == "/v1/assets/session"
            || route == "/v1/assets/published"
            || route.starts_with("/v1/assets/published/")
        {
            let managed = service.managed.as_ref().ok_or(Error::NotFound)?;
            let after = if route == "/v1/assets/published" {
                params.remove("after")
            } else {
                None
            };
            if !params.is_empty() {
                return Err(Error::Invalid);
            }
            let body = if route == "/v1/assets/session" {
                session.capabilities(&managed.deployment)?
            } else {
                session
                    .published(&managed.deployment, name, after.as_deref())
                    .await?
            };
            return Ok(Json(body).into_response());
        }
        if request.method() != Method::POST && name.is_none() {
            if path.contains_key("id") || action == "audit" {
                if !params.is_empty() {
                    return Err(Error::Invalid);
                }
                let managed = service.managed.as_ref().ok_or(Error::NotFound)?;
                if let Some(raw) = path.get("id") {
                    if controls {
                        managed.cancel(session.clone(), raw).await?;
                        return Ok((
                            StatusCode::ACCEPTED,
                            Json(json!({"query_id":raw,"accepted":true})),
                        )
                            .into_response());
                    }
                    return Ok(Json(managed.status(&session, raw).await?).into_response());
                }
                return Ok(Json(managed.audit(&session).await?).into_response());
            }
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
        if parts.uri.path() == "/v1/assets/ddl" {
            let key = unique(&parts.headers, "idempotency-key");
            let result = session.ddl(key, &bytes).await?;
            let status = match result {
                DdlResult::Written(_) => StatusCode::CREATED,
                _ => StatusCode::OK,
            };
            return Ok((status, Json(result)).into_response());
        }
        if let Some(raw) = path.get("id") {
            let managed = service.managed.as_ref().ok_or(Error::NotFound)?;
            if action == "recover" {
                managed.recover(&session, raw, &bytes).await?;
                return Ok(Json(json!({"query_id":raw,"state":"reviewed"})).into_response());
            }
            return managed
                .submit(
                    session.clone(),
                    raw,
                    bytes,
                    if parts.uri.path().starts_with("/v2/assets/sql/") {
                        managed::Submission::Scoped
                    } else if parts.uri.path().starts_with("/v1/assets/sql/") {
                        managed::Submission::Sql
                    } else {
                        managed::Submission::Registered
                    },
                )
                .await;
        }
        if action == "revoke" {
            let managed = service.managed.as_ref().ok_or(Error::NotFound)?;
            managed
                .revoke(
                    session.clone(),
                    name.ok_or(Error::Invalid)?.to_owned(),
                    bytes,
                )
                .await?;
            return Ok((StatusCode::ACCEPTED, Json(json!({"accepted":true}))).into_response());
        }
        if parts.uri.path().ends_with("/check") {
            return Ok(
                Json(session.check(name.ok_or(Error::Invalid)?, &bytes).await?).into_response(),
            );
        }
        let key = unique(&parts.headers, "idempotency-key").ok_or(Error::Invalid)?;
        if parts.uri.path() == "/v1/catalog/tables" {
            let managed = service.managed.as_ref().ok_or(Error::NotFound)?;
            return Ok(Json(managed.register(&session, key, &bytes).await?).into_response());
        }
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
    match timeout(Duration::from_secs(10), operation)
        .await
        .unwrap_or(Err(Error::Timeout))
    {
        Ok(response) => response,
        Err(error) => {
            let (status, code) = classification(error);
            if let Some(managed) = &service.managed {
                let elapsed = started.elapsed();
                let budget = Duration::from_secs(10).saturating_sub(elapsed);
                if !matches!(
                    timeout(
                        budget,
                        session.record_failure(
                            action,
                            code,
                            error.reason(),
                            path_id.as_deref(),
                            path_name.as_deref(),
                            elapsed.as_millis() as i64
                        )
                    )
                    .await,
                    Ok(Ok(()))
                ) {
                    managed
                        .audit_failures
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
            catalog_error(status, code, error)
        }
    }
}
