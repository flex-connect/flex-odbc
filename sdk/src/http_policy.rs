//! Neutral HTTP policy and cancellation types shared by `oauth` and
//! `platform`.
//!
//! Both the OAuth2 engine and the WinHTTP transport depend on this module, so
//! it holds no reference to either owning host module.

use std::time::Duration;

/// How endpoint certificates are validated.
///
/// There is no insecure, plaintext, or custom-root variant: the Windows system
/// trust store is the only trust source (ADR 0009 decision 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlsPolicy {
    /// The Windows system trust store.
    System,
}

/// How an OAuth2 request reaches the endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyPolicy {
    /// The machine/user WinHTTP configuration, including automatic detection.
    System,
    /// A direct connection with no proxy.
    None,
    /// One explicit plaintext HTTP proxy for every request, with no bypass
    /// list.
    Explicit { host: String, port: u16 },
}

/// The enterprise HTTP policy applied to every OAuth2 request (ADR 0009
/// decisions 5-6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpPolicy {
    pub tls: TlsPolicy,
    pub proxy: ProxyPolicy,
}

impl Default for HttpPolicy {
    fn default() -> Self {
        Self {
            tls: TlsPolicy::System,
            proxy: ProxyPolicy::System,
        }
    }
}

/// A host-side cancellation window a blocking HTTP exchange observes (ARC007).
///
/// The DBC's connect window and the mid-session acquisition window both
/// implement it, so a production adapter can abort an in-flight request and a
/// scripted transport can release a stalled one.
pub(crate) trait ExchangeCancel: Send + Sync {
    /// Whether the window has already been signalled.
    fn is_cancelled(&self) -> bool;

    /// Wait up to `duration` for the window to be signalled, returning whether
    /// it is.
    fn wait_timeout(&self, duration: Duration) -> bool;
}
