//! The OAuth2 access token one open connection holds.

use std::fmt;

#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};

use flex_odbc_proto::OAuth2Auth;
use zeroize::Zeroize;

/// The access token a sample backend keeps for one open connection. The wire
/// carries an access token only; no refresh token or secret is held.
#[derive(Default)]
pub struct HeldToken {
    access_token: String,
    token_type: String,
    expires_at_unix_seconds: i64,
    scope: String,
    issuer: String,
    #[cfg(test)]
    pub(crate) zeroize_probe: Option<Arc<AtomicBool>>,
}

impl HeldToken {
    /// Replace every held field with the received material, zeroizing the
    /// previous copy first.
    pub fn replace(&mut self, auth: &OAuth2Auth) {
        self.clear();
        self.access_token.clone_from(&auth.access_token);
        self.token_type.clone_from(&auth.token_type);
        self.expires_at_unix_seconds = auth.expires_at_unix_seconds;
        self.scope.clone_from(&auth.scope);
        self.issuer.clone_from(&auth.issuer);
    }

    /// Zeroize every held field.
    pub fn clear(&mut self) {
        self.access_token.zeroize();
        self.token_type.zeroize();
        self.scope.zeroize();
        self.issuer.zeroize();
        self.expires_at_unix_seconds = 0;
        #[cfg(test)]
        if let Some(probe) = self.zeroize_probe.take() {
            probe.store(true, Ordering::SeqCst);
        }
    }

    #[cfg(test)]
    pub(crate) fn access_token(&self) -> &str {
        &self.access_token
    }
}

impl Drop for HeldToken {
    fn drop(&mut self) {
        self.clear();
    }
}

impl fmt::Debug for HeldToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HeldToken")
            .field("access_token", &"***")
            .field("token_type", &self.token_type)
            .field("expires_at_unix_seconds", &self.expires_at_unix_seconds)
            .field("scope", &self.scope)
            .field("issuer", &self.issuer)
            .finish()
    }
}
