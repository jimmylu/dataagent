//! 外部目录实例的同步与只读入口（060；061 补充对象的可选键）。只在受管模式挂载。

use axum::{
    Json,
    body::{Body, to_bytes},
    extract::Query,
    http::{Method, StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use metric_catalog::{Error, ExternalPage, Session, SyncEvent, SyncRun, SyncStatus};
use serde_json::{Value, json};

use super::{Params, number, unique};

pub(super) const PREFIX: &str = "/v1/catalog/external/";

fn run(run: &SyncRun) -> Value {
    json!({
        "id":run.id,"seq":run.seq,"state":run.state,"category":run.category,"mode":run.mode,
        "phase":run.phase,"pages":run.pages,"bytes":run.bytes,"objects":run.objects,
        "duplicates":run.duplicates,"probes":run.probes,"details":run.details,
        "retries":run.retries,"started_at":run.started_at,"finished_at":run.finished_at,
    })
}

fn status(status: &SyncStatus) -> Value {
    json!({
        "state":status.state,"generation":status.generation,
        "last":status.last.as_ref().map(run),"running":status.running.as_ref().map(run),
        "queue":status.queue,"committed_at":status.committed_at,"full_at":status.full_at,
        "drift":status.drift,"blocks":status.blocks,"failures":status.failures,
    })
}

fn events(events: &[SyncEvent]) -> Value {
    let events: Vec<Value> = events
        .iter()
        .map(|event| {
            json!({
                "seq":event.seq,"created_at":event.created_at,"run":event.run,
                "actor":event.actor,"action":event.action,"outcome":event.outcome,
                "category":event.category,"amount":event.amount,
            })
        })
        .collect();
    json!({"events":events})
}

/// 只投影对象形状。远端标识、版本、定义与依赖只在有值时出现，部分可见的对象带
/// `partial`；没有这些内容的实例输出不变。
fn objects(page: ExternalPage) -> Result<Value, Error> {
    let mut items = Vec::with_capacity(page.objects.len());
    for object in page.objects {
        let Some(payload) = object.payload else {
            items.push(json!({"ref":object.ref_no,"name":object.name,"oversized":true}));
            continue;
        };
        let mut payload: Value = serde_json::from_str(&payload).map_err(|_| Error::Unavailable)?;
        let mut take = |key: &str| payload.get_mut(key).map_or(Value::Null, Value::take);
        let mut item = json!({
            "ref":object.ref_no,"namespace":take("namespace"),"kind":take("kind"),
            "name":object.name,"observed_at":object.observed_at,
            "fields":take("fields"),"unknown":take("unknown"),
        });
        for key in ["id", "version", "definition", "dependencies"] {
            let value = take(key);
            let valued = match &value {
                Value::String(text) => !text.is_empty(),
                Value::Array(paths) => !paths.is_empty(),
                _ => false,
            };
            if valued {
                item[key] = value;
            }
        }
        if take("visibility") == "partial" {
            item["partial"] = json!(true);
        }
        items.push(item);
    }
    Ok(json!({"state":page.state,"snapshot":page.snapshot,"objects":items,"next":page.next}))
}

pub(super) async fn respond(
    session: &Session,
    path: &Params,
    parts: Parts,
    body: Body,
) -> Result<Response, Error> {
    let Query(pairs) =
        Query::<Vec<(String, String)>>::try_from_uri(&parts.uri).map_err(|_| Error::Invalid)?;
    let mut params = Params::new();
    for (key, value) in pairs {
        if params.insert(key, value).is_some() {
            return Err(Error::Invalid);
        }
    }
    let only = |keys: &[&str]| params.keys().all(|key| keys.contains(&key.as_str()));
    let instance = path.get("instance").ok_or(Error::Invalid)?;
    let tail: Vec<&str> = parts
        .uri
        .path()
        .strip_prefix(PREFIX)
        .ok_or(Error::NotFound)?
        .split('/')
        .skip(1)
        .collect();
    let accepted =
        |found: SyncRun| (StatusCode::ACCEPTED, Json(json!({"run":run(&found)}))).into_response();
    match (&parts.method, tail.as_slice()) {
        (&Method::GET, []) if params.is_empty() => {
            Ok(Json(status(&session.sync_status(instance).await?)).into_response())
        }
        (&Method::POST, ["sync"]) if params.is_empty() => {
            let key = unique(&parts.headers, "idempotency-key").ok_or(Error::Invalid)?;
            if !to_bytes(body, 1).await.is_ok_and(|bytes| bytes.is_empty()) {
                return Err(Error::Invalid);
            }
            Ok(accepted(session.start_sync(instance, key).await?))
        }
        (method, ["sync", _]) if params.is_empty() => {
            let id = path.get("run").ok_or(Error::Invalid)?;
            if method == Method::DELETE {
                return Ok(accepted(session.cancel_sync(instance, id).await?));
            }
            let found = session.sync_run(instance, id).await?;
            Ok(Json(json!({"run":run(&found)})).into_response())
        }
        (&Method::GET, ["events"]) if only(&["after", "limit"]) => {
            let after = number(&params, "after")?.unwrap_or(0);
            let limit = number(&params, "limit")?.unwrap_or(100);
            let found = session.sync_events(instance, after, limit).await?;
            Ok(Json(events(&found)).into_response())
        }
        (&Method::GET, ["objects"]) if only(&["after", "limit", "snapshot"]) => {
            let after = number(&params, "after")?.unwrap_or(0);
            let limit = number(&params, "limit")?.unwrap_or(100);
            let snapshot = number(&params, "snapshot")?;
            let page = session
                .external_objects(instance, after, limit, snapshot)
                .await?;
            Ok(Json(objects(page)?).into_response())
        }
        _ => Err(Error::Invalid),
    }
}
