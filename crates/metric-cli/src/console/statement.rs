#[derive(Debug, PartialEq)]
pub enum Input {
    Empty,
    More,
    Single,
    Complete,
    Multiple,
}

pub fn scan(sql: &str) -> Input {
    scan_with_comments(sql, |_, _| {})
}

pub(super) fn without_comments(sql: &str) -> std::borrow::Cow<'_, str> {
    let mut cleaned = String::new();
    let mut last = 0;
    scan_with_comments(sql, |start, end| {
        cleaned.push_str(&sql[last..start]);
        cleaned.push(' ');
        last = end;
    });
    if last == 0 {
        return sql.into();
    }
    cleaned.push_str(&sql[last..]);
    cleaned.into()
}

fn scan_with_comments(sql: &str, mut comment: impl FnMut(usize, usize)) -> Input {
    let bytes = sql.as_bytes();
    let mut pos = 0;
    let mut state = Input::Empty;
    while pos < bytes.len() {
        let rest = &bytes[pos..];
        if rest[0].is_ascii_whitespace() {
            pos += 1;
            continue;
        }
        if rest.starts_with(b"--") {
            let start = pos;
            pos += rest
                .iter()
                .position(|byte| *byte == b'\n')
                .unwrap_or(rest.len());
            comment(start, pos);
            continue;
        }
        if rest.starts_with(b"/*") {
            let start = pos;
            let mut depth = 1;
            pos += 2;
            while pos < bytes.len() && depth > 0 {
                if bytes[pos..].starts_with(b"/*") {
                    depth += 1;
                    pos += 2;
                } else if bytes[pos..].starts_with(b"*/") {
                    depth -= 1;
                    pos += 2;
                } else {
                    pos += 1;
                }
            }
            if depth > 0 {
                return Input::More;
            }
            comment(start, pos);
            continue;
        }
        if state == Input::Complete {
            return Input::Multiple;
        }
        if rest[0] == b';' {
            if state == Input::Single {
                state = Input::Complete;
            }
            pos += 1;
            continue;
        }
        state = Input::Single;
        let quote = rest[0];
        pos += 1;
        if matches!(quote, b'\'' | b'"') {
            let escape = quote == b'\'' && pos >= 2 && matches!(bytes[pos - 2], b'e' | b'E');
            loop {
                let Some(&byte) = bytes.get(pos) else {
                    return Input::More;
                };
                pos += 1;
                if escape && byte == b'\\' {
                    pos += 1;
                } else if byte == quote {
                    if bytes.get(pos) != Some(&quote) {
                        break;
                    }
                    pos += 1;
                }
            }
        } else if quote == b'$' {
            let tag = rest[1..]
                .iter()
                .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
                .count();
            if rest.get(tag + 1) == Some(&b'$') {
                let delimiter = &rest[..tag + 2];
                let body = &rest[delimiter.len()..];
                let Some(end) = body
                    .windows(delimiter.len())
                    .position(|part| part == delimiter)
                else {
                    return Input::More;
                };
                pos += end + 2 * delimiter.len() - 1;
            }
        }
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundaries() {
        for sql in [
            "select 'a'';b';",
            "select \";\"; -- ;",
            "select $a$;$a$;",
            "select $$;$$;",
            "select /* /* ; */ */ a;",
        ] {
            assert_eq!(scan(sql), Input::Complete);
        }
        assert_eq!(scan("SELECT a; /* ; */ SELECT b;"), Input::Multiple);
        assert_eq!(scan("SELECT 'abc;"), Input::More);
        assert_eq!(scan("/* ; */ -- ;"), Input::Empty);
    }
}
