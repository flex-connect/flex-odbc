//! Listener, TLS, and token configuration, including secret redaction.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use flex_odbc_proto::tonic::transport::{Certificate, Identity, ServerTlsConfig};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use zeroize::Zeroize;

use crate::authorization::AuthorizationPolicy;

/// The maximum encoded message size accepted in either direction: 64 MiB,
/// the same bound the pipe codec and the gRPC client enforce.
pub const MAX_MESSAGE_SIZE: usize = 64 * 1024 * 1024;

/// The maximum request message the server decodes: 16 MiB, below the 64 MiB
/// wire bound. A request body above it is rejected before protobuf decoding.
pub const MAX_DECODING_MESSAGE_SIZE: usize = 16 * 1024 * 1024;

/// How long a channel may stay quiet before the server closes it.
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

/// Default maximum number of live sessions. `0` means unlimited.
pub const DEFAULT_MAX_CONNECTIONS: usize = 64;

/// Default HTTP/2 `SETTINGS_MAX_CONCURRENT_STREAMS` per connection. `0` means
/// unlimited.
pub const DEFAULT_MAX_CONCURRENT_STREAMS: u32 = 16;

/// Default maximum concurrent RPCs per connection. `0` means unlimited.
pub const DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION: usize = 8;

/// Default TCP keepalive interval. `Duration::ZERO` disables it.
pub const DEFAULT_TCP_KEEPALIVE: Duration = Duration::from_secs(60);

/// Default HTTP/2 keepalive ping interval. `Duration::ZERO` disables it.
pub const DEFAULT_HTTP2_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);

/// Default HTTP/2 keepalive ping timeout.
pub const DEFAULT_HTTP2_KEEPALIVE_TIMEOUT: Duration = Duration::from_secs(10);

/// Default hard cap on a connected session's inactivity. `Duration::ZERO`
/// disables it.
pub const DEFAULT_CONNECTED_IDLE_TIMEOUT: Duration = Duration::from_secs(3600);

/// Default per-call server deadline. `Duration::ZERO` disables it, so the
/// client's ODBC attribute is the only deadline (ADR 0044 decision 2).
pub const DEFAULT_CALL_TIMEOUT: Duration = Duration::ZERO;

/// The server certificate material. Certificates and keys are unencrypted PEM.
#[derive(Clone)]
pub struct TlsIdentity {
    /// Server certificate chain, leaf first.
    pub cert_pem: Vec<u8>,
    /// Unencrypted private key.
    pub key_pem: Vec<u8>,
    /// When set, a client certificate signed by these roots is required.
    pub client_ca_pem: Option<Vec<u8>>,
}

impl fmt::Debug for TlsIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let client_ca = match &self.client_ca_pem {
            Some(pem) => format!("<{} bytes>", pem.len()),
            None => "None".to_owned(),
        };
        f.debug_struct("TlsIdentity")
            .field("cert_pem", &format!("<{} bytes>", self.cert_pem.len()))
            .field("key_pem", &"***")
            .field("client_ca_pem", &client_ca)
            .finish()
    }
}

impl Drop for TlsIdentity {
    fn drop(&mut self) {
        // Best-effort zeroization of the private key (ADR 0008 §7).
        self.key_pem.zeroize();
    }
}

/// A bearer token. `Debug`, `Display`, and errors never expose its bytes.
#[derive(Clone)]
pub struct AuthToken(String);

impl AuthToken {
    /// Wrap a raw bearer token.
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    /// The raw token. Only the credential comparison and the wire call use it.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Read a token from the first line of `bytes`, with leading and trailing
    /// ASCII whitespace removed. An empty line is a configuration error.
    pub fn from_first_line(bytes: &[u8]) -> Result<Self, ServerError> {
        let line = bytes.split(|byte| *byte == b'\n').next().unwrap_or(&[]);
        let mut line = line;
        while let Some((first, rest)) = line.split_first() {
            if !first.is_ascii_whitespace() {
                break;
            }
            line = rest;
        }
        while let Some((last, rest)) = line.split_last() {
            if !last.is_ascii_whitespace() {
                break;
            }
            line = rest;
        }
        if line.is_empty() {
            return Err(ServerError::Config(
                "the token source was empty after trimming".to_owned(),
            ));
        }
        let token = std::str::from_utf8(line)
            .map_err(|_| ServerError::Config("the token is not valid UTF-8".to_owned()))?;
        Ok(Self(token.to_owned()))
    }

