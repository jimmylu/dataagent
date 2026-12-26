use std::collections::BTreeSet;

use metric_client::{
    Failure,
    console::{Console, Query, SQL_LIMIT, Session},
};
use rustyline::{
    Config, Context, Editor, Helper, completion::Completer, error::ReadlineError,
    highlight::Highlighter, hint::Hinter, history::MemHistory, validate::Validator,
};

use super::{Format, Input, execute, output::escaped, scan};

struct Shell {
    client: Console,
    session: Session,
    last: Option<String>,
    after: Option<String>,
    models: BTreeSet<String>,
}

impl Helper for Shell {}
impl Validator for Shell {}
impl Highlighter for Shell {}
impl Hinter for Shell {
    type Hint = String;
}

impl Completer for Shell {
    type Candidate = String;

    fn complete(
        &self,
        line: &str,
        pos: usize,
        _: &Context<'_>,
    ) -> rustyline::Result<(usize, Vec<String>)> {
        let before = &line[..pos];
        let start = before
            .trim_end_matches(|ch: char| !ch.is_whitespace())
            .len();
        let prefix = &before[start..];
        let matches = if start == 0 && prefix.starts_with('\\') {
            self.commands()
                .into_iter()
                .filter(|name| name.starts_with(prefix))
                .map(str::to_owned)
                .collect()
        } else {
            self.models
                .iter()
                .filter(|name| name.starts_with(prefix))
                .cloned()
                .collect()
        };
        Ok((start, matches))
    }
}

impl Shell {
    fn commands(&self) -> Vec<&'static str> {
        let mut commands = vec!["\\?", "\\q"];
        if self.session.execute {
            commands.extend(["\\run", "\\status", "\\d"]);
            if self.session.discover {
                commands.push("\\d+");
            }
            if self.session.sql && self.session.read {
                commands.push("\\edit");
            }
        }
        commands
    }

    fn help(&self) {
        if self.session.sql {
            println!("输入语义 SQL，以 ; 结束。");
        } else if self.session.execute {
            println!("仅可运行登记查询。");
        } else {
            println!("当前账号没有执行权限。");
        }
        if self.session.execute {
            if self.session.discover {
                println!("\\d 看模型   \\d+ 下一页");
            }
            println!("\\d 模型 看发布   \\run 模型.查询名 运行   \\status [UUID] 查状态");
            if self.session.read && self.session.sql {
                println!("\\edit 模型.查询名 编辑示例");
            }
        }
        println!(
            "目录按对象授权   SHOW OBJECTS;   SHOW TABLES;   SHOW METRIC VIEWS;   DESCRIBE 名称;"
        );
        println!("切换目录   USE CATALOG 名称;   USE SCHEMA 名称;");
        println!("\\? 帮助   \\q 退出");
    }

    async fn command(&mut self, line: &str) -> Result<Option<String>, Failure> {
        let words: Vec<_> = line.split_whitespace().collect();
        match words.as_slice() {
            ["\\?"] => self.help(),
            ["\\status"] | ["\\status", _] => {
                if let Some(id) = words.get(1).copied().or(self.last.as_deref()) {
                    println!("{id} · {}", self.client.status(id).await?);
                } else {
                    println!("本次会话还没有查询。");
                }
            }
            [page @ ("\\d" | "\\d+")] if self.session.discover && self.session.execute => {
                if *page == "\\d+" && self.after.is_none() {
                    println!("没有下一页。用 \\d 查看首页。");
                    return Ok(None);
                }
                let after = if *page == "\\d+" {
                    self.after.as_deref()
                } else {
                    None
                };
                let models = self.client.published(after).await?;
                self.after = models
                    .last()
                    .filter(|_| models.len() == 100)
                    .map(|item| item.name.clone());
                if models.is_empty() {
                    println!("没有可显示的模型。");
                }
                for item in models {
                    println!("{}   发布 {}", item.name, item.publication);
                    self.models.insert(item.name);
                }
                if self.after.is_some() {
                    println!("\\d+ 下一页");
                }
            }
            ["\\d", model] if self.session.execute => {
                let detail = self.client.describe(model).await?;
                self.models.insert(detail.name.clone());
                println!(
                    "{}   发布 {}   定义 {}",
                    detail.name, detail.publication, detail.revision
                );
                if self.session.read {
                    for (label, names) in [("维度", detail.dimensions), ("度量", detail.measures)]
                    {
                        if let Some(names) = names {
                            println!("{label}   {}", escaped(&names.join("  ")));
                        }
                    }
                }
                for item in detail.queries {
                    println!("\\run {model}.{}", item.name);
                    if self.session.read
                        && let Some(sql) = item.sql
                    {
                        if self.session.sql {
                            println!("\\edit {model}.{}", item.name);
                        } else {
                            println!("{}", escaped(&sql));
                        }
                    }
                }
            }
            [action @ ("\\edit" | "\\run"), key] if self.session.execute => {
                let (model, name) = key.split_once('.').ok_or(Failure::Input)?;
                if *action == "\\run" {
                    execute(
                        &self.client,
                        Query::Registered { model, name },
                        Format::Table,
                        &mut self.last,
                    )
                    .await;
                } else if self.session.read && self.session.sql {
                    let detail = self.client.describe(model).await?;
                    let mut sql = detail
                        .queries
                        .into_iter()
                        .find(|item| item.name == name)
                        .and_then(|item| item.sql)
                        .ok_or(Failure::Input)?;
                    println!("示例来自发布 {}，编辑后按回车执行。", detail.publication);
                    if scan(&sql) == Input::Single {
                        sql.push_str("\n;");
                    }
                    return Ok(Some(sql.replace("\r\n", "\n").replace('\r', "\n")));
                } else {
                    println!("编辑示例需要定义读取和临时 SQL 权限。[FORBIDDEN]");
                }
            }
            _ => println!("命令不可用，输入 \\? 查看用法。"),
        }
        Ok(None)
    }
}

