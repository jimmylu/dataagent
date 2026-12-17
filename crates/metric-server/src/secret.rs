use std::{env, fs, io::Read, path::Path};

const INVALID: &str = "数据库凭据配置无效";

fn file(path: &Path, limit: u64) -> Result<String, &'static str> {
    if !fs::metadata(path).is_ok_and(|metadata| metadata.is_file() && metadata.len() <= limit) {
        return Err(INVALID);
    }
    let mut value = String::new();
    fs::File::open(path)
        .map_err(|_| INVALID)?
        .take(limit + 1)
        .read_to_string(&mut value)
        .map_err(|_| INVALID)?;
    if value.is_empty() || value.len() > limit as usize || value.contains('\0') {
        return Err(INVALID);
    }
    Ok(value)
}

/// 读取一个大小受限的非空文本文件，供信任根等非口令材料使用。
pub fn text(path: &Path, limit: u64) -> Option<String> {
    file(path, limit).ok()
}

pub fn config(name: &str) -> Result<String, &'static str> {
    const INVALID_CONFIG: &str = "目录配置无效";
    match (env::var_os(name), env::var_os(format!("{name}_FILE"))) {
        (Some(value), None) => value.into_string().map_err(|_| INVALID_CONFIG),
        (None, Some(path)) => file(path.as_ref(), 1024 * 1024).map_err(|_| INVALID_CONFIG),
        (None, None) => Err("缺少目录配置"),
        _ => Err(INVALID_CONFIG),
    }
}

pub fn read(name: &str) -> Result<String, &'static str> {
    let secret = match (env::var_os(name), env::var_os(format!("{name}_FILE"))) {
        (Some(value), None) => value.into_string().map_err(|_| INVALID)?,
        (None, Some(path)) => {
            let mut value = file(path.as_ref(), 4096)?;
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
