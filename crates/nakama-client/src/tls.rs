//! TLS configuration: ring crypto provider with bundled Mozilla roots, or the
//! platform verifier when the `platform-verifier` feature is enabled.

use crate::Error;
use rustls::{ClientConfig, RootCertStore};
use std::sync::Arc;

/// Root store built from the bundled Mozilla roots.
#[cfg_attr(feature = "platform-verifier", allow(dead_code))]
pub(crate) fn root_store() -> RootCertStore {
    RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    }
}

fn builder() -> Result<rustls::ConfigBuilder<ClientConfig, rustls::WantsVerifier>, Error> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| Error::Transport(format!("TLS setup failed: {e}")))
}

/// TLS config using the platform's certificate verifier.
#[cfg(feature = "platform-verifier")]
pub(crate) fn client_config() -> Result<ClientConfig, Error> {
    use rustls_platform_verifier::BuilderVerifierExt;
    let config = builder()?
        .with_platform_verifier()
        .map_err(|e| Error::Transport(format!("TLS verifier setup failed: {e}")))?
        .with_no_client_auth();
    Ok(config)
}

/// TLS config using the bundled roots and no client authentication.
#[cfg(not(feature = "platform-verifier"))]
pub(crate) fn client_config() -> Result<ClientConfig, Error> {
    Ok(builder()?
        .with_root_certificates(root_store())
        .with_no_client_auth())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_store_is_populated() {
        assert!(root_store().len() > 100);
    }
}
