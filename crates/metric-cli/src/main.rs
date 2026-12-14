use clap::{Parser, Subcommand};
use std::net::SocketAddr;
use std::process::ExitCode;

mod compile;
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
    /// 启动HTTP接口，默认仅监听本机。
    Serve {
        #[arg(long, default_value = "127.0.0.1:8080")]
        bind: SocketAddr,
        #[arg(long, help = "在回环地址启用需认证的 Doris 查询接口")]
        enable_query: bool,
    },
}

#[tokio::main]
async fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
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
        Commands::Serve { bind, enable_query } => {
            let mut app = metric_api::app()?;
            if enable_query {
                if !bind.ip().is_loopback() {
                    return Err("查询只允许回环监听".into());
                }
                let token = std::env::var("METRIC_QUERY_TOKEN").map_err(|_| "缺少查询令牌")?;
                app = app.merge(metric_api::query_routes(query::reader()?, &token)?);
            }
            let listener = tokio::net::TcpListener::bind(bind).await?;
            eprintln!("metric listening on {}", listener.local_addr()?);
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    if let Err(error) = tokio::signal::ctrl_c().await {
                        eprintln!("无法监听退出信号: {error}");
                    }
                })
                .await?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