    /// Read a launch-material token block: ASCII-trim both ends, then require
    /// a non-empty remainder of printable ASCII (`0x20..=0x7E`).
    pub fn from_block(bytes: &[u8]) -> Result<Self, ServerError> {
        let mut block = bytes;
        while let Some((first, rest)) = block.split_first() {
            if !first.is_ascii_whitespace() {
                break;
            }
            block = rest;
        }
        while let Some((last, rest)) = block.split_last() {
            if !last.is_ascii_whitespace() {
                break;
            }
            block = rest;
        }
        if block.is_empty() {
            return Err(ServerError::Config(
                "the launch material token was empty after trimming".to_owned(),
            ));
        }
        if !block.iter().all(|byte| (0x20..=0x7e).contains(byte)) {
            return Err(ServerError::Config(
                "the launch material token contains a non-printable byte".to_owned(),
            ));
        }
        let token = std::str::from_utf8(block).map_err(|_| {
            ServerError::Config("the launch material token is not valid ASCII".to_owned())
        })?;
        Ok(Self(token.to_owned()))
    }

    /// Whether an `authorization` metadata value presents this bearer token.
    ///
    /// Compared in place so no second copy of the secret is allocated.
    pub(crate) fn authorizes(&self, presented: &str) -> bool {
        presented
            .strip_prefix("Bearer ")
            .is_some_and(|token| constant_time_eq(token.as_bytes(), self.0.as_bytes()))
    }
}

/// Compare two byte slices without an early return.
///
/// The length check runs first; every byte of an equal-length pair is then
/// folded into one accumulator, and the result is tested once at the end, so
/// the loop runs in time proportional to the length regardless of where the
/// inputs first differ.
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (left, right) in left.iter().zip(right) {
        difference |= left ^ right;
    }
    difference == 0
}

impl fmt::Debug for AuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthToken(***)")
    }
}

impl fmt::Display for AuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthToken(***)")
    }
}

impl Drop for AuthToken {
    fn drop(&mut self) {
        // Best-effort zeroization of the token buffer (ADR 0008 §7).
        self.0.zeroize();
    }
}

/// One listener's configuration.
#[derive(Clone)]
pub struct ServerConfig {
    /// The address to bind. A port of 0 asks the OS for an ephemeral port.
    pub bind: std::net::SocketAddr,
    /// The server certificate, private key, and optional client CA.
    pub tls: TlsIdentity,
    /// When set, every call must carry `authorization: Bearer <token>`.
    pub token: Option<AuthToken>,
    /// `Duration::ZERO` disables the idle close.
    pub idle_timeout: Duration,
    /// The authenticated client population's name, reported to the policy and
    /// the audit line. Defaults to `sidecar` in the samples.
    pub principal: String,
    /// When set, every governed request is decided before dispatch. `None`
    /// allows every governed request and writes no audit line.
    pub policy: Option<Arc<dyn AuthorizationPolicy>>,
    /// Whether the `hello` reply advertises `HelloResponse.supports_cancel`.
    /// `true` advertises cancellation; `false` withholds it, so a client never
    /// sends a cancel control request.
    pub advertise_cancel: bool,
    /// Maximum number of live sessions (channels that completed
    /// authentication). `0` means unlimited. Defaults to
    /// [`DEFAULT_MAX_CONNECTIONS`].
    pub max_connections: usize,
    /// HTTP/2 `SETTINGS_MAX_CONCURRENT_STREAMS` per connection. `0` means
    /// unlimited. Defaults to [`DEFAULT_MAX_CONCURRENT_STREAMS`].
    pub max_concurrent_streams: u32,
    /// Maximum concurrent RPCs per connection. `0` means unlimited. Defaults
    /// to [`DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION`].
    pub concurrency_limit_per_connection: usize,
    /// TCP keepalive interval. `Duration::ZERO` disables it. Defaults to
    /// [`DEFAULT_TCP_KEEPALIVE`].
    pub tcp_keepalive: Duration,
    /// HTTP/2 keepalive ping interval. `Duration::ZERO` disables it. Defaults
    /// to [`DEFAULT_HTTP2_KEEPALIVE_INTERVAL`].
    pub http2_keepalive_interval: Duration,
    /// HTTP/2 keepalive ping timeout. `Duration::ZERO` leaves tonic's
    /// 20-second default, effective only while
    /// [`http2_keepalive_interval`](Self::http2_keepalive_interval) is enabled.
    /// Defaults to [`DEFAULT_HTTP2_KEEPALIVE_TIMEOUT`].
    pub http2_keepalive_timeout: Duration,
    /// Hard cap on a connected session's inactivity. `Duration::ZERO`
    /// disables it. Defaults to [`DEFAULT_CONNECTED_IDLE_TIMEOUT`].
    pub connected_idle_timeout: Duration,
    /// Per-call server deadline. `Duration::ZERO` disables it. Defaults to
    /// [`DEFAULT_CALL_TIMEOUT`].
    pub call_timeout: Duration,
}

