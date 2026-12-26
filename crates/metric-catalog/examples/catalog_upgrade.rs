use std::env;
use std::process::ExitCode;

use metric_catalog::{Directory, Error, Upgrade};

async fn run() -> Result<Upgrade, Error> {
    let apply = match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [mode] if mode == "--check" => false,
        [mode] if mode == "--apply" => true,
        _ => return Err(Error::Invalid),
    };
    let config = env::var("METRIC_CATALOG_CONFIG").map_err(|_| Error::Invalid)?;
    let secret = env::var("METRIC_CATALOG_PASSWORD").map_err(|_| Error::Invalid)?;
    Directory::new(&config, &secret)?
        .upgrade_registry(apply)
        .await
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let result = match run().await {
        Ok(Upgrade::Checked) => "checked",
        Ok(Upgrade::Applied) => "upgraded",
        Ok(Upgrade::AlreadyApplied) => "already upgraded",
        Err(error) => {
            println!("rejected {error:?}");
            return ExitCode::FAILURE;
        }
    };
    println!("{result}");
    ExitCode::SUCCESS
}
