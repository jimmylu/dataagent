use clap::{Parser, Subcommand};
use std::net::SocketAddr;

#[derive(Parser)]
#[command(name = "metric", version, about = "语义层API与CLI（工程骨架）")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 启动HTTP接口，默认仅监听本机。
    Serve {
        #[arg(long, default_value = "127.0.0.1:8080")]
        bind: SocketAddr,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    match Cli::parse().command {
        Commands::Serve { bind } => {
            let listener = tokio::net::TcpListener::bind(bind).await?;
            eprintln!("metric listening on {}", listener.local_addr()?);
            axum::serve(listener, metric_api::app())
                .with_graceful_shutdown(async {
                    if let Err(error) = tokio::signal::ctrl_c().await {
                        eprintln!("无法监听退出信号: {error}");
                    }
                })
                .await?;
        }
    }
    Ok(())
}
