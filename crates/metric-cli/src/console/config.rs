use std::{
    env,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use metric_client::{Client, console::Console};
use serde::Deserialize;

const ADDRESS: &str = "METRIC_CATALOG_ADDR";
const TOKEN: &str = "METRIC_CATALOG_TOKEN";
const CERT: &str = "METRIC_CLIENT_CERT_FILE";
const KEY: &str = "METRIC_CLIENT_KEY_FILE";
const CA: &str = "METRIC_SERVER_CA_FILE";
const CONFIG: &str = "~/.config/metric/client.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    address: String,
    token_file: PathBuf,
    client_cert_file: Option<PathBuf>,
    client_key_file: Option<PathBuf>,
    server_ca_file: Option<PathBuf>,
}

fn read(path: &Path) -> Option<Vec<u8>> {
    if !path.is_absolute() || !path.is_file() {
        return None;
    }
    let mut content = Vec::new();
    File::open(path)
        .ok()?
        .take(16385)
        .read_to_end(&mut content)
        .ok()?;
    (content.len() <= 16384).then_some(content)
}

fn from_file() -> Option<(String, Console)> {
    let path = PathBuf::from(env::var_os("HOME")?).join(".config/metric/client.json");
    let raw = read(&path)?;
    if !raw.trim_ascii_start().starts_with(b"{") {
        return None;
    }
    let settings: Settings = serde_json::from_slice(&raw).ok()?;
    let token = String::from_utf8(read(&settings.token_file)?).ok()?;
    let token = token
        .strip_suffix("\r\n")
        .or_else(|| token.strip_suffix('\n'))
        .unwrap_or(&token);
    if !valid(token) {
        return None;
    }
    let address = settings.address;
    let client = match (
        settings.client_cert_file,
        settings.client_key_file,
        settings.server_ca_file,
    ) {
        (None, None, None) => Client::new(address.parse().ok()?),
        (Some(cert), Some(key), Some(ca))
            if cert.is_absolute() && key.is_absolute() && ca.is_absolute() =>
        {
            Client::https(&address, &cert, &key, &ca)
        }
        _ => return None,
    }
    .ok()?;
    Some((address, Console::new(client, token.to_owned())))
}

fn valid(token: &str) -> bool {
    (32..=128).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub fn connect() -> Result<(String, Console), String> {
    if [ADDRESS, TOKEN, CERT, KEY, CA]
        .iter()
        .all(|name| env::var_os(name).is_none())
    {
        return from_file().ok_or_else(|| format!("请检查 {CONFIG} 或设置 {ADDRESS} 和 {TOKEN}"));
    }
    let mut required = vec![ADDRESS, TOKEN];
    if env::var(ADDRESS).is_ok_and(|value| value.starts_with("https://"))
        || [CERT, KEY, CA]
            .iter()
            .any(|name| env::var_os(name).is_some())
    {
        required.extend([CERT, KEY, CA]);
    }
    required.retain(|name| !env::var(name).is_ok_and(|value| !value.is_empty()));
    if !required.is_empty() {
        return Err(format!("缺少 {}", required.join("、")));
    }
    let token = env::var(TOKEN).map_err(|_| TOKEN)?;
    if !valid(&token) {
        return Err(format!("请检查 {TOKEN}"));
    }
    let client = crate::client().map_err(|_| format!("请检查 {ADDRESS} 和 TLS 配置"))?;
    Ok((
        env::var(ADDRESS).map_err(|_| ADDRESS)?,
        Console::new(client, token),
    ))
}
