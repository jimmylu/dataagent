use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;

pub fn metric() -> Command {
    let mut command = Command::new(
        std::env::var_os("METRIC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_metric").into()),
    );
    command
        .env_remove("METRIC_CLIENT_CERT_FILE")
        .env_remove("METRIC_CLIENT_KEY_FILE")
        .env_remove("METRIC_SERVER_CA_FILE");
    command
}

pub fn server_command() -> Command {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    let mut command = Command::new(BINARY.get_or_init(|| {
        if let Some(binary) = std::env::var_os("METRIC_TEST_SERVER_BIN") {
            return binary.into();
        }
        let output = Command::new(env!("CARGO"))
            .args([
                "build",
                "--workspace",
                "--bins",
                "--locked",
                "--message-format=json-render-diagnostics",
            ])
            .stderr(Stdio::inherit())
            .output()
            .unwrap_or_else(|error| panic!("cargo build: {error}"));
        assert!(output.status.success());
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .find_map(|item| {
                if item["target"]["name"] == "metric-server" {
                    item["executable"].as_str().map(PathBuf::from)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("missing metric-server"))
    }));
    command
        .env_remove("METRIC_SERVER_CERT_FILE")
        .env_remove("METRIC_SERVER_KEY_FILE")
        .env_remove("METRIC_CLIENT_CA_FILE")
        .env_remove("METRIC_CATALOG_CONFIG_FILE")
        .env_remove("METRIC_MANAGED_CONFIG_FILE")
        .env_remove("METRIC_PROVIDERS_CONFIG")
        .env_remove("METRIC_PROVIDERS_CONFIG_FILE")
        .env_remove("METRIC_CATALOG_PASSWORD_FILE")
        .env_remove("METRIC_DORIS_PASSWORD_FILE");
    command
}

pub struct Server(pub Child, pub String);

impl Server {
    pub fn start(command: &mut Command) -> Result<Self, Box<dyn std::error::Error>> {
        let child = command
            .args(["--bind", "127.0.0.1:0"])
            .stderr(Stdio::piped())
            .spawn()?;
        let mut server = Server(child, String::new());
        let mut line = String::new();
        BufReader::new(server.0.stderr.take().ok_or("stderr")?).read_line(&mut line)?;
        server.1 = line
            .trim()
            .strip_prefix("metric listening on ")
            .ok_or_else(|| format!("server failed: {line}"))?
            .to_owned();
        Ok(server)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
