use std::collections::BTreeSet;

use metric_compiler::contract::objects;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::snapshot::{Query, Reference};
use crate::{Draft, Error, Revision, Session, parse_request, valid_name};

#[derive(Debug, PartialEq)]
enum Statement<'input> {
    Create {
        name: &'input str,
        replace: bool,
        definition: &'input str,
    },
    Show(&'input str),
    Drop(&'input str),
}

struct Cursor<'input> {
    rest: &'input str,
    length: usize,
}

impl<'input> Cursor<'input> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_ascii_start();
    }

    fn error(&self) -> Error {
        Error::DdlSyntax(self.length - self.rest.len())
    }

    fn token(&mut self) -> &'input str {
        self.skip();
        let end = self
            .rest
            .find(|ch: char| ch.is_ascii_whitespace() || ch == ';')
            .unwrap_or(self.rest.len());
        let (token, rest) = self.rest.split_at(end);
        self.rest = rest;
        token
    }

    fn keyword(&mut self, expected: &str) -> Result<(), Error> {
        self.skip();
        let error = self.error();
        self.token()
            .eq_ignore_ascii_case(expected)
            .then_some(())
            .ok_or(error)
    }

    fn name(&mut self) -> Result<&'input str, Error> {
        self.skip();
        let error = self.error();
        let name = self.token();
        valid_name(name).then_some(name).ok_or(error)
    }

    fn body(&mut self) -> Result<&'input str, Error> {
        self.skip();
        let after = self.rest.strip_prefix('$').ok_or_else(|| self.error())?;
        let (tag, content) = after.split_once('$').ok_or_else(|| self.error())?;
        if !tag.is_empty() && !valid_name(tag) {
            return Err(self.error());
        }
        let delimiter = &self.rest[..tag.len() + 2];
        let (definition, tail) = content.split_once(delimiter).ok_or_else(|| self.error())?;
        self.rest = tail;
        Ok(definition)
    }
}

fn parse(input: &str) -> Result<Statement<'_>, Error> {
    let mut cursor = Cursor {
        rest: input.trim_ascii_start(),
        length: input.len(),
    };
    let start = cursor.error();
    let first = cursor.token();
    let statement = if first.eq_ignore_ascii_case("CREATE") {
        cursor.skip();
        let replace = cursor
            .rest
            .get(..2)
            .is_some_and(|word| word.eq_ignore_ascii_case("OR"));
        if replace {
            cursor.keyword("OR")?;
            cursor.keyword("REPLACE")?;
        }
        cursor.keyword("VIEW")?;
        let name = cursor.name()?;
        for word in ["WITH", "METRICS", "LANGUAGE", "YAML", "AS"] {
            cursor.keyword(word)?;
        }
        Statement::Create {
            name,
            replace,
            definition: cursor.body()?,
        }
    } else if first.eq_ignore_ascii_case("SHOW") {
        cursor.keyword("CREATE")?;
        cursor.keyword("VIEW")?;
        Statement::Show(cursor.name()?)
    } else if first.eq_ignore_ascii_case("DROP") {
        cursor.keyword("VIEW")?;
        Statement::Drop(cursor.name()?)
    } else {
        return Err(start);
    };
    cursor.skip();
    if let Some(rest) = cursor.rest.strip_prefix(';') {
        cursor.rest = rest.trim_ascii_start();
    }
    if !cursor.rest.is_empty() {
        return Err(cursor.error());
    }
    Ok(statement)
}

fn render(name: &str, definition: &str) -> String {
    let tags: BTreeSet<_> = definition.split('$').collect();
    let mut index = 0;
    while tags.contains(format!("m{index}").as_str()) {
        index += 1;
    }
    format!("CREATE VIEW {name} WITH METRICS LANGUAGE YAML AS $m{index}${definition}$m{index}$;")
}

fn number<'de, Data: Deserializer<'de>>(data: Data) -> Result<Option<i64>, Data::Error> {
    i64::deserialize(data).map(Some)
}

