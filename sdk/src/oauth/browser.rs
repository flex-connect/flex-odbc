//! The system-browser launch seam (ADR 0009 decision 7).
//!
//! `8-oauth-interactive` supplies the production launcher. The seam exists so
//! tests can drive the loopback callback without opening a real browser.

use crate::odbc::auth::AuthError;

/// Open `url` in the system browser.
pub(crate) trait BrowserLauncher: Send + Sync {
    fn launch(&self, url: &str) -> Result<(), AuthError>;
}
