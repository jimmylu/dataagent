use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use metric_compiler::contract::{MAX_REQUEST_BYTES, Table};
use serde::Deserialize;
use sha2::{Digest, Sha256};

mod change;
mod snapshot;
mod store;

pub use change::Report;
use snapshot::{Draft, Snapshot};
pub use store::managed::{Deployment, Publication, Ticket};
pub use store::{ModelHead, Revision, VersionLineage};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    TooLarge,
    Model,
    Binding,
    Policy,
    Breaking,
    Review,
    Backend,
    Timeout,
    Unavailable,
}

pub fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= 63
        && matches!(bytes.next(), Some(b'a'..=b'z' | b'_'))
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    database: Database,
    sources: Vec<Source>,
    identities: Vec<Identity>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Database {
    port: u16,
    user: String,
    dbname: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    workspace: String,
    id: String,
    version: i64,
    table: Table,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    workspace: String,
    actor: String,
    token: String,
    write: bool,
    #[serde(default, deserialize_with = "metric_compiler::contract::object")]
    managed: Grants,
    sources: BTreeSet<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Grants {
    publish: bool,
    rollback: bool,
    execute: bool,
    historical: bool,
}

struct Principal {
    workspace: String,
    actor: String,
    write: bool,
    managed: Grants,
    sources: BTreeSet<String>,
}

pub struct Directory {
    database: tokio_postgres::Config,
    identities: BTreeMap<[u8; 32], Arc<Principal>>,
    planners: Arc<tokio::sync::Semaphore>,
    sources: BTreeMap<(String, String, i64), Table>,
}

impl Directory {
    pub fn new(config: &str, password: &str) -> Result<Self, Error> {
        let config: Config = serde_json::from_str(config).map_err(|_| Error::Invalid)?;
        let database = config.database;
        if database.port == 0
            || !valid_name(&database.user)
            || !valid_name(&database.dbname)
            || password.is_empty()
            || config.identities.is_empty()
        {
            return Err(Error::Invalid);
        }
        let mut connection = tokio_postgres::Config::new();
        connection
            .host("127.0.0.1")
            .port(database.port)
            .user(database.user)
            .password(password)
            .dbname(database.dbname)
            .connect_timeout(Duration::from_secs(3))
            .options("-c statement_timeout=5000 -c lock_timeout=2000 -c search_path=pg_catalog -c timezone=UTC -c datestyle=ISO");
        let mut sources = BTreeMap::new();
        for source in config.sources {
            if !valid_name(&source.workspace)
                || !valid_name(&source.id)
                || source.version < 1
                || sources
                    .insert((source.workspace, source.id, source.version), source.table)
                    .is_some()
            {
                return Err(Error::Invalid);
            }
        }
        let mut identities = BTreeMap::new();
        let mut actors = BTreeSet::new();
        for identity in config.identities {
            if !valid_name(&identity.workspace)
                || !valid_name(&identity.actor)
                || !actors.insert((identity.workspace.clone(), identity.actor.clone()))
                || !identity.sources.iter().all(|id| valid_name(id))
                || !(32..=128).contains(&identity.token.len())
                || !identity
                    .token
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric())
            {
                return Err(Error::Invalid);
            }
            let digest = Sha256::digest(identity.token).into();
            let principal = Principal {
                workspace: identity.workspace,
                actor: identity.actor,
                write: identity.write,
                managed: identity.managed,
                sources: identity.sources,
            };
            if identities.insert(digest, Arc::new(principal)).is_some() {
                return Err(Error::Invalid);
            }
        }
        Ok(Self {
            database: connection,
            identities,
            sources,
            planners: Arc::new(tokio::sync::Semaphore::new(4)),
        })
    }

    fn authenticate(&self, token: &str) -> Result<&Arc<Principal>, Error> {
        let digest: [u8; 32] = Sha256::digest(token).into();
        self.identities.get(&digest).ok_or(Error::Unauthorized)
    }

    pub fn session(self: &Arc<Self>, token: &str) -> Result<Session, Error> {
        let identity = self.authenticate(token)?;
        Ok(Session {
            directory: Arc::clone(self),
            principal: Arc::clone(identity),
        })
    }
}

pub struct Session {
    directory: Arc<Directory>,
    principal: Arc<Principal>,
}
