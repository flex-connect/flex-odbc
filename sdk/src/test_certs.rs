//! In-memory TLS material for the gRPC authentication tests.
//!
//! Nothing is checked in: every test mints a fresh self-signed certificate with
//! the SANs the tests use (`localhost` and `127.0.0.1`) and uses it as the
//! trusted root, the server identity, and (where a client certificate is
//! required) the client identity.

use rcgen::{CertifiedKey, generate_simple_self_signed};

/// PEM material for one test run.
pub(crate) struct TlsIdentity {
    pub ca_cert: String,
    pub server_cert: String,
    pub server_key: String,
    pub client_cert: String,
    pub client_key: String,
}

impl TlsIdentity {
    pub(crate) fn generate() -> Self {
        Self::generate_with(&["localhost", "127.0.0.1"])
    }

    pub(crate) fn generate_with(names: &[&str]) -> Self {
        let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        let CertifiedKey { cert, signing_key } =
            generate_simple_self_signed(names).expect("generate the test certificate");
        let cert_pem = cert.pem();
        let key_pem = signing_key.serialize_pem();
        Self {
            ca_cert: cert_pem.clone(),
            server_cert: cert_pem.clone(),
            server_key: key_pem.clone(),
            client_cert: cert_pem,
            client_key: key_pem,
        }
    }
}
