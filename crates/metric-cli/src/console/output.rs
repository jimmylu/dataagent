use metric_client::{Failure, console::ResultSet};
use serde_json::json;
use std::{process::ExitCode, time::Duration};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Format {
    Table,
    Json,
}

pub fn escaped(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_control() || matches!(ch, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            out.extend(ch.escape_default());
        } else {
            out.push(ch);
        }
    }
    out
}

impl Format {
    pub fn error(self, code: &str, hint: &str, id: Option<&str>, exit: u8) -> ExitCode {
        match self {
            Self::Json => {
                let mut body = json!({"error":{"code":code}});
                if let Some(id) = id {
                    body["query_id"] = json!(id);
                }
                eprintln!("{body}");
            }
            Self::Table => {
                eprintln!("{hint} [{code}]");
                if let Some(id) = id {
                    eprintln!("查询编号 {id}");
                }
            }
        }
        ExitCode::from(exit)
    }

    pub fn failure(self, error: Failure, id: Option<&str>) -> ExitCode {
        let (code, exit) = match &error {
            Failure::Input => ("INVALID_REQUEST", 2),
            Failure::Service => ("CATALOG_UNAVAILABLE", 1),
            Failure::Rejected { status, detail } => {
                let code = detail["code"]
                    .as_str()
                    .filter(|known| {
                        matches!(
                            *known,
                            "INVALID_REQUEST"
                                | "INVALID_SQL"
                                | "INVALID_QUERY"
                                | "POLICY_BLOCKED"
                                | "UNAUTHORIZED"
                                | "FORBIDDEN"
                                | "NOT_FOUND"
                                | "CONFLICT"
                                | "CANCELLED"
                                | "RESOURCE_LIMIT"
                                | "BINDING_MISMATCH"
                                | "BACKEND_FAILED"
                                | "TIMEOUT"
                                | "CATALOG_UNAVAILABLE"
                        )
                    })
                    .unwrap_or("SERVICE_ERROR");
                (code, if *status < 500 { 2 } else { 1 })
            }
        };
        let hint = match code {
            "INVALID_SQL" => "请输入一条只访问单个语义模型的 SELECT。",
            "INVALID_QUERY" => "请核对模型的维度、度量和查询表达式。",
            "POLICY_BLOCKED" => "该查询未获执行许可。请核对日期、分组和列名。",
            "UNAUTHORIZED" => "请检查目录令牌。",
            "FORBIDDEN" => "当前账号无此权限。",
            "NOT_FOUND" => "未找到可访问的模型、发布或任务。",
            "CANCELLED" => "查询已取消。",
            _ if exit == 1 && id.is_some() => {
                "未确认执行结果，请用 \\status 或 metric model status 核实。"
            }
            _ if exit == 1 => "请检查服务地址、证书和服务状态。",
            _ => "请检查输入。",
        };
        self.error(code, hint, id, exit)
    }

    pub fn show(self, result: ResultSet, elapsed: Duration) {
        if matches!(self, Self::Json) {
            println!("{}", json!(result));
            return;
        }
        let headers: Vec<_> = result
            .schema
            .iter()
            .map(|column| escaped(&column.name))
            .collect();
        let mut widths: Vec<_> = headers.iter().map(|name| name.width()).collect();
        let rows: Vec<Vec<_>> = result
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .map(|(index, value)| {
                        let cell = match value {
                            None => "NULL".to_owned(),
                            Some(text) if result.schema[index].kind == "utf8" => {
                                format!("'{}'", escaped(text).replace('\'', "''"))
                            }
                            Some(text) => escaped(text),
                        };
                        widths[index] = widths[index].max(cell.width());
                        cell
                    })
                    .collect()
            })
            .collect();
        let rule = widths
            .iter()
            .map(|width| "-".repeat(width + 2))
            .collect::<Vec<_>>()
            .join("+");
        let print_row = |values: &[String], header: bool| {
            print!("|");
            for (index, value) in values.iter().enumerate() {
                let padding = " ".repeat(widths[index] - value.width());
                if header || result.schema[index].kind == "utf8" {
                    print!(" {value}{padding} |");
                } else {
                    print!(" {padding}{value} |");
                }
            }
            println!();
        };
        println!("+{rule}+");
        print_row(&headers, true);
        println!("+{rule}+");
        for row in &rows {
            print_row(row, false);
        }
        println!("+{rule}+");
        println!(
            "{} 行 · {} ms · {} 发布 {}",
            rows.len(),
            elapsed.as_millis(),
            result.model,
            result.publication
        );
    }
}
