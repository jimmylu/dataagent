use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use rustls::{
    ClientConfig, RootCertStore, ServerConfig, crypto::aws_lc_rs, server::WebPkiClientVerifier,
};

#[derive(Debug)]
pub struct InvalidCredentials;

impl std::fmt::Display for InvalidCredentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("TLS 配置无效")
    }
}

impl std::error::Error for InvalidCredentials {}

fn read(path: &Path) -> Result<Vec<u8>, InvalidCredentials> {
    const LIMIT: u64 = 1024 * 1024;
    if !path
        .metadata()
        .is_ok_and(|meta| meta.is_file() && meta.len() <= LIMIT)
    {
        return Err(InvalidCredentials);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|_| InvalidCredentials)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| InvalidCredentials)?;
    if bytes.len() > LIMIT as usize {
        return Err(InvalidCredentials);
    }
    Ok(bytes)
}

fn chain(path: &Path) -> Result<Vec<CertificateDer<'static>>, InvalidCredentials> {
    let certificates = CertificateDer::pem_slice_iter(&read(path)?)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| InvalidCredentials)?;
    if certificates.is_empty() {
        return Err(InvalidCredentials);
    }
    Ok(certificates)
}

pub struct Credentials {
    certificates: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
    roots: RootCertStore,
}

impl Credentials {
    pub fn load(cert: &Path, key: &Path, ca: &Path) -> Result<Self, InvalidCredentials> {
        let mut roots = RootCertStore::empty();
        for authority in chain(ca)? {
            roots.add(authority).map_err(|_| InvalidCredentials)?;
        }
        Ok(Self {
            certificates: chain(cert)?,
            key: PrivateKeyDer::from_pem_slice(&read(key)?).map_err(|_| InvalidCredentials)?,
            roots,
        })
    }

    pub fn server(self) -> Result<ServerConfig, InvalidCredentials> {
        let provider = Arc::new(aws_lc_rs::default_provider());
        let verifier =
            WebPkiClientVerifier::builder_with_provider(self.roots.into(), provider.clone())
                .build()
                .map_err(|_| InvalidCredentials)?;
        ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| InvalidCredentials)?
            .with_client_cert_verifier(verifier)
            .with_single_cert(self.certificates, self.key)
            .map_err(|_| InvalidCredentials)
    }
}

pub fn client(credentials: Option<Credentials>) -> Result<ClientConfig, InvalidCredentials> {
    let builder = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| InvalidCredentials)?;
    match credentials {
        Some(identity) => builder
            .with_root_certificates(identity.roots)
            .with_client_auth_cert(identity.certificates, identity.key)
            .map_err(|_| InvalidCredentials),
        None => Ok(builder
            .with_root_certificates(RootCertStore::empty())
            .with_no_client_auth()),
    }
}
