use std::{env, fs, io::Read};

const INVALID: &str = "数据库凭据配置无效";
const MAX_BYTES: u64 = 4096;

pub fn read(name: &str) -> Result<String, &'static str> {
    let secret = match (env::var_os(name), env::var_os(format!("{name}_FILE"))) {
        (Some(value), None) => value.into_string().map_err(|_| INVALID)?,
        (None, Some(path)) => {
            if !fs::metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
                return Err(INVALID);
            }
            let mut value = String::new();
            fs::File::open(path)
                .map_err(|_| INVALID)?
                .take(MAX_BYTES + 1)
                .read_to_string(&mut value)
                .map_err(|_| INVALID)?;
            if value.len() > MAX_BYTES as usize {
                return Err(INVALID);
            }
            if value.ends_with('\n') {
                value.pop();
                if value.ends_with('\r') {
                    value.pop();
                }
            }
            if value.contains(['\r', '\n']) {
                return Err(INVALID);
            }
            value
        }
        _ => return Err(INVALID),
    };
    if secret.is_empty() || secret.contains('\0') {
        return Err(INVALID);
    }
    Ok(secret)
}
