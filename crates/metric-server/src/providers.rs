//! 外部目录实例的部署装载（060）：读取配置与秘密，在目录交给受管面之前登记。
//! 任何一步失败都不启动；错误文本不带配置、别名或远端内容。

use std::{env, time::Duration};

use metric_catalog::Directory;
use metric_db_host::Resolver;
use metric_providers::config::{self, Sources};

use crate::secret;

const NAME: &str = "METRIC_PROVIDERS_CONFIG";
const INVALID: &str = "外部目录配置无效";
const MAX_ROOT_BYTES: u64 = 1 << 20;

/// 部署是否给出了外部目录配置（直接给值或给文件）。
pub fn configured() -> bool {
    env::var_os(NAME).is_some() || env::var_os(format!("{NAME}_FILE")).is_some()
}

/// 外部同步依赖受管面的目录格式；只开目录而给出配置属于部署错误。
pub const NEEDS_MANAGED: &str = "METRIC_PROVIDERS_CONFIG 需要同时启用 --enable-managed";

pub async fn register(directory: &Directory, resolver: &mut Resolver) -> Result<(), &'static str> {
    if !configured() {
        return Ok(());
    }
    let text = secret::config(NAME).map_err(|_| INVALID)?;
    let sources = Sources {
        credential: &|name| secret::read(name).ok(),
        root: &|name| {
            let path = env::var_os(name)?;
            secret::text(path.as_ref(), MAX_ROOT_BYTES).map(String::into_bytes)
        },
    };
    let found = config::load(&text, resolver, &sources)
        .await
        .map_err(|_| INVALID)?;
    for item in found {
        let enrolled = directory.register_provider(
            &item.workspace,
            item.instance,
            item.generation,
            item.provider,
        );
        if !matches!(
            tokio::time::timeout(Duration::from_secs(10), enrolled).await,
            Ok(Ok(_))
        ) {
            return Err("外部目录实例登记失败");
        }
    }
    Ok(())
}
