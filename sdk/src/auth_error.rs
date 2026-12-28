//! The host-side authentication failure type and its SQLSTATE constants.
//!
//! They live in a neutral module so `oauth`, `odbc`, and the error model can
//! share them without a module cycle.

/// A host auth configuration defect (ADR 0009 decision 8).
pub const STATE_CONFIG: &str = "IM001";
/// A malformed auth-config reply or auth material (ADR 0009 decision 8).
pub const STATE_PROTOCOL: &str = "HY000";
/// A data-source connection-establishment failure (ADR 0009 decision 8).
pub const STATE_CONNECTION: &str = "08001";
/// A transport failure during the refresh or retry stage: the channel is gone,
/// so the operation reports the session's connection state.
pub(crate) const STATE_TRANSPORT: &str = "08S01";
/// An invalid authorization specification (ADR 0009 decision 8).
pub const STATE_AUTHORIZATION: &str = "28000";
/// The interactive consent wait expired or was cancelled, and it backs a
/// cancelled host-side acquisition (ADR 0009 decisions 7 and 11). The same
/// state serves the mid-session acquisition window.
pub const STATE_TIMEOUT: &str = "HY008";

/// A host-side auth failure with the SQLSTATE the connect entrypoint posts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthError {
    pub sql_state: &'static str,
    pub message: String,
    invalid_grant: bool,
    transport: bool,
}

impl AuthError {
    pub fn config(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_CONFIG,
            message: message.into(),
            invalid_grant: false,
            transport: false,
        }
    }

    pub fn protocol(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_PROTOCOL,
            message: message.into(),
            invalid_grant: false,
            transport: false,
        }
    }

    /// A token or discovery endpoint could not be reached (network or TLS).
    pub fn connection(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_CONNECTION,
            message: message.into(),
            invalid_grant: false,
            transport: false,
        }
    }

    /// A genuine transport failure (network, TLS, or timeout), which permits
    /// the one best-effort discovery re-fetch. A bare non-2xx endpoint reply
    /// is [`AuthError::connection`], not this.
    pub fn transport(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_CONNECTION,
            message: message.into(),
            invalid_grant: false,
            transport: true,
        }
    }

    /// A credential the authorization server or data source rejected.
    pub fn authorization(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_AUTHORIZATION,
            message: message.into(),
            invalid_grant: false,
            transport: false,
        }
    }

    /// An OAuth `invalid_grant` response, which permits a fresh-flow fallback.
    pub fn invalid_grant(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_AUTHORIZATION,
            message: message.into(),
            invalid_grant: true,
            transport: false,
        }
    }

    /// The interactive consent wait expired or was cancelled, or a host-side
    /// acquisition window was signalled (the mid-session refresh included).
    pub fn timeout(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_TIMEOUT,
            message: message.into(),
            invalid_grant: false,
            transport: false,
        }
    }

    /// Whether the authorization server answered `invalid_grant`.
    pub fn is_invalid_grant(&self) -> bool {
        self.invalid_grant
    }

    /// Whether the failure was a genuine transport error (network, TLS, or
    /// timeout) rather than an endpoint reply.
    pub fn is_transport(&self) -> bool {
        self.transport
    }
}
