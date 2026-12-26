use std::process::ExitCode;

use metric_client::console::{Console, DirectoryResult, Discovery, Object};

use super::{Format, output::escaped};

enum Command<'input> {
    Current(Discovery<'input>),
    In(Discovery<'input>, &'input str, Option<&'input str>),
    Catalog(&'input str),
    Schema(&'input str),
}

fn parse<'input>(words: &[&'input str]) -> Option<Command<'input>> {
    let (kind, rest) = match words {
        ["use", "catalog", name] => return Some(Command::Catalog(name)),
        ["use", "schema", name] => return Some(Command::Schema(name)),
        ["show", "catalogs"] => return Some(Command::Current(Discovery::Catalogs)),
        ["show", "schemas"] => return Some(Command::Current(Discovery::Schemas)),
        ["show", "schemas", "in", catalog] => {
            return Some(Command::In(Discovery::Schemas, catalog, None));
        }
        ["describe", target] => {
            return Some(Command::Current(Discovery::Describe {
                target,
                version: None,
            }));
        }
        ["describe", target, "version", number] => {
            return Some(Command::Current(Discovery::Describe {
                target,
                version: Some(number.parse().ok()?),
            }));
        }
        ["show", "objects", rest @ ..] => (None, rest),
        ["show", "tables", rest @ ..] => (Some("TABLE"), rest),
        ["show", "metric", "views", rest @ ..] => (Some("METRIC_VIEW"), rest),
        _ => return None,
    };
    let (scope, rest) = match rest {
        ["in", scope, tail @ ..] => (Some(scope.split_once('.')?), tail),
        _ => (None, rest),
    };
    let (limit, rest) = match rest {
        ["limit", number, tail @ ..] => (number.parse().ok()?, tail),
        _ => (100, rest),
    };
    let cursor = match rest {
        [] => None,
        ["after", token] => Some(*token),
        _ => return None,
    };
    let request = Discovery::Objects {
        kind,
        name: None,
        limit,
        cursor,
    };
    Some(match scope {
        Some((catalog, schema)) => Command::In(request, catalog, Some(schema)),
        None => Command::Current(request),
    })
}

pub(super) async fn dispatch(client: &mut Console, sql: &str, format: Format) -> Option<ExitCode> {
    let cleaned = super::statement::without_comments(sql);
    let command = cleaned.trim_matches(|ch: char| ch.is_whitespace() || ch == ';');
    let first = command.split_whitespace().next()?;
    if !["show", "describe", "use"]
        .iter()
        .any(|keyword| first.eq_ignore_ascii_case(keyword))
    {
        return None;
    }
    let text = command.to_ascii_lowercase();
    let words: Vec<_> = text.split_whitespace().collect();
    let Some(request) = parse(&words) else {
        return Some(format.error(
            "INVALID_REQUEST",
            "请检查 SHOW、DESCRIBE 或 USE 语法。",
            None,
            2,
        ));
    };
    let result = match request {
        Command::Current(query) => client.discover(query).await,
        Command::In(query, catalog, schema) => client.discover_in(query, catalog, schema).await,
        Command::Catalog(name) => {
            return Some(selected(
                client.use_catalog(name).await,
                format,
                "catalog",
                name,
            ));
        }
        Command::Schema(name) => {
            return Some(selected(
                client.use_schema(name).await,
                format,
                "schema",
                name,
            ));
        }
    };
    Some(match result {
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

fn selected(
    result: Result<(), metric_client::Failure>,
    format: Format,
    key: &str,
    name: &str,
) -> ExitCode {
    if let Err(error) = result {
        return format.failure(error, None);
    }
    match format {
        Format::Json => println!("{}", serde_json::json!({(key):name})),
        Format::Table => println!("{key} = {name}"),
    }
    ExitCode::SUCCESS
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
