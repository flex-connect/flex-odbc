//! Process-global token-cache test seams and the clock they drive.

use std::sync::{Arc, Mutex};

/// A deterministic Unix-seconds clock for the token cache (test seam).
///
/// The 60-second reuse margin, expiry, refresh-token rotation, and the
/// protected store's 30-day cap all use this clock, so no test sleeps.
pub struct ScriptedTokenClock {
    now: Mutex<u64>,
}

impl ScriptedTokenClock {
    pub fn new(now: u64) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }

    /// Set the current Unix seconds.
    pub fn set(&self, now: u64) {
        *self
            .now
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = now;
    }

    /// Advance the current Unix seconds.
    pub fn advance(&self, seconds: u64) {
        let mut now = self
            .now
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *now = now.saturating_add(seconds);
    }

    pub fn now(&self) -> u64 {
        *self
            .now
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Test seam: the clock the token cache uses instead of the system clock.
static SCRIPTED_TOKEN_CLOCK: Mutex<Option<Arc<ScriptedTokenClock>>> = Mutex::new(None);

/// Install a scripted token clock and return a handle the caller keeps to
/// advance it.
pub fn install_scripted_token_clock(now: u64) -> Arc<ScriptedTokenClock> {
    let clock = Arc::new(ScriptedTokenClock::new(now));
    *SCRIPTED_TOKEN_CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&clock));
    clock
}

/// Remove and return the installed scripted token clock, if any.
pub fn take_scripted_token_clock() -> Option<Arc<ScriptedTokenClock>> {
    SCRIPTED_TOKEN_CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

/// Test seam: clear the process-global in-memory token cache tier so the next
/// acquisition goes through the protected store.
pub fn clear_token_cache() {
    crate::oauth::cache::TokenCache::global().clear();
}

pub(crate) fn unix_now() -> u64 {
    if let Some(clock) = SCRIPTED_TOKEN_CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
    {
        return clock.now();
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}
