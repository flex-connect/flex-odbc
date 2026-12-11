//! Cooperative cancellation observed while the backend scans source and page
//! rows.

use std::fmt;
use std::sync::Arc;

/// A cancellation check the backend consults between rows.
///
/// [`flex_odbc_server::CancelToken`] implements it for a real call; a unit test
/// can implement it with a counting double.
pub trait CancelCheck: Send + Sync {
    fn is_cancelled(&self) -> bool;
}

impl CancelCheck for flex_odbc_server::CancelToken {
    fn is_cancelled(&self) -> bool {
        flex_odbc_server::CancelToken::is_cancelled(self)
    }
}

/// The check in effect for one call. The default is never cancelled, so a
/// caller that does not route a token keeps the interactive behavior.
#[derive(Clone, Default)]
pub struct CancelFlag {
    check: Option<Arc<dyn CancelCheck>>,
}

impl CancelFlag {
    /// Observe `check` between rows.
    pub fn new(check: Arc<dyn CancelCheck>) -> Self {
        Self { check: Some(check) }
    }

    /// Whether the current call was cancelled.
    pub fn is_cancelled(&self) -> bool {
        self.check
            .as_ref()
            .is_some_and(|check| check.is_cancelled())
    }
}

impl fmt::Debug for CancelFlag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CancelFlag")
            .field("observed", &self.check.is_some())
            .finish()
    }
}
