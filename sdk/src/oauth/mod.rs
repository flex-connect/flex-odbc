//! The OAuth2 engine: configuration, discovery, PKCE, token requests, the
//! process-global token cache, and the HTTP and browser seams (ADR 0009
//! decisions 5-7).
//!
//! `SQLConnect` and `SQLDriverConnect` drive acquisition through
//! `odbc::auth::oauth2_material`; the completion mode selects the interactive
//! consent policy. Unit tests exercise every part of the engine directly.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

use crate::secret::Secret;

pub(crate) mod browser;
pub(crate) mod cache;
pub(crate) mod config;
pub(crate) mod device;
pub(crate) mod discovery;
pub(crate) mod http;
pub(crate) mod interactive;
pub(crate) mod pkce;
pub(crate) mod protected_store;
pub(crate) mod token;

/// The authorization code and the redirect URI that the loopback listener
/// actually bound.
///
/// The authorization URL is built before the listener binds, so it carries the
/// configured redirect URI (an ephemeral port of `0` by default). The consent
/// rewrites the URL's `redirect_uri` to [`ConsentGrant::redirect_uri`] before
/// launching the browser, and the token exchange must send the same value.
pub(crate) struct ConsentGrant {
    pub code: Secret<String>,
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

/// The DBC's connect-in-progress window and its cancellation signal
/// (ADR 0009 decision 11).
///
/// The connect path records the window before any configuration, consent, or
/// wire work and clears it before returning. `SQLCancelHandle(SQL_HANDLE_DBC,
/// ...)` observes the window and signals it; a host-side consent or token wait
/// wakes on the signal and abandons the acquisition with no sidecar frame.
/// The same type also backs [`crate::odbc::auth::RefreshContext`]'s `host`
/// window, so a mid-session acquisition observes the DBC cancel between the
/// token `POST` and the refresh frame and retry.
pub(crate) struct ConnectCancel {
    state: Mutex<ConnectState>,
    wake: Condvar,
}

#[derive(Default)]
struct ConnectState {
    in_progress: bool,
    cancelled: bool,
}

impl ConnectCancel {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(ConnectState::default()),
            wake: Condvar::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ConnectState> {
        self.state.lock_recover()
    }

    /// Enter the connect window. Returns `false` when a connect is already in
    /// progress: one connect may run per DBC.
    pub(crate) fn begin(&self) -> bool {
        let mut state = self.lock();
        if state.in_progress {
            return false;
        }
        state.in_progress = true;
        state.cancelled = false;
        true
    }

    /// Leave the connect window. A cancel observed afterwards is idle.
    pub(crate) fn finish(&self) {
        let mut state = self.lock();
        state.in_progress = false;
        state.cancelled = false;
    }

    /// Close the window and return whether a cancel was signalled while it was
    /// open. The close and [`ConnectCancel::signal`] serialize on the state
    /// lock, so a signal either wins here or arrives after the close and is
    /// advisory.
    pub(crate) fn close(&self) -> bool {
        let mut state = self.lock();
        let cancelled = state.cancelled;
        state.in_progress = false;
        state.cancelled = false;
        cancelled
    }

    /// Signal the connect in progress and wake a host-side wait. Returns
    /// whether a connect was in progress; a signal after it finished is an
    /// idle cancel and has no effect.
    pub(crate) fn signal(&self) -> bool {
        let mut state = self.lock();
        if !state.in_progress {
            return false;
        }
        state.cancelled = true;
        self.wake.notify_all();
        true
    }

    pub(crate) fn in_progress(&self) -> bool {
        self.lock().in_progress
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.lock().cancelled
    }

    /// Wait up to `duration` for a cancellation, returning `true` when one is
    /// signalled. The device-code poll uses this between requests so a cancel
    /// wakes the wait promptly.
    pub(crate) fn wait_timeout(&self, duration: Duration) -> bool {
        let state = self.lock();
        if state.cancelled {
            return true;
        }
        let (state, _) = self.wake.wait_timeout_recover(state, duration);
        state.cancelled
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
use crate::sync::{CondvarExt, MutexExt};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_grant_debug_redacts_the_code() {
        let grant = ConsentGrant {
            code: Secret::new("code-sentinel".to_owned()),
            redirect_uri: "http://127.0.0.1:45123/callback".to_owned(),
        };
        let code: &Secret<String> = &grant.code;
        assert_eq!(code.expose(), "code-sentinel");
        let rendered = format!("{grant:?}");
        assert_eq!(
            rendered,
            "ConsentGrant { code: \"***\", redirect_uri: \"http://127.0.0.1:45123/callback\" }"
        );
        assert!(!rendered.contains("code-sentinel"));
    }
}
