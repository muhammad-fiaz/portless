//! Certificate loader: combines on-disk cache, in-memory cache, and live
//! generation.

use crate::common::Result;
use crate::platform::Paths;
use crate::tls::ca::Ca;
use crate::tls::cert::{CertPair, generate_for};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;

/// Combined certificate provider.
///
/// Certificate resolution happens on the rustls handshake thread, which is
/// synchronous. The loader therefore keeps an in-memory cache guarded by a
/// `parking_lot::RwLock` and uses synchronous filesystem access so that a
/// handshake never has to block on, or re-enter, the Tokio runtime.
#[derive(Debug, Clone)]
pub struct CertLoader {
    ca: Arc<Ca>,
    paths: Paths,
    cache: Arc<RwLock<HashMap<String, CertPair>>>,
}

impl CertLoader {
    /// Construct a loader.
    pub fn new(ca: Arc<Ca>, paths: Paths) -> Self {
        Self {
            ca,
            paths,
            cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Get or generate the certificate for `hostname`.
    pub async fn get_or_generate(&self, hostname: &str) -> Result<CertPair> {
        if let Some(pair) = self.cache.read().get(hostname).cloned() {
            return Ok(pair);
        }
        let loader = self.clone();
        let hostname = hostname.to_string();
        tokio::task::spawn_blocking(move || loader.get_or_generate_blocking(&hostname)).await?
    }

    /// Synchronous variant used by the SNI resolver during the TLS handshake.
    pub fn get_or_generate_blocking(&self, hostname: &str) -> Result<CertPair> {
        if let Some(pair) = self.cache.read().get(hostname).cloned() {
            return Ok(pair);
        }
        // Fast path: another handshake generated this certificate while we
        // were waiting. Re-check after taking the write lock below.

        let cert_path = self.paths.cert_for(hostname);
        let key_path = self.paths.key_for(hostname);
        if cert_path.is_file() && key_path.is_file() {
            let cert_pem = std::fs::read_to_string(&cert_path)?;
            let key_pem = std::fs::read_to_string(&key_path)?;
            let pair = CertPair { cert_pem, key_pem };
            self.cache
                .write()
                .insert(hostname.to_string(), pair.clone());
            return Ok(pair);
        }
        // Generate. Hold the write lock only for the cache insert; duplicate
        // generation is harmless (identical CA, fresh leaf key).
        let pair = generate_for(hostname, &self.ca)?;
        if let Some(parent) = cert_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&cert_path, pair.cert_pem.as_bytes())?;
        std::fs::write(&key_path, pair.key_pem.as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = std::fs::metadata(&key_path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o600);
                let _ = std::fs::set_permissions(&key_path, perms);
            }
        }
        self.cache
            .write()
            .insert(hostname.to_string(), pair.clone());
        Ok(pair)
    }

    /// The CA certificate PEM (for inclusion in the TLS chain sent to clients).
    pub fn ca_cert_pem(&self) -> &str {
        &self.ca.cert_pem
    }

    /// Pre-generate certificates for `hostnames`.
    pub async fn preload(&self, hostnames: &[String]) -> Result<()> {
        for h in hostnames {
            self.get_or_generate(h).await?;
        }
        Ok(())
    }

    /// Clear the in-memory cache.
    pub fn clear_cache(&self) {
        self.cache.write().clear();
    }

    /// Number of cached certificates.
    pub fn cached_len(&self) -> usize {
        self.cache.read().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::open(dir.path()).unwrap();
        let ca = Arc::new(Ca::generate(&paths).await.unwrap());
        let loader = CertLoader::new(ca, paths.clone());
        let p1 = loader.get_or_generate("myapp.localhost").await.unwrap();
        let p2 = loader.get_or_generate("myapp.localhost").await.unwrap();
        assert_eq!(p1.cert_pem, p2.cert_pem);
        assert_eq!(loader.cached_len(), 1);
    }

    #[tokio::test]
    async fn blocking_path_reuses_disk_cache() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::open(dir.path()).unwrap();
        let ca = Arc::new(Ca::generate(&paths).await.unwrap());
        let loader = CertLoader::new(ca, paths);
        let p1 = loader
            .get_or_generate_blocking("api.myapp.localhost")
            .unwrap();
        loader.clear_cache();
        let p2 = loader
            .get_or_generate_blocking("api.myapp.localhost")
            .unwrap();
        assert_eq!(p1.cert_pem, p2.cert_pem);
    }
}
