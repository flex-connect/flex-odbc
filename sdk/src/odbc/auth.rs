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

pub(crate) use crate::redact::trace_redact_connection_string;
pub use echo::{browse_wire_connection_string, echo_connection_string, wire_connection_string};
pub(crate) use infer::is_pwd_without_uid_error;
pub use infer::{Family, infer_family};
pub(crate) use material::auth_config_failure;
pub use material::{
    CertificateSource, ResolvedAuth, Selection, auth_config_request, build_material,
    build_validated_material, integrated_material, merge_selection, validate_material,
};
#[cfg(test)]
pub(crate) use oauth_flow::{AcquisitionSeams, DeviceFlowSeams, acquire_oauth2, resolve_endpoints};
pub(crate) use oauth_flow::{RefreshContext, RetryPolicy, oauth2_material};
pub use seams::ScriptedTokenClock;
pub(crate) use seams::Seams;
#[cfg(any(test, feature = "test-seams"))]
pub use seams::{clear_token_cache, install_scripted_token_clock, take_scripted_token_clock};

pub(super) use crate::auth_error::STATE_TRANSPORT;
pub use crate::auth_error::{
    AuthError, STATE_AUTHORIZATION, STATE_CONFIG, STATE_CONNECTION, STATE_PROTOCOL, STATE_TIMEOUT,
};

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