fn array<'de, Data: Deserializer<'de>, Item: Deserialize<'de>>(
    data: Data,
) -> Result<Option<Vec<Item>>, Data::Error> {
    objects(data).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    statement: String,
    #[serde(default, deserialize_with = "number")]
    expected_head: Option<i64>,
    #[serde(default, deserialize_with = "number")]
    revision: Option<i64>,
    #[serde(default, deserialize_with = "array")]
    sources: Option<Vec<Reference>>,
    #[serde(default, deserialize_with = "array")]
    queries: Option<Vec<Query>>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum DdlResult {
    Written(Box<Revision>),
    Definition(Value),
    Retired {
        name: String,
        revision: i64,
        retired: bool,
    },
}

impl Session {
    pub async fn ddl(&self, key: Option<&str>, bytes: &[u8]) -> Result<DdlResult, Error> {
        if !self.directory.lifecycle {
            return Err(Error::NotFound);
        }
        let input: Request = parse_request(bytes)?;
        let statement = parse(&input.statement)?;
        match (
            statement,
            input.expected_head,
            input.revision,
            input.sources,
            input.queries,
        ) {
            (
                Statement::Create {
                    name,
                    replace,
                    definition,
                },
                Some(head),
                None,
                Some(sources),
                Some(queries),
            ) => {
                let draft = Draft {
                    name: name.into(),
                    definition: definition.into(),
                    expected_head: head,
                    sources,
                    queries,
                };
                let revision = self
                    .write_with(replace.then_some(name), key.ok_or(Error::Invalid)?, || {
                        draft.validate()
                    })
                    .await?;
                Ok(DdlResult::Written(Box::new(revision)))
            }
            (Statement::Show(name), None, Some(revision), None, None) => {
                let (snapshot, retired) = self.definition_at(name, revision).await?;
                let queries: Vec<_> = snapshot
                    .queries
                    .iter()
                    .map(|query| json!({"name":query.name,"sql":query.sql}))
                    .collect();
                Ok(DdlResult::Definition(json!({
                    "revision":revision,"statement":render(name,&snapshot.metric_view.definition),
                    "sources":snapshot.sources,"queries":queries,"retired":retired
                })))
            }
            (Statement::Drop(name), Some(head), None, None, None) => {
                self.retire(name, head, key.ok_or(Error::Invalid)?).await?;
                Ok(DdlResult::Retired {
                    name: name.into(),
                    revision: head,
                    retired: true,
                })
            }
            _ => Err(Error::Invalid),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddl_syntax() -> Result<(), Error> {
        for body in [
            "\n# 中文; $$\r\nsource: sales\n",
            "end$",
            "a$m0$b$m1",
            "$m0",
        ] {
            let text = render("sales", body);
            assert_eq!(
                parse(&text)?,
                Statement::Create {
                    name: "sales",
                    replace: false,
                    definition: body
                }
            );
        }
        assert_eq!(
            parse("  cReAte OR REPLACE view abc WITH METRICS LANGUAGE YAML AS $$x;y$$; \n")?,
            Statement::Create {
                name: "abc",
                replace: true,
                definition: "x;y"
            }
        );
        for invalid in [
            "DROP TABLE sales",
            "DROP VIEW sales CASCADE",
            "DROP VIEW sales; DROP VIEW b",
            "SHOW CREATE VIEW other.sales",
            "CREATE VIEW a AS SELECT 1",
            "CREATE VIEW a WITH METRICS LANGUAGE YAML AS $x$abc$$",
            "CREATE VIEW a WITH METRICS LANGUAGE YAML AS $$x$$;SELECT 1",
            "CREATE VIEW a WITH METRICS LANGUAGE YAML AS $1$x$1$",
            "CREATE VIEW a WITH METRICS LANGUAGE YAML AS $tag$body$tag$;;",
        ] {
            assert!(
                matches!(parse(invalid), Err(Error::DdlSyntax(_))),
                "{invalid}"
            );
        }
        assert_eq!(parse("DROP TABLE secret"), Err(Error::DdlSyntax(5)));
        Ok(())
    }
}
