//! The OAuth2 engine: configuration, discovery, PKCE, token requests, the
//! process-global token cache, and the HTTP and browser seams (ADR 0009
//! decisions 5-7).
//!
//! `SQLConnect` and `SQLDriverConnect` drive acquisition through
//! `odbc::auth::oauth2_material`; the completion mode selects the interactive
//! consent policy. Unit tests exercise every part of the engine directly.

#![allow(dead_code)]

pub(crate) mod browser;
pub(crate) mod cache;
pub(crate) mod config;
pub(crate) mod device;
pub(crate) mod discovery;
pub(crate) mod http;
pub(crate) mod interactive;
pub(crate) mod pkce;
pub(crate) mod token;

/// The authorization code and the redirect URI that the loopback listener
/// actually bound.
///
/// The authorization URL is built before the listener binds, so it carries the
/// configured redirect URI (an ephemeral port of `0` by default). The consent
/// rewrites the URL's `redirect_uri` to [`ConsentGrant::redirect_uri`] before
/// launching the browser, and the token exchange must send the same value.
pub(crate) struct ConsentGrant {
    pub code: String,
    pub redirect_uri: String,
}

impl std::fmt::Debug for ConsentGrant {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ConsentGrant")
            .field("code", &"***")
            .field("redirect_uri", &self.redirect_uri)
            .finish()
    }
}

/// The interactive authorization-code consent seam.
///
/// [`interactive::LoopbackConsent`] implements it with the system browser and
/// the loopback listener.
pub(crate) trait InteractiveConsent {
    /// Launch the browser at `authorization_url`, receive exactly one loopback
    /// callback, validate `state`, and return the authorization code and the
    /// effective redirect URI.
    fn authorize(
        &self,
        authorization_url: &str,
        state: &str,
        verifier: &crate::oauth::pkce::CodeVerifier,
    ) -> Result<ConsentGrant, AuthError>;
}

use crate::odbc::auth::AuthError;
