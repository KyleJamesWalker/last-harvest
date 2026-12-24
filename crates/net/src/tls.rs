use std::sync::Arc;

use rustls::crypto::CryptoProvider;

/// The crypto every TLS connection uses. *ring*, because aws-lc needs a C toolchain in every cross build.
#[allow(deprecated)]
pub fn tls_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Sets [`tls_provider`] for connections that take the process's default.
pub fn install_tls() {
    let _ = CryptoProvider::install_default(Arc::unwrap_or_clone(tls_provider()));
}
