//! Process-global token-cache test seams, the per-environment seam set, and
//! the clocks they drive.

#[cfg(any(test, feature = "test-seams"))]
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::oauth::browser::BrowserLauncher;
#[cfg(any(test, feature = "test-seams"))]
use crate::oauth::browser::ScriptedBrowser;
use crate::oauth::device::{DeviceCodeClock, DeviceCodePresenter};
#[cfg(any(test, feature = "test-seams"))]
use crate::oauth::device::{ScriptedDeviceCodeClock, ScriptedDeviceCodePresenter};
#[cfg(any(test, feature = "test-seams"))]
use crate::oauth::discovery::ScriptedDiscoveryClock;
#[cfg(any(test, feature = "test-seams"))]
use crate::oauth::http::ScriptedTransport;
use crate::oauth::http::{HttpPolicy, HttpTransport};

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
#[cfg(any(test, feature = "test-seams"))]
static SCRIPTED_TOKEN_CLOCK: Mutex<Option<Arc<ScriptedTokenClock>>> = Mutex::new(None);

/// Install a scripted token clock and return a handle the caller keeps to
/// advance it.
#[cfg(any(test, feature = "test-seams"))]
pub fn install_scripted_token_clock(now: u64) -> Arc<ScriptedTokenClock> {
    let clock = Arc::new(ScriptedTokenClock::new(now));
    *SCRIPTED_TOKEN_CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&clock));
    clock
}

/// Remove and return the installed scripted token clock, if any.
#[cfg(any(test, feature = "test-seams"))]
pub fn take_scripted_token_clock() -> Option<Arc<ScriptedTokenClock>> {
    SCRIPTED_TOKEN_CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

/// Test seam: clear the process-global in-memory token cache tier so the next
/// acquisition goes through the protected store.
#[cfg(any(test, feature = "test-seams"))]
pub fn clear_token_cache() {
    crate::oauth::cache::TokenCache::global().clear();
}

/// The installed scripted token clock, captured into an environment's seams.
#[cfg(any(test, feature = "test-seams"))]
pub(crate) fn installed_token_clock() -> Option<Arc<ScriptedTokenClock>> {
    SCRIPTED_TOKEN_CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// The per-environment seam set: the installed OAuth2 seam accessors captured
/// when the environment was allocated, or the system implementations.
#[derive(Clone, Default)]
pub(crate) struct Seams {
    #[cfg(any(test, feature = "test-seams"))]
    transport: Option<fn() -> Option<Arc<ScriptedTransport>>>,
    #[cfg(any(test, feature = "test-seams"))]
    browser: Option<fn() -> Option<Arc<ScriptedBrowser>>>,
    #[cfg(any(test, feature = "test-seams"))]
    presenter: Option<fn() -> Option<Arc<ScriptedDeviceCodePresenter>>>,
    #[cfg(any(test, feature = "test-seams"))]
    device_clock: Option<fn() -> Option<Arc<ScriptedDeviceCodeClock>>>,
    #[cfg(any(test, feature = "test-seams"))]
    discovery_clock: Option<fn() -> Option<Arc<ScriptedDiscoveryClock>>>,
    #[cfg(any(test, feature = "test-seams"))]
    token_clock: Option<fn() -> Option<Arc<ScriptedTokenClock>>>,
}

impl Seams {
    /// Capture the installed scripted seam accessors (tests and the
    /// conformance harness); production gets the system implementations.
    #[cfg(any(test, feature = "test-seams"))]
    pub(crate) fn capture() -> Self {
        Self {
            transport: Some(crate::oauth::http::installed_transport),
            browser: Some(crate::oauth::browser::installed_browser),
            presenter: Some(crate::oauth::device::installed_presenter),
            device_clock: Some(crate::oauth::device::installed_clock),
            discovery_clock: Some(crate::oauth::discovery::installed_clock),
            token_clock: Some(installed_token_clock),
        }
    }

    #[cfg(not(any(test, feature = "test-seams")))]
    pub(crate) fn capture() -> Self {
        Self::default()
    }

    pub(crate) fn transport(&self, policy: &HttpPolicy) -> Box<dyn HttpTransport> {
        #[cfg(any(test, feature = "test-seams"))]
        let scripted = self.transport.and_then(|installed| installed());
        #[cfg(not(any(test, feature = "test-seams")))]
        let scripted = None;
        crate::oauth::http::transport_with(policy, scripted)
    }

    pub(crate) fn browser_launcher(&self) -> Box<dyn BrowserLauncher> {
        #[cfg(any(test, feature = "test-seams"))]
        let scripted = self.browser.and_then(|installed| installed());
        #[cfg(not(any(test, feature = "test-seams")))]
        let scripted = None;
        crate::oauth::browser::launcher_with(scripted)
    }

    pub(crate) fn device_code_presenter(&self) -> Box<dyn DeviceCodePresenter> {
        #[cfg(any(test, feature = "test-seams"))]
        let scripted = self.presenter.and_then(|installed| installed());
        #[cfg(not(any(test, feature = "test-seams")))]
        let scripted = None;
        crate::oauth::device::presenter_with(scripted)
    }

    pub(crate) fn device_code_clock(&self) -> Option<Box<dyn DeviceCodeClock>> {
        #[cfg(any(test, feature = "test-seams"))]
        let scripted = self.device_clock.and_then(|installed| installed());
        #[cfg(not(any(test, feature = "test-seams")))]
        let scripted = None;
        crate::oauth::device::clock_with(scripted)
    }

    #[cfg(any(test, feature = "test-seams"))]
    pub(crate) fn discovery_now(&self) -> Duration {
        if let Some(clock) = self.discovery_clock.and_then(|installed| installed()) {
            return clock.now();
        }
        system_discovery_now()
    }

    #[cfg(not(any(test, feature = "test-seams")))]
    pub(crate) fn discovery_now(&self) -> Duration {
        system_discovery_now()
    }

    #[cfg(any(test, feature = "test-seams"))]
    pub(crate) fn unix_now(&self) -> u64 {
        if let Some(clock) = self.token_clock.and_then(|installed| installed()) {
            return clock.now();
        }
        system_unix_now()
    }

    #[cfg(not(any(test, feature = "test-seams")))]
    pub(crate) fn unix_now(&self) -> u64 {
        system_unix_now()
    }
}

fn system_discovery_now() -> Duration {
    static ORIGIN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed()
}

fn system_unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}
