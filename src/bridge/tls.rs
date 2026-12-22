use crate::bridge::DetectedEndpoints;
use crate::paths::HerdallPaths;
use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rcgen::{
    CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose,
    PKCS_ECDSA_P256_SHA256,
};
use rustls::ServerConfig;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::BufReader;
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Once};

static CRYPTO_PROVIDER_INIT: Once = Once::new();

pub fn ensure_rustls_provider() {
    CRYPTO_PROVIDER_INIT.call_once(|| {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

#[derive(Clone)]
pub struct TlsIdentity {
    pub cert_pem: String,
    pub cert_der: Vec<u8>,
    pub fingerprint_sha256_b64url: String,
    pub fingerprint_sha256_hex: String,
    pub server_config: Arc<ServerConfig>,
}

pub fn sha256_fingerprint(der: &[u8]) -> (String, String) {
    let digest = Sha256::digest(der);
    let b64url = URL_SAFE_NO_PAD.encode(digest);
    let hex = digest
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":");
    (b64url, hex)
}

pub fn short_fingerprint_hex(der: &[u8]) -> String {
    let digest = Sha256::digest(der);
    digest[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}

fn build_server_config_from_pem(cert_pem: &str, key_pem: &str) -> Result<(Vec<u8>, Arc<ServerConfig>)> {
    ensure_rustls_provider();
    let mut cert_reader = BufReader::new(cert_pem.as_bytes());
    let certs: Vec<_> = rustls_pemfile::certs(&mut cert_reader)
        .collect::<std::result::Result<Vec<_>, _>>()
        .context("failed to parse TLS certificate PEM")?;
    let first_der = certs
        .first()
        .ok_or_else(|| anyhow!("TLS certificate PEM contained no certificates"))?
        .as_ref()
        .to_vec();

    let mut key_reader = BufReader::new(key_pem.as_bytes());
    let key = rustls_pemfile::private_key(&mut key_reader)
        .context("failed to parse TLS private key PEM")?
        .ok_or_else(|| anyhow!("TLS private key PEM contained no private key"))?;

    let mut cfg = ServerConfig::builder_with_protocol_versions(&[&rustls::version::TLS13])
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("failed to build rustls TLS 1.3 ServerConfig")?;
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok((first_der, Arc::new(cfg)))
}

fn generate_self_signed_pem(endpoints: &DetectedEndpoints) -> Result<(String, String)> {
    let mut sans = vec![
        "localhost".to_string(),
        "127.0.0.1".to_string(),
        "::1".to_string(),
    ];
    if let Some(ref mdns) = endpoints.local_mdns_host {
        if !sans.contains(mdns) {
            sans.push(mdns.clone());
        }
    }
    for ip in endpoints.lan_ips.iter().chain(endpoints.tailscale_ips.iter()) {
        if !sans.contains(ip) {
            sans.push(ip.clone());
        }
    }

    let mut params = CertificateParams::new(sans).context("failed to create cert SAN params")?;
    params
        .distinguished_name
        .push(DnType::CommonName, "Herdall Local Bridge");
    params.is_ca = IsCa::NoCa;
    params.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyEncipherment,
    ];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];

    let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
        .context("failed to generate ECDSA P-256 TLS keypair")?;
    let cert = params
        .self_signed(&key_pair)
        .context("failed to self-sign TLS certificate")?;
    Ok((cert.pem(), key_pair.serialize_pem()))
}

/// Loads the persistent ECDSA P-256 TLS identity from `~/.herdall/tls/{cert,key}.pem`,
/// or generates and saves a new one atomically (`cert.pem` 0644, `key.pem` 0600).
pub fn load_or_create_tls_identity(
    paths: &HerdallPaths,
    endpoints: &DetectedEndpoints,
) -> Result<TlsIdentity> {
    paths.ensure_dirs()?;
    let cert_path = paths.tls_cert_path();
    let key_path = paths.tls_key_path();

    let (cert_pem, key_pem) = if cert_path.is_file() && key_path.is_file() {
        fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600))
            .with_context(|| format!("failed to tighten permissions on {}", key_path.display()))?;
        let cert = fs::read_to_string(&cert_path)
            .with_context(|| format!("failed to read {}", cert_path.display()))?;
        let key = fs::read_to_string(&key_path)
            .with_context(|| format!("failed to read {}", key_path.display()))?;
        (cert, key)
    } else {
        let (cert, key) = generate_self_signed_pem(endpoints)?;
        HerdallPaths::atomic_write(&key_path, key.as_bytes(), Some(0o600))?;
        HerdallPaths::atomic_write(&cert_path, cert.as_bytes(), Some(0o644))?;
        (cert, key)
    };

    let (cert_der, server_config) = build_server_config_from_pem(&cert_pem, &key_pem)?;
    let (fingerprint_sha256_b64url, fingerprint_sha256_hex) = sha256_fingerprint(&cert_der);

    Ok(TlsIdentity {
        cert_pem,
        cert_der,
        fingerprint_sha256_b64url,
        fingerprint_sha256_hex,
        server_config,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    #[test]
    fn generates_0600_key_and_reloads_stable_sha256_fingerprint() {
        let tmp = TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        let endpoints = DetectedEndpoints {
            hostname: "test-mac.local".into(),
            local_mdns_host: Some("test-mac.local".into()),
            tailscale_ips: vec!["100.64.1.2".into()],
            lan_ips: vec!["192.168.1.50".into()],
        };

        let id1 = load_or_create_tls_identity(&paths, &endpoints).unwrap();
        let key_mode = fs::metadata(paths.tls_key_path())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(key_mode, 0o600);
        assert_eq!(id1.fingerprint_sha256_b64url.len(), 43); // 32 bytes base64url no-pad

        let id2 = load_or_create_tls_identity(&paths, &endpoints).unwrap();
        assert_eq!(id1.fingerprint_sha256_b64url, id2.fingerprint_sha256_b64url);
        assert_eq!(id1.fingerprint_sha256_hex, id2.fingerprint_sha256_hex);
        assert_eq!(id1.cert_der, id2.cert_der);
    }
}
