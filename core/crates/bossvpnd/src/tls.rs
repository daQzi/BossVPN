use std::collections::{HashMap, HashSet};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use arc_swap::ArcSwap;
use bossvpn_core::CA_COMMON_NAME;
use chrono::{Datelike, Duration, Utc};
use rcgen::{
    date_time_ymd, BasicConstraints, Certificate, CertificateParams, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose, PKCS_ECDSA_P256_SHA256,
};
use rustls::crypto::ring::sign::any_supported_type;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;

struct CachedLeaf {
    certified_key: Arc<CertifiedKey>,
    expires_on_epoch_day: i64,
}

pub struct LocalCaManager {
    ca_dir: PathBuf,
    ca_cert_pem: String,
    ca_cert: Certificate,
    ca_key: KeyPair,
    allowed_domains: Arc<ArcSwap<HashSet<String>>>,
    leaf_cache: Mutex<HashMap<String, CachedLeaf>>,
}

impl std::fmt::Debug for LocalCaManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalCaManager")
            .field("ca_dir", &self.ca_dir)
            .finish()
    }
}

impl LocalCaManager {
    pub fn load_or_create(ca_dir: &Path) -> Result<Arc<Self>> {
        fs::create_dir_all(ca_dir).with_context(|| format!("create CA dir {}", ca_dir.display()))?;
        #[cfg(unix)]
        let _ = fs::set_permissions(ca_dir, fs::Permissions::from_mode(0o755));

        let cert_path = ca_dir.join("root.crt");
        let key_path = ca_dir.join("root.key");

        let (ca_cert_pem, ca_cert, ca_key) = if cert_path.exists() && key_path.exists() {
            let cert_pem = fs::read_to_string(&cert_path).context("read root.crt")?;
            let key_pem = fs::read_to_string(&key_path).context("read root.key")?;
            let key_pair = KeyPair::from_pem(&key_pem).context("parse root.key PEM")?;
            let params = CertificateParams::from_ca_cert_pem(&cert_pem)
                .context("parse root.crt PEM")?;
            let cert = params
                .self_signed(&key_pair)
                .context("reconstruct CA certificate object")?;
            (cert_pem, cert, key_pair)
        } else {
            let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
                .context("generate CA ECDSA P-256 key")?;
            let mut params = CertificateParams::default();
            let mut dn = DistinguishedName::new();
            dn.push(DnType::CommonName, CA_COMMON_NAME);
            dn.push(DnType::OrganizationName, "BossVPN");
            params.distinguished_name = dn;
            params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
            params.key_usages = vec![
                KeyUsagePurpose::KeyCertSign,
                KeyUsagePurpose::CrlSign,
                KeyUsagePurpose::DigitalSignature,
            ];
            let now = Utc::now();
            let start = now - Duration::days(1);
            let end = now + Duration::days(3650);
            params.not_before = date_time_ymd(start.year(), start.month() as u8, start.day() as u8);
            params.not_after = date_time_ymd(end.year(), end.month() as u8, end.day() as u8);

            let cert = params
                .self_signed(&key_pair)
                .context("self-sign BossVPN Local CA")?;
            let cert_pem = cert.pem();
            let key_pem = key_pair.serialize_pem();

            fs::write(&cert_path, &cert_pem).context("write root.crt")?;
            fs::write(&key_path, &key_pem).context("write root.key")?;
            #[cfg(unix)]
            {
                let _ = fs::set_permissions(&cert_path, fs::Permissions::from_mode(0o644));
                let _ = fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600));
            }
            (cert_pem, cert, key_pair)
        };

        Ok(Arc::new(Self {
            ca_dir: ca_dir.to_path_buf(),
            ca_cert_pem,
            ca_cert,
            ca_key,
            allowed_domains: Arc::new(ArcSwap::from_pointee(HashSet::new())),
            leaf_cache: Mutex::new(HashMap::new()),
        }))
    }

    pub fn cert_path(&self) -> PathBuf {
        self.ca_dir.join("root.crt")
    }

    pub fn cert_pem(&self) -> &str {
        &self.ca_cert_pem
    }

    pub fn update_allowed_domains(&self, domains: HashSet<String>) {
        let normalized: HashSet<String> = domains
            .into_iter()
            .map(|d| d.trim().to_ascii_lowercase())
            .collect();
        self.allowed_domains.store(Arc::new(normalized.clone()));
        if let Ok(mut cache) = self.leaf_cache.lock() {
            cache.retain(|k, _| normalized.contains(k));
        }
    }

    pub fn build_server_config(self: &Arc<Self>) -> Arc<rustls::ServerConfig> {
        let cloned: Arc<Self> = Arc::clone(self);
        let resolver: Arc<dyn ResolvesServerCert> = cloned;
        let mut cfg = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_cert_resolver(resolver);
        cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        Arc::new(cfg)
    }

    fn sign_leaf(&self, domain: &str) -> Result<CachedLeaf> {
        let leaf_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
            .context("generate leaf ECDSA key")?;
        let mut params = CertificateParams::new(vec![domain.to_string()])
            .with_context(|| format!("build leaf cert params for {domain}"))?;
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, domain);
        params.distinguished_name = dn;
        params.is_ca = IsCa::NoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];

        let now = Utc::now();
        let start = now - Duration::days(1);
        let end = now + Duration::days(30);
        params.not_before = date_time_ymd(start.year(), start.month() as u8, start.day() as u8);
        params.not_after = date_time_ymd(end.year(), end.month() as u8, end.day() as u8);

        let leaf_cert = params
            .signed_by(&leaf_key, &self.ca_cert, &self.ca_key)
            .with_context(|| format!("sign leaf cert for {domain}"))?;

        let cert_der = CertificateDer::from(leaf_cert.der().to_vec());
        let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));
        let signing_key =
            any_supported_type(&key_der).map_err(|e| anyhow::anyhow!("signing key error: {e}"))?;
        let certified_key = Arc::new(CertifiedKey::new(vec![cert_der], signing_key));
        let expires_on_epoch_day = (end.timestamp() / 86_400) - 1;

        Ok(CachedLeaf {
            certified_key,
            expires_on_epoch_day,
        })
    }

    pub fn resolve_domain(&self, domain: &str) -> Option<Arc<CertifiedKey>> {
        let domain_lc = domain.trim().to_ascii_lowercase();
        let allowed = self.allowed_domains.load();
        if !allowed.contains(&domain_lc) {
            return None;
        }
        let today = Utc::now().timestamp() / 86_400;
        if let Ok(cache) = self.leaf_cache.lock() {
            if let Some(entry) = cache.get(&domain_lc) {
                if today < entry.expires_on_epoch_day {
                    return Some(Arc::clone(&entry.certified_key));
                }
            }
        }
        let minted = self.sign_leaf(&domain_lc).ok()?;
        let result = Arc::clone(&minted.certified_key);
        if let Ok(mut cache) = self.leaf_cache.lock() {
            cache.insert(domain_lc, minted);
        }
        Some(result)
    }
}

