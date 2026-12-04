//! Post-Quantum TLS 1.3 transport configuration using `rustls` + `aws-lc-rs`
//! (`prefer-post-quantum`, prioritizing `X25519MLKEM768` hybrid key exchange).

use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

static PQC_CRYPTO_PROVIDER: OnceCell<Arc<rustls::crypto::CryptoProvider>> = OnceCell::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TlsPosture {
    pub provider: String,
    pub post_quantum_kex_enabled: bool,
    pub preferred_kx_group: String,
    pub supported_kx_groups: Vec<String>,
    pub cipher_suites: Vec<String>,
    pub tls_versions: Vec<String>,
}

/// Initialize (idempotently) and return the shared `aws-lc-rs` crypto provider
/// configured with post-quantum hybrid key exchange priority (`X25519MLKEM768`).
pub fn ensure_pqc_crypto_provider() -> Arc<rustls::crypto::CryptoProvider> {
    PQC_CRYPTO_PROVIDER
        .get_or_init(|| {
            let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
            let _ = rustls::crypto::CryptoProvider::install_default((*provider).clone());
            provider
        })
        .clone()
}

/// Build a `rustls::ClientConfig` with Mozilla WebPKI root certificates and
/// TLS 1.3 `X25519MLKEM768` post-quantum hybrid key exchange priority.
pub fn build_pqc_rustls_client_config() -> Result<rustls::ClientConfig, String> {
    let provider = ensure_pqc_crypto_provider();
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("Failed to configure TLS protocol versions: {e}"))?
        .with_root_certificates(roots)
        .with_no_client_auth()
        .pipe_ok()
}

trait PipeOk: Sized {
    fn pipe_ok<E>(self) -> Result<Self, E> {
        Ok(self)
    }
}
impl PipeOk for rustls::ClientConfig {}

/// Build a `reqwest::Client` configured with `X25519MLKEM768` PQC TLS 1.3.
pub fn build_pqc_reqwest_client(
    connect_timeout: Option<Duration>,
    total_timeout: Option<Duration>,
    gzip: bool,
    tcp_nodelay: bool,
    user_agent: Option<&str>,
    no_redirects: bool,
) -> Result<reqwest::Client, String> {
    let tls_config = build_pqc_rustls_client_config()?;
    let mut builder = reqwest::ClientBuilder::new()
        .use_preconfigured_tls(tls_config)
        .gzip(gzip)
        .tcp_nodelay(tcp_nodelay);

    if let Some(ct) = connect_timeout {
        builder = builder.connect_timeout(ct);
    }
    if let Some(tt) = total_timeout {
        builder = builder.timeout(tt);
    }
    if let Some(ua) = user_agent {
        builder = builder.user_agent(ua);
    }
    if no_redirects {
        builder = builder.redirect(reqwest::redirect::Policy::none());
    }

    builder
        .build()
        .map_err(|e| format!("Failed to build PQC HTTP client: {e}"))
}

/// Inspect active outbound TLS 1.3 post-quantum posture.
pub fn tls_posture() -> TlsPosture {
    let provider = ensure_pqc_crypto_provider();
    let supported_kx_groups: Vec<String> = provider
        .kx_groups
        .iter()
        .map(|g| format!("{:?}", g.name()))
        .collect();
    let preferred_kx_group = supported_kx_groups
        .first()
        .cloned()
        .unwrap_or_else(|| "Unknown".to_string());
    let post_quantum_kex_enabled = provider
        .kx_groups
        .first()
        .is_some_and(|g| g.name() == rustls::NamedGroup::X25519MLKEM768);
    let cipher_suites: Vec<String> = provider
        .cipher_suites
        .iter()
        .map(|s| format!("{:?}", s.suite()))
        .collect();

    TlsPosture {
        provider: "rustls + aws-lc-rs (prefer-post-quantum)".to_string(),
        post_quantum_kex_enabled,
        preferred_kx_group,
        supported_kx_groups,
        cipher_suites,
        tls_versions: vec![
            "TLS 1.3 (Post-Quantum Hybrid X25519MLKEM768)".to_string(),
            "TLS 1.2 (Fallback)".to_string(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pqc_tls_prioritizes_x25519_mlkem768() {
        let posture = tls_posture();
        assert!(
            posture.post_quantum_kex_enabled,
            "expected X25519MLKEM768 first in kx_groups, got: {:?}",
            posture.supported_kx_groups
        );
        assert_eq!(posture.preferred_kx_group, "X25519MLKEM768");
        assert!(build_pqc_rustls_client_config().is_ok());
        assert!(build_pqc_reqwest_client(
            Some(Duration::from_secs(10)),
            None,
            true,
            true,
            None,
            false
        )
        .is_ok());
    }
}
