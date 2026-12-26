use std::{env, io, time::Duration};

use axum::Router;
use hyper::server::conn::http1;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    server::graceful::GracefulShutdown,
    service::TowerToHyperService,
};
use metric_tls::{Credentials, InvalidCredentials};
use tokio::{net::TcpListener, time::timeout};
use tokio_rustls::TlsAcceptor;

const CONNECTION_LIMIT: usize = 128;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

pub fn configure(enabled: bool) -> Result<Option<TlsAcceptor>, InvalidCredentials> {
    match (
        enabled,
        env::var_os("METRIC_SERVER_CERT_FILE"),
        env::var_os("METRIC_SERVER_KEY_FILE"),
        env::var_os("METRIC_CLIENT_CA_FILE"),
    ) {
        (false, None, None, None) => Ok(None),
        (true, Some(cert), Some(key), Some(ca)) => {
            let identity = Credentials::load(cert.as_ref(), key.as_ref(), ca.as_ref())?;
            Ok(Some(TlsAcceptor::from(std::sync::Arc::new(
                identity.server()?,
            ))))
        }
        _ => Err(InvalidCredentials),
    }
}

pub async fn serve(
    listener: TcpListener,
    app: Router,
    acceptor: TlsAcceptor,
    shutdown: impl Future<Output = ()>,
) -> io::Result<()> {
    let connections = GracefulShutdown::new();
    tokio::pin!(shutdown);
    loop {
        let (socket, _) = tokio::select! {
            _ = &mut shutdown => break,
            accepted = listener.accept() => accepted?,
        };
        if connections.count() >= CONNECTION_LIMIT {
            continue;
        }
        let watcher = connections.watcher();
        let handshake = acceptor.accept(socket);
        let service = TowerToHyperService::new(app.clone());
        tokio::spawn(async move {
            let Ok(Ok(stream)) = timeout(HANDSHAKE_TIMEOUT, handshake).await else {
                return;
            };
            let connection = http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(10))
                .serve_connection(TokioIo::new(stream), service);
            let _ = watcher.watch(connection).await;
        });
    }
    drop(listener);
    connections.shutdown().await;
    Ok(())
}