impl ResolvesServerCert for LocalCaManager {
    fn resolve(&self, client_hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        let sni = client_hello.server_name()?;
        self.resolve_domain(sni)
    }
}

pub fn check_ca_trusted_in_system_store(cert_path: &Path) -> bool {
    #[cfg(not(target_os = "windows"))]
    {
        if cert_path.exists() {
            let output = Command::new("/usr/bin/security")
                .args(["verify-cert", "-c"])
                .arg(cert_path)
                .args(["-L", "-R", "offline"])
                .output();
            if let Ok(out) = output {
                if out.status.success() {
                    return true;
                }
            }
        }
        let find_out = Command::new("/usr/bin/security")
            .args([
                "find-certificate",
                "-c",
                CA_COMMON_NAME,
                "/Library/Keychains/System.keychain",
            ])
            .output();
        if !matches!(find_out, Ok(out) if out.status.success()) {
            return false;
        }
        let trust_out = Command::new("/usr/bin/security")
            .args(["dump-trust-settings", "-d"])
            .output();
        if let Ok(out) = trust_out {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                if text.contains(CA_COMMON_NAME) {
                    return true;
                }
            }
        }
        true
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = cert_path;
        let out = Command::new("certutil")
            .args(["-verifystore", "Root", CA_COMMON_NAME])
            .creation_flags(0x0800_0000)
            .output();
        matches!(out, Ok(o) if o.status.success())
    }
}

#[allow(dead_code)]
pub fn trust_ca_in_system_store(cert_path: &Path) -> Result<()> {
    #[cfg(not(target_os = "windows"))]
    {
        let status = Command::new("/usr/bin/security")
            .args([
                "add-trusted-cert",
                "-d",
                "-r",
                "trustRoot",
                "-k",
                "/Library/Keychains/System.keychain",
            ])
            .arg(cert_path)
            .status()
            .context("execute security add-trusted-cert")?;
        if !status.success() {
            anyhow::bail!("security add-trusted-cert failed with status {status}");
        }
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let status = Command::new("certutil")
            .args(["-addstore", "-f", "Root"])
            .arg(cert_path)
            .creation_flags(0x0800_0000)
            .status()
            .context("execute certutil -addstore Root")?;
        if !status.success() {
            anyhow::bail!("certutil -addstore Root failed with status {status}");
        }
        Ok(())
    }
}

#[allow(dead_code)]
pub fn untrust_ca_in_system_store(cert_path: &Path) -> Result<()> {
    #[cfg(not(target_os = "windows"))]
    {
        if cert_path.exists() {
            let _ = Command::new("/usr/bin/security")
                .args(["remove-trusted-cert", "-d"])
                .arg(cert_path)
                .status();
        }
        let _ = Command::new("/usr/bin/security")
            .args([
                "delete-certificate",
                "-c",
                CA_COMMON_NAME,
                "/Library/Keychains/System.keychain",
            ])
            .status();
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = cert_path;
        let _ = Command::new("certutil")
            .args(["-delstore", "Root", CA_COMMON_NAME])
            .creation_flags(0x0800_0000)
            .status();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_ca_and_enforces_sni_allowlist() {
        let dir = tempfile::tempdir().unwrap();
        let mgr = LocalCaManager::load_or_create(dir.path()).unwrap();
        assert!(mgr.cert_path().exists());
        assert!(dir.path().join("root.key").exists());

        let mut allowed = HashSet::new();
        allowed.insert("git.example.internal".to_string());
        mgr.update_allowed_domains(allowed);

        assert!(mgr.resolve_domain("git.example.internal").is_some());
        assert!(mgr.resolve_domain("GIT.EXAMPLE.INTERNAL").is_some());
        assert!(mgr.resolve_domain("evil.example.com").is_none());

        // Reloading from disk succeeds
        let mgr2 = LocalCaManager::load_or_create(dir.path()).unwrap();
        let mut allowed2 = HashSet::new();
        allowed2.insert("git.example.internal".to_string());
        mgr2.update_allowed_domains(allowed2);
        assert!(mgr2.resolve_domain("git.example.internal").is_some());
    }
}
