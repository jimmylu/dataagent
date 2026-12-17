//! 部署配置：把 `METRIC_PROVIDERS_CONFIG` 的 JSON 组装成可登记的实例与适配器。
//! 凭据与信任根按别名由调用方读取；错误不带配置内容。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use metric_catalog::provider::{CatalogProvider, IdentityMode, ProviderInstance, canonical};
use metric_db_host::Resolver;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::gravitino::{GravitinoProvider, MAX_CATALOGS, name};
use crate::transport::{Credential, Endpoint, Invalid, Transport};

const MAX_CONFIG_BYTES: usize = 256 << 10;
const MAX_ROOT_BYTES: usize = 1 << 20;
const KIND: &str = "gravitino";

/// 一份配置至多登记的实例数。
pub const MAX_INSTANCES: usize = 16;

/// 按环境变量名读取秘密。凭据的读取方负责 `NAME` 与 `NAME_FILE` 两种给法。
pub struct Sources<'a> {
    pub credential: &'a (dyn Fn(&str) -> Option<String> + Sync),
    pub root: &'a (dyn Fn(&str) -> Option<Vec<u8>> + Sync),
}

/// 一个待登记的实例。`generation` 是登记时的预期代次。
pub struct Registration {
    pub workspace: String,
    pub instance: ProviderInstance,
    pub generation: i64,
    pub provider: Arc<dyn CatalogProvider>,
}

/// 凭据别名对应的环境变量名。
pub fn credential_variable(alias: &str) -> String {
    format!("METRIC_PROVIDER_CREDENTIAL_{}", variable(alias))
}

/// 信任根别名对应的环境变量名，其值是 PEM 文件路径。
pub fn root_variable(alias: &str) -> String {
    format!("METRIC_PROVIDER_ROOT_{}_FILE", variable(alias))
}

fn variable(alias: &str) -> String {
    alias.to_ascii_uppercase().replace('-', "_")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    providers: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    workspace: String,
    endpoint: String,
    metalake: String,
    generation: i64,
    instance: ProviderInstance,
}

/// 别名到环境变量名的转换不得把两个不同的别名并到一起。
fn claim(
    claimed: &mut BTreeMap<String, String>,
    variable: String,
    alias: &str,
) -> Result<(), Invalid> {
    match claimed.get(&variable) {
        Some(owner) if owner != alias => Err(Invalid),
        Some(_) => Ok(()),
        None => {
            claimed.insert(variable, alias.to_owned());
            Ok(())
        }
    }
}