impl fmt::Debug for ServerConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerConfig")
            .field("bind", &self.bind)
            .field("tls", &self.tls)
            .field("token", &self.token)
            .field("idle_timeout", &self.idle_timeout)
            .field("principal", &self.principal)
            .field("advertise_cancel", &self.advertise_cancel)
            .field("max_connections", &self.max_connections)
            .field("max_concurrent_streams", &self.max_concurrent_streams)
            .field(
                "concurrency_limit_per_connection",
                &self.concurrency_limit_per_connection,
            )
            .field("tcp_keepalive", &self.tcp_keepalive)
            .field("http2_keepalive_interval", &self.http2_keepalive_interval)
            .field("http2_keepalive_timeout", &self.http2_keepalive_timeout)
            .field("connected_idle_timeout", &self.connected_idle_timeout)
            .field("call_timeout", &self.call_timeout)
            .field(
                "policy",
                &if self.policy.is_some() {
                    "<set>"
                } else {
                    "None"
                },
            )
            .finish()
    }
}

/// A server configuration or listener error. The message never contains a
/// secret.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    /// A configuration value is missing or invalid.
    #[error("gRPC server configuration error: {0}")]
    Config(String),
    /// The listener or a socket operation failed.
    #[error("gRPC server I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl ServerConfig {
    /// Validate the TLS PEM material and require at least one credential.
    ///
    /// An anonymous listener is rejected: there is no anonymous gRPC mode
    /// (ADR 0008 §2).
    pub fn validate(&self) -> Result<(), ServerError> {
        validate_cert_pem(&self.tls.cert_pem)?;
        validate_key_pem(&self.tls.key_pem)?;
        if let Some(ca) = &self.tls.client_ca_pem {
            validate_cert_pem(ca)?;
        }
        if self.token.is_none() && self.tls.client_ca_pem.is_none() {
            return Err(ServerError::Config(
                "a bearer token or a client CA is required; there is no anonymous mode".to_owned(),
            ));
        }
        Ok(())
    }
}

impl TlsIdentity {
    /// Build the tonic TLS configuration from validated material.
    pub(crate) fn server_tls(&self) -> Result<ServerTlsConfig, ServerError> {
        if self.cert_pem.is_empty() || self.key_pem.is_empty() {
            return Err(ServerError::Config(
                "the certificate or private-key PEM is empty".to_owned(),
            ));
        }
        let identity = Identity::from_pem(&self.cert_pem, &self.key_pem);
        let mut tls = ServerTlsConfig::new().identity(identity);
        if let Some(ca) = &self.client_ca_pem {
            tls = tls
                .client_ca_root(Certificate::from_pem(ca))
                .client_auth_optional(false);
        }
        Ok(tls)
    }
}

pub(crate) fn validate_cert_pem(pem: &[u8]) -> Result<(), ServerError> {
    let mut found = false;
    for certificate in CertificateDer::pem_slice_iter(pem) {
        certificate.map_err(|_| {
            ServerError::Config("the certificate PEM could not be parsed".to_owned())
        })?;
        found = true;
    }
    if !found {
        return Err(ServerError::Config(
            "the certificate PEM contained no certificate".to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_key_pem(pem: &[u8]) -> Result<(), ServerError> {
    match PrivateKeyDer::from_pem_slice(pem) {
        Ok(_) => Ok(()),
        _ => Err(ServerError::Config(
            "the private-key PEM could not be parsed".to_owned(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::AuthToken;

    const TOKEN: &str = "s3cret-token-value";

    #[test]
    fn authorizes_accepts_the_configured_token() {
        let token = AuthToken::new(TOKEN);
        assert!(token.authorizes(&format!("Bearer {TOKEN}")));
    }

    #[test]
    fn authorizes_rejects_a_same_length_wrong_token() {
        let token = AuthToken::new(TOKEN);
        let wrong = "x".repeat(TOKEN.len());
        assert!(!token.authorizes(&format!("Bearer {wrong}")));
    }

    #[test]
    fn authorizes_rejects_a_different_length_token() {
        let token = AuthToken::new(TOKEN);
        let longer = format!("{TOKEN}x");
        let shorter = &TOKEN[..TOKEN.len() - 1];
        assert!(!token.authorizes(&format!("Bearer {longer}")));
        assert!(!token.authorizes(&format!("Bearer {shorter}")));
    }

    #[test]
    fn authorizes_rejects_a_missing_or_wrong_prefix() {
        let token = AuthToken::new(TOKEN);
        assert!(!token.authorizes(TOKEN));
        assert!(!token.authorizes(&format!("Basic {TOKEN}")));
    }
}
