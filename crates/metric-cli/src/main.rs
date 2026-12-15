use clap::{Parser, Subcommand};
use std::net::SocketAddr;
use std::process::ExitCode;

mod compile;
mod model;
mod query;

#[derive(Parser)]
#[command(
    name = "metric",
    version,
    about = "语义编译 API、CLI 与 Doris 只读查询"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 离线编译语义查询，输出JSON。
    Compile(compile::Inputs),
    #[command(about = "对已配置的本机 Doris 数据源执行只读查询")]
    Query(query::QueryArgs),
    #[command(about = "通过本机目录服务管理模型版本", subcommand)]
    Model(model::Command),
    #[command(subcommand)]
    Audit(model::Audit),
    #[command(about = "执行受限的模型目录 DDL")]
    Ddl(model::DdlArgs),
    /// 启动HTTP接口，默认仅监听本机。
    Serve {
        #[arg(long, default_value = "127.0.0.1:8080")]
        bind: SocketAddr,
        #[arg(long, help = "在回环地址启用需认证的 Doris 查询接口")]
        enable_query: bool,
        #[arg(
            long,
            conflicts_with = "enable_query",
            help = "仅在回环地址启用模型目录"
        )]
        enable_catalog: bool,
        #[arg(
            long,
            requires = "enable_catalog",
            help = "启用模型发布、回滚和固定版本查询"
        )]
        enable_managed: bool,
    },
}

#[tokio::main]
async fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error)
            if error.use_stderr()
                && std::env::args_os()
                    .nth(1)
                    .is_some_and(|arg| arg == "model" || arg == "audit" || arg == "ddl") =>
        {
            return Ok(model::invalid_arguments());
        }
        Err(error)
            if error.use_stderr()
                && std::env::args_os().nth(1).is_some_and(|arg| arg == "query") =>
        {
            return Ok(query::invalid_arguments()?);
        }
        Err(error) => error.exit(),
    };
    match cli.command {
        Commands::Compile(inputs) => return Ok(compile::run(inputs)?),
        Commands::Query(inputs) => return Ok(query::run(inputs)?),
        Commands::Model(command) => return Ok(model::run(command).await),
        Commands::Ddl(input) => return Ok(model::run(model::Command::Ddl(input)).await),
        Commands::Audit(model::Audit::List) => {
            return Ok(model::run(model::Command::AuditList).await);
        }
        Commands::Serve {
            bind,
            enable_query,
            enable_catalog,
            enable_managed,
        } => {
            let mut app = metric_api::app()?;
            if enable_catalog {
                if !bind.ip().is_loopback() {
                    return Err("目录只允许回环监听".into());
                }
                let config = std::env::var("METRIC_CATALOG_CONFIG").map_err(|_| "缺少目录配置")?;
                let password =
                    std::env::var("METRIC_CATALOG_PASSWORD").map_err(|_| "缺少目录密码")?;
                let directory = metric_catalog::Directory::new(&config, &password)
                    .map_err(|_| "目录配置无效")?;
                app = app.merge(if enable_managed {
                    query::managed(directory).await?
                } else {
                    metric_api::catalog_routes(directory)
                        .await
                        .map_err(|_| "目录不可用")?
                });
            }
            if enable_query {
                if !bind.ip().is_loopback() {
                    return Err("查询只允许回环监听".into());
                }
                let token = std::env::var("METRIC_QUERY_TOKEN").map_err(|_| "缺少查询令牌")?;
                app = app.merge(metric_api::query_routes(query::reader()?, &token)?);
            }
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
                if let Err(error) = tokio::signal::ctrl_c().await {
                    eprintln!("无法监听退出信号: {error}");
                }
            };
            let listener = tokio::net::TcpListener::bind(bind).await?;
            eprintln!("metric listening on {}", listener.local_addr()?);
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown)
                .await?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
