use clap::Parser;
use metric_db_host::Resolver;
use std::net::SocketAddr;

mod binding;
mod providers;
mod secret;
mod tls;

#[derive(Parser)]
#[command(version, about = "启动语义编译与 Doris HTTP 服务")]
struct Options {
    #[arg(long, default_value = "127.0.0.1:8080")]
    bind: SocketAddr,
    #[arg(
        long,
        help = "启用双向 TLS 1.3，允许非回环监听，所有路由要求客户端证书"
    )]
    mtls: bool,
    #[arg(
        long,
        help = "允许隔离私网数据库 IPv4 和 DNS 名称，不改变 HTTP 监听范围"
    )]
    allow_private_databases: bool,
    #[arg(long, help = "启用需认证的 Doris 查询接口")]
    enable_query: bool,
    #[arg(long, conflicts_with = "enable_query", help = "启用模型目录")]
    enable_catalog: bool,
    #[arg(
        long,
        requires = "enable_catalog",
        help = "启用模型发布、回滚和固定版本查询"
    )]
    enable_managed: bool,
}

async fn routes(options: &Options) -> Result<axum::Router, Box<dyn std::error::Error>> {
    let app = metric_api::app()?;
    let mut resolver = if options.allow_private_databases {
        Resolver::private()
    } else {
        Resolver::default()
    };
    if options.enable_catalog {
        let config = secret::config("METRIC_CATALOG_CONFIG")?;
        let credential = secret::read("METRIC_CATALOG_PASSWORD")?;
        let directory = metric_catalog::Directory::configured(&config, &credential, &mut resolver)
            .await
            .map_err(|_| "目录配置无效")?;
        let catalog = if options.enable_managed {
            providers::register(&directory, &mut resolver).await?;
            binding::managed(directory, &mut resolver).await?
        } else if providers::configured() {
            return Err(providers::NEEDS_MANAGED.into());
        } else {
            metric_api::catalog_routes(directory)
                .await
                .map_err(|_| "目录不可用")?
        };
        return Ok(app.merge(catalog));
    }
    if options.enable_query {
        let token = std::env::var("METRIC_QUERY_TOKEN").map_err(|_| "缺少查询令牌")?;
        return Ok(app.merge(metric_api::query_routes(
            binding::reader(&mut resolver).await?,
            &token,
        )?));
    }
    Ok(app)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let options = Options::parse();
    let tls = tls::configure(options.mtls)?;
    if tls.is_none() && !options.bind.ip().is_loopback() {
        return Err("未启用双向 TLS 时仅允许回环监听".into());
    }
    let app = routes(&options).await?;
    #[cfg(unix)]
    let shutdown = {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate())?;
        let mut interrupt = signal(SignalKind::interrupt())?;
        async move {
            tokio::select! {
                _ = terminate.recv() => {},
                _ = interrupt.recv() => {},
            }
        }
    };
    #[cfg(not(unix))]
    let shutdown = async {
        if tokio::signal::ctrl_c().await.is_err() {
            eprintln!("无法监听退出信号");
        }
    };
    let listener = tokio::net::TcpListener::bind(options.bind).await?;
    eprintln!("metric listening on {}", listener.local_addr()?);
    if let Some(acceptor) = tls {
        tls::serve(listener, app, acceptor, shutdown).await?;
    } else {
        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown)
            .await?;
    }
    Ok(())
}