/// 解析配置并为每个实例构造适配器。地址在这里解析一次并固定。
pub async fn load(
    config: &str,
    resolver: &mut Resolver,
    sources: &Sources<'_>,
) -> Result<Vec<Registration>, Invalid> {
    if config.len() > MAX_CONFIG_BYTES {
        return Err(Invalid);
    }
    let document: Document = serde_json::from_str(config).map_err(|_| Invalid)?;
    if document.providers.len() > MAX_INSTANCES {
        return Err(Invalid);
    }
    let mut identities = BTreeSet::new();
    let mut claimed = BTreeMap::new();
    for entry in &document.providers {
        let instance = &entry.instance;
        if !identities.insert((entry.workspace.as_str(), instance.id.as_str())) {
            return Err(Invalid);
        }
        claim(
            &mut claimed,
            credential_variable(&instance.credential_ref),
            &instance.credential_ref,
        )?;
        for alias in &instance.tls_roots {
            claim(&mut claimed, root_variable(alias), alias)?;
        }
    }
    let mut registrations = Vec::with_capacity(document.providers.len());
    for entry in document.providers {
        let mut instance = entry.instance.validated().map_err(|_| Invalid)?;
        let catalogs: BTreeSet<&str> = instance
            .scope
            .iter()
            .filter_map(|root| root.first().map(String::as_str))
            .collect();
        let shaped = instance
            .scope
            .iter()
            .all(|root| root.len() <= 2 && root.iter().all(|part| name(part)));
        if !metric_catalog::valid_name(&entry.workspace)
            || entry.generation < 0
            || instance.kind != KIND
            || instance.identity_mode != IdentityMode::Name
            || instance.binding.is_some()
            || !shaped
            || catalogs.len() > MAX_CATALOGS
        {
            return Err(Invalid);
        }
        let endpoint = Endpoint::parse(&entry.endpoint, &instance.allowed_hosts)?;
        let credential = (sources.credential)(&credential_variable(&instance.credential_ref))
            .ok_or(Invalid)
            .and_then(|text| Credential::parse(&text))?;
        let mut roots = Vec::with_capacity(instance.tls_roots.len());
        for alias in &instance.tls_roots {
            let pem = (sources.root)(&root_variable(alias)).ok_or(Invalid)?;
            if pem.len() > MAX_ROOT_BYTES {
                return Err(Invalid);
            }
            roots.push(pem);
        }
        let address = endpoint.resolve(resolver).await?;
        let transport = Transport::new(&endpoint, address, credential, &roots)?;
        let provider = GravitinoProvider::new(transport, &entry.metalake)?;
        let bound = canonical(&json!([KIND, endpoint.canonical(), entry.metalake]));
        instance.binding = Some(
            Sha256::digest(bound)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        );
        registrations.push(Registration {
            workspace: entry.workspace,
            instance,
            generation: entry.generation,
            provider: Arc::new(provider),
        });
    }
    Ok(registrations)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const ROOT: &[u8] = include_bytes!("../tests/fixtures/test-root.pem");

    fn base() -> Value {
        json!({"providers":[{
            "workspace":"shop",
            "endpoint":"http://127.0.0.1:8090",
            "metalake":"lake",
            "generation":0,
            "instance":{"id":"lake","kind":"gravitino","scope":[["doris_lab","sales"]],
                "identity_mode":"name","credential_ref":"lake-reader",
                "tls_roots":["corp-ca"],"allowed_hosts":["127.0.0.1"]}
        }]})
    }

    fn credential(name: &str) -> Option<String> {
        match name {
            "METRIC_PROVIDER_CREDENTIAL_LAKE_READER" => Some("Basic cmVhZGVyOng=".to_owned()),
            "METRIC_PROVIDER_CREDENTIAL_OTHER" => Some("Bearer abc".to_owned()),
            "METRIC_PROVIDER_CREDENTIAL_DIGEST" => Some("Digest abc".to_owned()),
            _ => None,
        }
    }

    fn root(name: &str) -> Option<Vec<u8>> {
        match name {
            "METRIC_PROVIDER_ROOT_CORP_CA_FILE" | "METRIC_PROVIDER_ROOT_SECOND_FILE" => {
                Some(ROOT.to_vec())
            }
            "METRIC_PROVIDER_ROOT_GARBAGE_FILE" => Some(b"not a certificate".to_vec()),
            "METRIC_PROVIDER_ROOT_HUGE_FILE" => {
                let mut pem = ROOT.to_vec();
                pem.resize((1 << 20) + 1, b'\n');
                Some(pem)
            }
            _ => None,
        }
    }

    async fn loaded(config: &Value, resolver: &mut Resolver) -> Result<Vec<Registration>, Invalid> {
        let sources = Sources {
            credential: &credential,
            root: &root,
        };
        load(&config.to_string(), resolver, &sources).await
    }

    async fn accepted(config: &Value) -> bool {
        loaded(config, &mut Resolver::default()).await.is_ok()
    }

    fn digest(registrations: &[Registration]) -> Result<[u8; 32], Invalid> {
        registrations
            .first()
            .ok_or(Invalid)?
            .instance
            .digest()
            .map_err(|_| Invalid)
    }

    #[tokio::test]
    async fn provider_config() -> Result<(), Invalid> {
        // 基准配置：一个实例，端点与 Metalake 的摘要写入 `binding`。
        let registrations = loaded(&base(), &mut Resolver::default()).await?;
        assert_eq!(registrations.len(), 1);
        let first = &registrations[0];
        assert_eq!(
            (
                first.workspace.as_str(),
                first.generation,
                first.instance.id.as_str()
            ),
            ("shop", 0, "lake")
        );
        let binding = first.instance.binding.clone().unwrap_or_default();
        assert_eq!(binding.len(), 64);
        assert!(binding.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(
            credential_variable("lake-reader"),
            "METRIC_PROVIDER_CREDENTIAL_LAKE_READER"
        );
        assert_eq!(
            root_variable("corp-ca"),
            "METRIC_PROVIDER_ROOT_CORP_CA_FILE"
        );
        let empty = loaded(&json!({"providers":[]}), &mut Resolver::default()).await?;
        assert!(empty.is_empty());

        // 拒绝表：每行在基准上改一处。
        type Change = fn(&mut Value);
        let rejected: Vec<(&str, Change)> = vec![
            ("顶层未知字段", |config| config["extra"] = json!(1)),
            ("条目未知字段", |config| {
                config["providers"][0]["proxy"] = json!("http://127.0.0.1:1");
            }),
            ("实例未知字段", |config| {
                config["providers"][0]["instance"]["extra"] = json!(1);
            }),
            ("providers 不是数组", |config| {
                config["providers"] = json!({})
            }),
            ("缺 providers", |config| *config = json!({})),
            ("kind 不是 gravitino", |config| {
                config["providers"][0]["instance"]["kind"] = json!("unity");
            }),
            ("identity_mode 不是 name", |config| {
                config["providers"][0]["instance"]["identity_mode"] = json!("stable_id");
            }),
            ("自带 binding", |config| {
                config["providers"][0]["instance"]["binding"] = json!("0".repeat(64));
            }),
            ("实例过多", |config| {
                let entry = config["providers"][0].clone();
                config["providers"] = (0..=MAX_INSTANCES)
                    .map(|index| {
                        let mut entry = entry.clone();
                        entry["instance"]["id"] = json!(format!("lake{index}"));
                        entry
                    })
                    .collect();
            }),
            ("同一工作区重复 id", |config| {
                let entry = config["providers"][0].clone();
                config["providers"] = json!([entry, entry]);
            }),
            ("目录过多", |config| {
                config["providers"][0]["instance"]["scope"] =
                    (0..17).map(|index| json!([format!("c{index}")])).collect();
            }),
            ("范围根过深", |config| {
                config["providers"][0]["instance"]["scope"] = json!([["doris_lab", "sales", "t"]]);
            }),
            ("范围根含点段", |config| {
                config["providers"][0]["instance"]["scope"] = json!([["doris_lab", ".."]]);
            }),
            ("凭据别名转换冲突", |config| {
                let mut entry = config["providers"][0].clone();
                entry["instance"]["id"] = json!("second");
                entry["instance"]["credential_ref"] = json!("lake_reader");
                config["providers"] = json!([config["providers"][0], entry]);
            }),
            ("信任根别名转换冲突", |config| {
                config["providers"][0]["instance"]["tls_roots"] = json!(["corp-ca", "corp_ca"]);
            }),
            ("缺凭据", |config| {
                config["providers"][0]["instance"]["credential_ref"] = json!("absent");
            }),
            ("凭据方案不受支持", |config| {
                config["providers"][0]["instance"]["credential_ref"] = json!("digest");
            }),
            ("缺信任根", |config| {
                config["providers"][0]["instance"]["tls_roots"] = json!(["corp-ca", "absent"]);
            }),
            ("没有信任根别名", |config| {
                config["providers"][0]["instance"]["tls_roots"] = json!([]);
            }),
            ("信任根不是证书", |config| {
                config["providers"][0]["instance"]["tls_roots"] = json!(["garbage"]);
            }),
            ("信任根过大", |config| {
                config["providers"][0]["instance"]["tls_roots"] = json!(["huge"]);
            }),
            ("端点主机不在白名单", |config| {
                config["providers"][0]["instance"]["allowed_hosts"] = json!(["gravitino.internal"]);
            }),
            ("端点带查询串", |config| {
                config["providers"][0]["endpoint"] = json!("http://127.0.0.1:8090/?x=1");
            }),
            ("明文非回环", |config| {
                config["providers"][0]["endpoint"] = json!("http://10.0.0.5:8090");
                config["providers"][0]["instance"]["allowed_hosts"] = json!(["10.0.0.5"]);
            }),
            ("Metalake 为空", |config| {
                config["providers"][0]["metalake"] = json!("")
            }),
            ("Metalake 是点段", |config| {
                config["providers"][0]["metalake"] = json!("..")
            }),
            ("代次为负", |config| {
                config["providers"][0]["generation"] = json!(-1)
            }),
            ("缺代次", |config| {
                if let Some(entry) = config["providers"][0].as_object_mut() {
                    entry.remove("generation");
                }
            }),
            ("工作区名非法", |config| {
                config["providers"][0]["workspace"] = json!("Shop")
            }),
            ("页大小越界", |config| {
                config["providers"][0]["instance"]["page_size"] = json!(0);
            }),
        ];
        for (label, change) in rejected {
            let mut config = base();
            change(&mut config);
            assert!(!accepted(&config).await, "{label}");
        }
        let sources = Sources {
            credential: &credential,
            root: &root,
        };
        for text in ["", "not json", "[]", &format!("{}{}", base(), " x")] {
            assert!(
                load(text, &mut Resolver::default(), &sources)
                    .await
                    .is_err(),
                "{text}"
            );
        }
        let padded = format!("{}{}", base(), " ".repeat(256 << 10));
        assert!(
            load(&padded, &mut Resolver::default(), &sources)
                .await
                .is_err()
        );

        // 不同工作区可以用同一个 id；一个实例可以给多个信任根。
        let mut config = base();
        let mut entry = config["providers"][0].clone();
        entry["workspace"] = json!("other");
        entry["instance"]["credential_ref"] = json!("other");
        entry["instance"]["tls_roots"] = json!(["corp-ca", "second"]);
        entry["instance"]["scope"] = json!([["doris_lab"], ["second_catalog", "s"]]);
        config["providers"] = json!([config["providers"][0], entry]);
        assert_eq!(loaded(&config, &mut Resolver::default()).await?.len(), 2);

        // 摘要：端点或 Metalake 变化即变；凭据内容不进入摘要；未绑定的实例不含该字段。
        let original = digest(&registrations)?;
        let mut moved = base();
        moved["providers"][0]["endpoint"] = json!("http://127.0.0.1:8091");
        let mut renamed = base();
        renamed["providers"][0]["metalake"] = json!("lake2");
        let mut based = base();
        based["providers"][0]["endpoint"] = json!("http://127.0.0.1:8090/api-root");
        let mut slashed = base();
        slashed["providers"][0]["endpoint"] = json!("http://127.0.0.1:8090/");
        let mut seen = vec![original];
        for config in [&moved, &renamed, &based] {
            let changed = digest(&loaded(config, &mut Resolver::default()).await?)?;
            assert!(!seen.contains(&changed));
            seen.push(changed);
        }
        assert_eq!(
            digest(&loaded(&slashed, &mut Resolver::default()).await?)?,
            original,
            "等价的端点写法摘要相同"
        );
        let rotated = |name: &str| credential(name).map(|_| "Bearer rotated".to_owned());
        let again = load(
            &base().to_string(),
            &mut Resolver::default(),
            &Sources {
                credential: &rotated,
                root: &root,
            },
        )
        .await?;
        assert_eq!(digest(&again)?, original);
        let plain = ProviderInstance::parse(&base()["providers"][0]["instance"].to_string())
            .map_err(|_| Invalid)?;
        assert_eq!(plain.binding, None);
        assert!(
            !serde_json::to_string(&plain)
                .map_err(|_| Invalid)?
                .contains("binding")
        );
        assert_ne!(plain.digest().map_err(|_| Invalid)?, original);
        let mut bound = base()["providers"][0]["instance"].clone();
        for (binding, valid) in [
            (binding.clone(), true),
            ("A".repeat(64), false),
            ("0".repeat(63), false),
            (String::new(), false),
        ] {
            bound["binding"] = json!(binding);
            assert_eq!(ProviderInstance::parse(&bound.to_string()).is_ok(), valid);
        }

        // 地址策略：默认只接受回环字面量，私网策略接受私网地址与解析到私网的名称。
        let mut private = base();
        private["providers"][0]["endpoint"] = json!("https://10.0.0.5:8433");
        private["providers"][0]["instance"]["allowed_hosts"] = json!(["10.0.0.5"]);
        let mut named = base();
        named["providers"][0]["endpoint"] = json!("https://localhost:8433");
        named["providers"][0]["instance"]["allowed_hosts"] = json!(["localhost"]);
        let mut public = base();
        public["providers"][0]["endpoint"] = json!("https://203.0.113.5:8433");
        public["providers"][0]["instance"]["allowed_hosts"] = json!(["203.0.113.5"]);
        for config in [&private, &named] {
            assert!(loaded(config, &mut Resolver::default()).await.is_err());
            assert!(loaded(config, &mut Resolver::private()).await.is_ok());
        }
        assert!(loaded(&public, &mut Resolver::private()).await.is_err());
        Ok(())
    }
}
