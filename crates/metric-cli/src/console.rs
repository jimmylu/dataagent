use metric_client::{
    Failure, QueryId,
    console::{Console, Query, ResultSet, SQL_LIMIT},
};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
    process::ExitCode,
    time::Instant,
};

mod config;
mod editor;
mod objects;
mod output;
mod statement;

pub use output::Format;
use statement::{Input, scan};

pub async fn batch(sql: Option<String>, file: Option<PathBuf>, format: Option<Format>) -> ExitCode {
    let format = format.unwrap_or_else(|| {
        if io::stdout().is_terminal() {
            Format::Table
        } else {
            Format::Json
        }
    });
    let sql = match (sql, file) {
        (Some(text), None) => text,
        (None, Some(path)) => match crate::input::read(&path)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
        {
            Some(text) => text,
            None => {
                return format.error("INPUT_IO_ERROR", "请检查 SQL 文件和 UTF-8 编码。", None, 2);
            }
        },
        _ => return format.error("INVALID_ARGUMENTS", "请选择 -c 或 -f。", None, 2),
    };
    if sql.len() > SQL_LIMIT {
        return format.error("RESOURCE_LIMIT", "SQL 上限为 16 KiB。", None, 2);
    }
    if sql.trim_start().starts_with('\\') || !matches!(scan(&sql), Input::Single | Input::Complete)
    {
        return format.error("INVALID_SQL", "请输入一条完整的语义 SQL。", None, 2);
    }
    let mut client = match config::connect() {
        Ok((_, client)) => client,
        Err(hint) => return format.error("INVALID_CONFIG", &hint, None, 1),
    };
    statement(&mut client, &sql, format, true, &mut None).await
}

async fn statement(
    client: &mut Console,
    sql: &str,
    format: Format,
    allow_sql: bool,
    last: &mut Option<String>,
) -> ExitCode {
    if let Some(result) = objects::dispatch(client, sql, format).await {
        return result;
    }
    if !allow_sql {
        return format.error("FORBIDDEN", "当前账号没有临时 SQL 权限。", None, 2);
    }
    execute(client, Query::ScopedSql(sql), format, last).await
}

async fn execute(
    client: &Console,
    query: Query<'_>,
    format: Format,
    last: &mut Option<String>,
) -> ExitCode {
    let id = QueryId::generate();
    *last = Some(id.to_string());
    let start = Instant::now();
    match controlled(client, &id, query, format).await {
        Ok(result) => {
            format.show(result, start.elapsed());
            ExitCode::SUCCESS
        }
        Err(error) => format.failure(error, last.as_deref()),
    }
}

async fn controlled(
    client: &Console,
    id: &QueryId,
    query: Query<'_>,
    format: Format,
) -> Result<ResultSet, Failure> {
    let response = client.execute(id, query);
    tokio::pin!(response);
    tokio::select! {
        result = &mut response => return result,
        signal = tokio::signal::ctrl_c() => {
            if signal.is_err() {
                return response.await;
            }
        }
    }
    tokio::select! {
        result = &mut response => return result,
        accepted = client.cancel(id) => {
            if matches!(format, Format::Table) {
                if accepted.is_ok() {
                    eprintln!("已受理取消申请，等待终态。");
                } else {
                    eprintln!("未确认取消，等待原查询结果。");
                }
            }
        }
    }
    response.await
}

pub async fn shell() -> ExitCode {
    let (address, client) = match config::connect() {
        Ok(connection) => connection,
        Err(hint) => return Format::Table.error("INVALID_CONFIG", &hint, None, 1),
    };
    let session = match client.session().await {
        Ok(session) => session,
        Err(error) => {
            if matches!(
                error,
                Failure::Service | Failure::Rejected { status: 404, .. }
            ) {
                eprintln!(
                    "请检查服务是否启用受管模式。旧版服务请升级，或使用 metric model query。"
                );
            }
            return Format::Table.failure(error, None);
        }
    };
    println!("Metric · {} · {}", session.workspace, address);
    match editor::run(client, session).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => Format::Table.error("TERMINAL_ERROR", "终端不可用。", None, 1),
    }
}
