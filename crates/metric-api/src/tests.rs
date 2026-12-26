use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

#[tokio::test]
async fn cancellation_keeps_capacity_until_worker_finishes()
-> Result<(), Box<dyn std::error::Error>> {
    let slots = Arc::new(Semaphore::new(COMPILER_CAPACITY));
    assert_eq!(slots.available_permits(), 4);
    let app = router(slots.clone());
    let _others = slots.try_acquire_many(3)?;
    let (started, running) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let task = tokio::spawn(run(slots.clone(), move || {
        let _ = started.send(());
        let _ = wait.recv();
        Err::<CompileResponse, _>(CompileError::internal("worker finished"))
    }));
    running.await?;
    task.abort();
    assert!(task.await.is_err_and(|error| error.is_cancelled()));
    let request = Request::post("/v1/compile")
        .header("content-type", "application/json")
        .body(Body::from("{}"))?;
    let response = app.oneshot(request).await?;
    assert_eq!(response.status(), 503);
    let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 1024).await?)?;
    assert_eq!(body["error"]["code"], "COMPILER_BUSY");
    assert_eq!(body["error"]["stage"], "request");
    assert_eq!(body["error"]["path"], "");
    release.send(())?;
    let _recovered = slots.acquire().await?;
    Ok(())
}

#[tokio::test]
async fn internal_errors_hide_details() -> Result<(), Box<dyn std::error::Error>> {
    let response = run(Arc::new(Semaphore::new(1)), || {
        Err::<CompileResponse, _>(CompileError::internal("/private/path"))
    })
    .await;
    assert_eq!(response.status(), 500);
    let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 1024).await?)?;
    assert_eq!(body["error"]["code"], "INTERNAL_ERROR");
    assert_eq!(body["error"]["stage"], "internal");
    assert!(!body.to_string().contains("/private/path"));
    Ok(())
}

/// H6206 的并发部分：评估与编译共用同一组名额，占满时返回 503。
#[tokio::test]
async fn assess_shares_compiler_capacity() -> Result<(), Box<dyn std::error::Error>> {
    let slots = Arc::new(Semaphore::new(COMPILER_CAPACITY));
    let app = router(slots.clone());
    let body = r#"{"format":"ossie","document":"name: m"}"#;
    let request = || {
        Request::post("/v1/interop/assess")
            .header("content-type", "application/json")
            .body(Body::from(body))
    };
    let held = slots.clone().try_acquire_many_owned(4)?;
    let response = app.clone().oneshot(request()?).await?;
    assert_eq!(response.status(), 503);
    let value: Value = serde_json::from_slice(&to_bytes(response.into_body(), 1024).await?)?;
    assert_eq!(value["error"]["code"], "COMPILER_BUSY");
    assert_eq!(value["error"]["stage"], "request");
    assert_eq!(value["error"]["path"], "");
    drop(held);
    let response = app.oneshot(request()?).await?;
    assert_eq!(response.status(), 200);
    assert_eq!(slots.available_permits(), 4);
    Ok(())
}
