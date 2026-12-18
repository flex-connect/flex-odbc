//! PKCE S256, the authorization URL, and the CSPRNG `state` (ADR 0009
//! decision 6; RFC 7636).
//!
//! The verifier is 43 characters from the unreserved set, produced by
//! base64url-encoding 32 CSPRNG bytes. The challenge is
//! `base64url(SHA-256(verifier))`. `plain` is never produced: there is no input
//! that selects it.

#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use crate::oauth::config::OAuth2Config;
use crate::oauth::http::percent_encode;
use crate::odbc::auth::AuthError;
use crate::secret::Secret;

/// A CSPRNG PKCE verifier. The value is zeroized on drop.
pub(crate) struct CodeVerifier {
    value: Secret<String>,
    #[cfg(test)]
    zeroize_probe: Option<Arc<AtomicBool>>,
}

impl CodeVerifier {
    /// Generate a verifier: 32 CSPRNG bytes as base64url, 43 characters.
    pub(crate) fn generate() -> Result<Self, AuthError> {
        let mut bytes = [0_u8; 32];
        getrandom::fill(&mut bytes)
            .map_err(|_| AuthError::protocol("the CSPRNG could not produce a PKCE verifier"))?;
        Ok(Self {
            value: Secret::new(URL_SAFE_NO_PAD.encode(bytes)),
            #[cfg(test)]
            zeroize_probe: None,
        })
    }

    pub(crate) fn expose(&self) -> &str {
        self.value.expose()
    }

    /// `base64url(SHA-256(verifier))`, the S256 challenge.
    pub(crate) fn challenge(&self) -> String {
        URL_SAFE_NO_PAD.encode(Sha256::digest(self.value.expose().as_bytes()))
    }

    #[cfg(test)]
    pub(crate) fn set_zeroize_probe(&mut self, probe: Arc<AtomicBool>) {
        self.zeroize_probe = Some(probe);
    }
}

impl Drop for CodeVerifier {
    fn drop(&mut self) {
        self.value.zeroize();
        #[cfg(test)]
        if let Some(probe) = self.zeroize_probe.take() {
            probe.store(true, Ordering::SeqCst);
        }
    }
}

/// Generate a single-use CSPRNG `state`.
pub(crate) fn generate_state() -> Result<String, AuthError> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| AuthError::protocol("the CSPRNG could not produce a state value"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Validate the callback `state`. A mismatch is `28000`.
pub(crate) fn validate_state(expected: &str, received: &str) -> Result<(), AuthError> {
    if expected.is_empty() || expected != received {
        return Err(AuthError::authorization(
            "the OAuth2 callback state did not match",
        ));
    }
    Ok(())
}

/// Build the authorization-endpoint URL for the authorization-code flow.
///
/// Always emits `code_challenge_method=S256`.
pub(crate) fn authorization_url(
    config: &OAuth2Config,
    verifier: &CodeVerifier,
    state: &str,
) -> Result<String, AuthError> {
    let endpoint = config.authorization_endpoint.as_deref().ok_or_else(|| {
        AuthError::config("the authorization-code flow requires OAuth2AuthorizationEndpoint")
    })?;
    let client_id = config
        .client_id
        .as_deref()
        .ok_or_else(|| AuthError::config("the OAuth2 flow requires OAuth2ClientId"))?;

    let mut query = vec![
        ("response_type", "code".to_owned()),
        ("client_id", client_id.to_owned()),
        ("redirect_uri", config.redirect_uri.clone()),
        ("state", state.to_owned()),
        ("code_challenge", verifier.challenge()),
        ("code_challenge_method", "S256".to_owned()),
    ];
    if let Some(scope) = config.scope.as_deref().filter(|scope| !scope.is_empty()) {
        query.insert(3, ("scope", scope.to_owned()));
    }

    let separator = if endpoint.contains('?') { '&' } else { '?' };
    let encoded = query
        .into_iter()
        .map(|(name, value)| format!("{}={}", percent_encode(name), percent_encode(&value)))
        .collect::<Vec<_>>()
        .join("&");
    Ok(format!("{endpoint}{separator}{encoded}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup_engine::dsn::ConnectionString;
    use flex_odbc_proto::OAuth2Provider;

    fn config(provider: &OAuth2Provider, host: &str) -> OAuth2Config {
        OAuth2Config::from_provider(
            provider,
            &ConnectionString::parse(host).expect("connection string"),
        )
        .expect("config")
    }

    #[test]
    fn authorization_code_generates_a_43_to_128_char_pkce_verifier_and_s256_challenge() {
        let verifier = CodeVerifier::generate().expect("verifier");
        let value = verifier.expose();
        assert!(
            (43..=128).contains(&value.len()),
            "verifier length {}",
            value.len()
        );
        assert!(
            value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric()
                    || matches!(byte, b'-' | b'.' | b'_' | b'~')),
            "verifier alphabet: {value}"
        );

        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(value.as_bytes()));
        assert_eq!(verifier.challenge(), expected);
        assert_eq!(verifier.challenge().len(), 43);
    }

    #[test]
    fn authorization_code_rejects_plain_pkce() {
        let verifier = CodeVerifier::generate().expect("verifier");
        let state = generate_state().expect("state");
        let url = authorization_url(
            &config(
                &OAuth2Provider {
                    authorization_endpoint: "https://issuer/authorize".to_owned(),
                    default_client_id: "c".to_owned(),
                    ..Default::default()
                },
                "OAuth2AccessToken=t",
            ),
            &verifier,
            &state,
        )
        .expect("authorization URL");
        assert!(url.contains("code_challenge_method=S256"), "{url}");
        assert!(!url.contains("plain"), "{url}");
        assert!(!url.contains("code_challenge_method=plain"), "{url}");
    }

    #[test]
    fn authorization_code_generates_and_validates_state() {
        let first = generate_state().expect("state");
        let second = generate_state().expect("state");
        assert_ne!(first, second);
        assert!(!first.is_empty());

        validate_state(&first, &first).expect("matching state");
        let error = validate_state(&first, &second).expect_err("mismatch");
        assert_eq!(error.sql_state, "28000");
        let error = validate_state(&first, "").expect_err("empty");
        assert_eq!(error.sql_state, "28000");
    }
}
