use std::process::ExitCode;

use metric_client::console::{Console, DirectoryResult, Discovery, Object};

use super::{Format, output::escaped};

fn parse<'input>(words: &[&'input str]) -> Option<Discovery<'input>> {
    let (kind, rest) = match words {
        ["show", "catalogs"] => return Some(Discovery::Catalogs),
        ["show", "schemas"] | ["show", "schemas", "in", "local"] => {
            return Some(Discovery::Schemas);
        }
        ["describe", target] => {
            return Some(Discovery::Describe {
                target,
                version: None,
            });
        }
        ["describe", target, "version", number] => {
            return Some(Discovery::Describe {
                target,
                version: Some(number.parse().ok()?),
            });
        }
        ["show", "objects", rest @ ..] => (None, rest),
        ["show", "tables", rest @ ..] => (Some("TABLE"), rest),
        ["show", "metric", "views", rest @ ..] => (Some("METRIC_VIEW"), rest),
        _ => return None,
    };
    let rest = rest.strip_prefix(&["in", "local.default"]).unwrap_or(rest);
    let (limit, rest) = match rest {
        ["limit", number, tail @ ..] => (number.parse().ok()?, tail),
        _ => (100, rest),
    };
    let cursor = match rest {
        [] => None,
        ["after", token] => Some(*token),
        _ => return None,
    };
    Some(Discovery::Objects {
        kind,
        name: None,
        limit,
        cursor,
    })
}

pub(super) async fn dispatch(client: &Console, sql: &str, format: Format) -> Option<ExitCode> {
    let cleaned = super::statement::without_comments(sql);
    let command = cleaned.trim_matches(|ch: char| ch.is_whitespace() || ch == ';');
    let first = command.split_whitespace().next()?;
    if !first.eq_ignore_ascii_case("show") && !first.eq_ignore_ascii_case("describe") {
        return None;
    }
    let text = command.to_ascii_lowercase();
    let words: Vec<_> = text.split_whitespace().collect();
    let Some(request) = parse(&words) else {
        return Some(format.error(
            "INVALID_REQUEST",
            "请使用 SHOW OBJECTS 或 DESCRIBE 名称。",
            None,
            2,
        ));
    };
    Some(match client.discover(request).await {
        Ok(result) => {
            match format {
                Format::Json => println!("{}", serde_json::json!(result)),
                Format::Table => show(result),
            }
            ExitCode::SUCCESS
        }
        Err(error) => format.failure(error, None),
    })
}

fn show(result: DirectoryResult) {
    match result {
        DirectoryResult::Catalogs { catalogs: items }
        | DirectoryResult::Schemas { schemas: items } => {
            if items.is_empty() {
                println!("没有可显示的目录项。");
            }
            for item in items {
                println!("{}", escaped(&item));
            }
        }
        DirectoryResult::Objects {
            objects,
            next_cursor,
        } => {
            if objects.is_empty() {
                println!("没有可显示的对象。");
            } else {
                println!("名称 | 类型 | 版本 | 状态 | 对象 ID");
            }
            for item in objects {
                summary(&item);
            }
            if let Some(cursor) = next_cursor {
                println!("下一页在原命令末尾添加 AFTER {cursor}");
            }
        }
        DirectoryResult::Detail(item) => {
            summary(&item);
            println!("角色 | 序号 | 字段 | 类型 | 可空");
            for field in item.fields.unwrap_or_default() {
                println!(
                    "{} | {} | {} | {} | {}",
                    field.role,
                    field.ordinal,
                    escaped(&field.name),
                    escaped(&field.data_type),
                    field.nullable
                );
            }
        }
    }
}

fn summary(item: &Object) {
    println!(
        "{} | {} | {} | {} | {}",
        item.name, item.kind, item.version, item.status, item.object_id
    );
}
