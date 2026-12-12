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
        Err(CompileError::internal("worker finished"))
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
        Err(CompileError::internal("/private/path"))
    })
    .await;
    assert_eq!(response.status(), 500);
    let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 1024).await?)?;
    assert_eq!(body["error"]["code"], "INTERNAL_ERROR");
    assert_eq!(body["error"]["stage"], "internal");
    assert!(!body.to_string().contains("/private/path"));
    Ok(())
}
