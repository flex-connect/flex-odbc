//! Data-source authentication: inference, bare credential values, wire
//! material, and the pre-connect auth-config exchange (ADR 0009 decisions 1-4
//! and 9).
//!
//! The family is inferred from the completed connection string; the host then
//! reads the family's literal value, builds one [`AuthMaterial`], and sends it
//! on `connect` only when the sidecar advertised `supports_auth_material`.
//! Secret values live behind [`Secret`] until the proto message is built, and
//! diagnostics name the key, never the value.

mod echo;
mod infer;
mod material;
mod oauth_flow;
mod seams;

// The OAuth2 engine stays crate-private; the scripted browser, OIDC transport,
// and device-code seams are re-exported so the SDK conformance tier can drive
// interactive consent, token acquisition, and the device grant without a real
// network, browser, message box, or clock.
pub use crate::oauth::browser::{LaunchRecord, ScriptedBrowser};
#[cfg(any(test, feature = "test-seams"))]
pub use crate::oauth::browser::{install_scripted_browser, take_scripted_browser};
pub use crate::oauth::device::{
    DeviceCodePrompt, ScriptedDeviceCodeClock, ScriptedDeviceCodePresenter,
};
#[cfg(any(test, feature = "test-seams"))]
pub use crate::oauth::device::{
    install_scripted_device_code_clock, install_scripted_device_code_presenter,
    take_scripted_device_code_clock, take_scripted_device_code_presenter,
};
pub use crate::oauth::discovery::ScriptedDiscoveryClock;
#[cfg(any(test, feature = "test-seams"))]
pub use crate::oauth::discovery::{
    install_scripted_discovery_clock, take_scripted_discovery_clock,
};
pub use crate::oauth::http::{
    DeviceAuthorizationMode, DiscoveryMode, HttpPolicy, ProxyPolicy, RecordedHttpPolicy,
    RecordedHttpRequest, RecordedProxyPolicy, RecordedTlsPolicy, ScriptedTransport, TlsPolicy,
    TokenMode,
};
#[cfg(any(test, feature = "test-seams"))]
pub use crate::oauth::http::{install_scripted_transport, take_scripted_transport};

/// The hello capability bits that gate structured authentication.
///
/// The bits describe the transport handshake, so the type lives beside the
/// sidecar and is re-exported here for the ODBC layer.
pub use crate::sidecar::AuthCapabilities;

pub(crate) use echo::trace_redact_connection_string;
pub use echo::{browse_wire_connection_string, echo_connection_string, wire_connection_string};
pub(crate) use infer::is_pwd_without_uid_error;
pub use infer::{Family, infer_family};
pub use material::{
    CertificateSource, ResolvedAuth, Selection, auth_config_request, build_material,
    build_validated_material, integrated_material, merge_selection, validate_material,
};
pub(crate) use material::{auth_config_failure, resolve_token_source};
#[cfg(test)]
pub(crate) use oauth_flow::{AcquisitionSeams, DeviceFlowSeams, acquire_oauth2, resolve_endpoints};
pub(crate) use oauth_flow::{RefreshContext, RetryPolicy, oauth2_material};
pub use seams::ScriptedTokenClock;
pub(crate) use seams::Seams;
#[cfg(any(test, feature = "test-seams"))]
pub use seams::{clear_token_cache, install_scripted_token_clock, take_scripted_token_clock};

/// A host auth configuration defect (ADR 0009 decision 8).
pub const STATE_CONFIG: &str = "IM001";
/// A malformed auth-config reply or auth material (ADR 0009 decision 8).
pub const STATE_PROTOCOL: &str = "HY000";
/// A data-source connection-establishment failure (ADR 0009 decision 8).
pub const STATE_CONNECTION: &str = "08001";
/// A transport failure during the refresh or retry stage: the channel is gone,
/// so the operation reports the session's connection state.
pub(super) const STATE_TRANSPORT: &str = "08S01";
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

#[cfg(test)]
mod test_support {
    use std::sync::Mutex;
    use std::time::Duration;

    use flex_odbc_proto::{AuthMaterial, auth_material};
    use zeroize::Zeroizing;

    use crate::connstr::ConnectionString;
    use crate::oauth::http::{FormRequest, HttpError, HttpResponse, HttpTransport};
    use crate::sync::MutexExt;

    pub(super) fn cs(text: &str) -> ConnectionString {
        ConnectionString::parse(text).expect("connection string")
    }

    // The oneof arm name, never its value: `Kind` carries credential arms, so
    // formatting it with `Debug` would print a secret (`rust/cleartext-logging`).
    pub(super) fn kind_name(kind: &auth_material::Kind) -> &'static str {
        match kind {
            auth_material::Kind::Anonymous(_) => "anonymous",
            auth_material::Kind::Integrated(_) => "integrated",
            auth_material::Kind::Certificate(_) => "certificate",
            auth_material::Kind::Basic(_) => "basic",
            auth_material::Kind::UidOnly(_) => "uid_only",
            auth_material::Kind::Bearer(_) => "bearer",
            auth_material::Kind::ApiKey(_) => "api_key",
            auth_material::Kind::Oauth2(_) => "oauth2",
        }
    }

    pub(super) fn material_kind(material: &AuthMaterial) -> &'static str {
        kind_name(material.kind.as_ref().expect("kind"))
    }

    /// Fails the test if endpoint resolution attempts any request.
    pub(super) struct PanicTransport;

    impl HttpTransport for PanicTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("complete endpoints must not run discovery")
        }

        fn post_form(&self, _: &mut FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("endpoint resolution must not POST")
        }
    }

    pub(super) struct DiscoveryTransport {
        body: &'static [u8],
        requests: Mutex<Vec<String>>,
    }

    impl DiscoveryTransport {
        pub(super) fn new(body: &'static [u8]) -> Self {
            Self {
                body,
                requests: Mutex::new(Vec::new()),
            }
        }

        pub(super) fn requests(&self) -> Vec<String> {
            self.requests.lock_recover().clone()
        }
    }

    impl HttpTransport for DiscoveryTransport {
        fn get_json(&self, url: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            self.requests.lock_recover().push(url.to_owned());
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(self.body.to_vec()),
            })
        }

        fn post_form(&self, _: &mut FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("endpoint resolution must not POST");
        }
    }
}