pub async fn run(client: Console, session: Session) -> rustyline::Result<()> {
    let config = Config::builder().max_history_size(50)?.build();
    let history = MemHistory::with_config(&config);
    let mut editor = Editor::<Shell, MemHistory>::with_history(config, history)?;
    let shell = Shell {
        client,
        session,
        last: None,
        after: None,
        models: BTreeSet::new(),
    };
    shell.help();
    editor.set_helper(Some(shell));
    let mut sql = String::new();
    let mut initial = String::new();
    loop {
        let prompt = if sql.is_empty() {
            "metric> "
        } else {
            "    -> "
        };
        let prefill = std::mem::take(&mut initial);
        let (returned, result) = tokio::task::spawn_blocking(move || {
            let result = editor.readline_with_initial(prompt, (&prefill, ""));
            (editor, result)
        })
        .await
        .map_err(std::io::Error::other)?;
        editor = returned;
        let line = match result {
            Ok(line) => line,
            Err(ReadlineError::Interrupted) => {
                sql.clear();
                continue;
            }
            Err(ReadlineError::Eof) => break,
            Err(error) => return Err(error),
        };
        if sql.len() + line.len() > SQL_LIMIT {
            sql.clear();
            println!("输入超过 16 KiB，已丢弃。[RESOURCE_LIMIT]");
            continue;
        }
        if sql.is_empty() && line.trim_start().starts_with('\\') {
            let command = line.trim();
            if command == "\\q" {
                break;
            }
            if command.contains(['\r', '\n']) {
                println!("每次只能输入一条命令。[INVALID_REQUEST]");
                continue;
            }
            editor.add_history_entry(command)?;
            if let Some(shell) = editor.helper_mut() {
                match shell.command(command).await {
                    Ok(Some(text)) => initial = text,
                    Ok(None) => {}
                    Err(error) => {
                        Format::Table.failure(error, None);
                    }
                }
            }
            continue;
        }
        sql.push_str(&line);
        match scan(&sql) {
            Input::Empty => {}
            Input::Multiple => println!("每次只能执行一条语句。[INVALID_SQL]"),
            Input::More | Input::Single => {
                sql.push('\n');
                continue;
            }
            Input::Complete => {
                editor.add_history_entry(sql.as_str())?;
                if let Some(shell) = editor.helper_mut() {
                    super::statement(
                        &mut shell.client,
                        &sql,
                        Format::Table,
                        shell.session.sql,
                        &mut shell.last,
                    )
                    .await;
                }
            }
        }
        sql.clear();
    }
    Ok(())
}
