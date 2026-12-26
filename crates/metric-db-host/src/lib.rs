use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidHost,
    Forbidden,
    LookupFailed,
    Timeout,
    Ambiguous,
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::InvalidHost => "invalid database host",
            Self::Forbidden => "database address not permitted",
            Self::LookupFailed => "database IPv4 lookup failed",
            Self::Timeout => "database lookup timed out",
            Self::Ambiguous => "multiple database IPv4 addresses",
        })
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address(Ipv4Addr);

impl Address {
    pub const LOCAL: Self = Self(Ipv4Addr::LOCALHOST);

    pub fn ip(self) -> Ipv4Addr {
        self.0
    }
}

#[derive(Deserialize, Serialize)]
#[serde(try_from = "String")]
pub struct Host(String);

impl Default for Host {
    fn default() -> Self {
        Self(Ipv4Addr::LOCALHOST.to_string())
    }
}

impl Host {
    pub fn is_default(&self) -> bool {
        self.0 == "127.0.0.1"
    }

    pub fn loopback(&self) -> Option<Address> {
        self.0
            .parse()
            .ok()
            .filter(Ipv4Addr::is_loopback)
            .map(Address)
    }
}

impl TryFrom<String> for Host {
    type Error = Error;

    fn try_from(mut name: String) -> Result<Self, Self::Error> {
        if let Ok(ip) = name.parse::<Ipv4Addr>() {
            unique([ip])?;
            return Ok(Self(name));
        }
        name.make_ascii_lowercase();
        let valid = |label: &str| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        };
        let numeric = |label: &str| {
            label.bytes().all(|byte| byte.is_ascii_digit())
                || label
                    .strip_prefix("0x")
                    .is_some_and(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        };
        if name.len() > 253 || !name.split('.').all(valid) || name.split('.').all(numeric) {
            return Err(Error::InvalidHost);
        }
        Ok(Self(name))
    }
}

fn unique(addresses: impl IntoIterator<Item = Ipv4Addr>) -> Result<Address, Error> {
    let mut addresses = addresses.into_iter();
    let first = addresses.next().ok_or(Error::LookupFailed)?;
    if !(first.is_loopback() || first.is_private()) {
        return Err(Error::Forbidden);
    }
    if addresses.any(|ip| ip != first) {
        return Err(Error::Ambiguous);
    }
    Ok(Address(first))
}

#[derive(Default)]
pub struct Resolver {
    allow_private: bool,
    resolved: HashMap<String, Address>,
}

impl Resolver {
    pub fn private() -> Self {
        Self {
            allow_private: true,
            ..Self::default()
        }
    }

    pub async fn resolve(&mut self, host: &Host) -> Result<Address, Error> {
        if !self.allow_private {
            return host.loopback().ok_or(Error::Forbidden);
        }
        if let Ok(ip) = host.0.parse() {
            return unique([ip]);
        }
        if let Some(address) = self.resolved.get(&host.0) {
            return Ok(*address);
        }
        let lookup = tokio::net::lookup_host((host.0.as_str(), 0));
        let addresses = tokio::time::timeout(Duration::from_secs(3), lookup)
            .await
            .map_err(|_| Error::Timeout)?
            .map_err(|_| Error::LookupFailed)?;
        let address = unique(addresses.filter_map(|socket| match socket.ip() {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        }))?;
        self.resolved.insert(host.0.clone(), address);
        Ok(address)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn address_policy() -> Result<(), Error> {
        for raw in [
            "",
            " ",
            "one:9030",
            "postgres://host",
            "/tmp",
            "user@host",
            "127.1",
            "0127.0.0.1",
            "0x7f000001",
            "0x7f.1",
            "::1",
            "a..b",
            "db.",
            "-db",
            "db-",
            "DB\n",
            "0.0.0.0",
            "169.254.169.254",
            "172.32.0.1",
            "100.64.0.1",
            "203.0.113.1",
            "224.1.2.3",
        ] {
            assert!(Host::try_from(raw.to_owned()).is_err(), "{raw}");
        }
        let mut local = Resolver::default();
        let mut private = Resolver::private();
        assert_eq!(local.resolve(&Host::default()).await?, Address::LOCAL);
        for raw in ["10.0.1.1", "172.16.0.2", "172.31.255.2", "192.168.1.1"] {
            let host = Host::try_from(raw.to_owned())?;
            assert!(local.resolve(&host).await.is_err());
            assert_eq!(private.resolve(&host).await?.ip().to_string(), raw);
        }
        let name = Host::try_from("LOCALHOST".to_owned())?;
        assert_eq!(local.resolve(&name).await, Err(Error::Forbidden));
        assert_eq!(private.resolve(&name).await?, Address::LOCAL);
        assert_eq!(private.resolved.len(), 1);
        let first = Ipv4Addr::new(10, 0, 0, 2);
        assert_eq!(unique([first, first])?.ip(), first);
        assert_eq!(unique([]), Err(Error::LookupFailed));
        assert_eq!(
            unique([first, Ipv4Addr::new(10, 0, 0, 3)]),
            Err(Error::Ambiguous)
        );
        assert!(unique([first, Ipv4Addr::new(203, 0, 113, 1)]).is_err());
        assert!(unique([Ipv4Addr::UNSPECIFIED]).is_err());
        Ok(())
    }
}
