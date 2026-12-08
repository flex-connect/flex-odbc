//! The OAuth2 engine: configuration, discovery, PKCE, token requests, the
//! process-global token cache, and the HTTP and browser seams (ADR 0009
//! decisions 5-7).
//!
//! The engine is not wired into a connect entrypoint yet: `8-oauth-host` adds
//! the `SQLConnect`/`SQLDriverConnect` integration. The unit tests exercise
//! every part of it, so the module is allowed to be unused by production code
//! until then.

#![allow(dead_code)]

pub(crate) mod browser;
pub(crate) mod cache;
pub(crate) mod config;
pub(crate) mod discovery;
pub(crate) mod http;
pub(crate) mod pkce;
pub(crate) mod token;

/// The interactive authorization-code consent seam.
///
/// The `8-oauth-interactive` slice implements it with the system browser and
/// the loopback listener; this slice only defines the shape so the acquisition
/// engine can request a code without owning the UI.
pub(crate) trait InteractiveConsent {
    /// Launch the browser at `authorization_url`, receive exactly one loopback
    /// callback, validate `state`, and return the authorization code.
    fn authorize(
        &self,
        authorization_url: &str,
        verifier: &crate::oauth::pkce::CodeVerifier,
    ) -> Result<String, AuthError>;
}

use crate::odbc::auth::AuthError;
