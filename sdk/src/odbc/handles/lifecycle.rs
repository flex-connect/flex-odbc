//! Lifecycle state shared by parent handles.

use std::collections::HashSet;
use std::sync::Mutex;

use super::lock;

/// Lifecycle state of a parent handle.
///
/// `Open` accepts new children, `Closing` has teardown reserved, and `Closed`
/// has completed teardown. Statement execution states (prepared, executing,
/// cursor open) are a separate axis and will be modeled with the statement
/// surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Open,
    Closing,
    Closed,
}

/// Why teardown could not be reserved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseError {
    /// Children are still allocated under the handle.
    ChildrenAllocated,
    /// Teardown has already been reserved.
    AlreadyClosing,
    /// The handle has already been closed.
    AlreadyClosed,
}

/// Lifecycle state and child handles of a parent handle.
///
/// The lock serializes child allocation against teardown, so once teardown is
/// reserved no new child can attach.
pub struct Lifecycle {
    inner: Mutex<LifecycleInner>,
}

struct LifecycleInner {
    state: State,
    children: HashSet<usize>,
}

impl Lifecycle {
    pub(super) fn new() -> Self {
        Self {
            inner: Mutex::new(LifecycleInner {
                state: State::Open,
                children: HashSet::new(),
            }),
        }
    }

    /// Attach a child unless teardown has been reserved.
    pub fn attach(&self, id: usize) -> bool {
        let mut inner = lock(&self.inner);
        if inner.state != State::Open {
            return false;
        }
        inner.children.insert(id);
        true
    }

    /// Detach a child after it has been freed.
    pub fn detach(&self, id: usize) {
        lock(&self.inner).children.remove(&id);
    }

    /// Reserve teardown: `Open` with no children becomes `Closing`.
    pub fn begin_close(&self) -> Result<(), CloseError> {
        let mut inner = lock(&self.inner);
        match inner.state {
            State::Open if !inner.children.is_empty() => Err(CloseError::ChildrenAllocated),
            State::Open => {
                inner.state = State::Closing;
                Ok(())
            }
            State::Closing => Err(CloseError::AlreadyClosing),
            State::Closed => Err(CloseError::AlreadyClosed),
        }
    }

    /// Complete teardown.
    pub fn finish_close(&self) {
        let mut inner = lock(&self.inner);
        if inner.state == State::Closing {
            inner.state = State::Closed;
        }
    }

    /// Whether any child is still allocated.
    pub fn is_empty(&self) -> bool {
        lock(&self.inner).children.is_empty()
    }

    /// Current state. Used by tests.
    #[cfg(test)]
    pub fn state(&self) -> State {
        lock(&self.inner).state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_blocks_teardown_until_detached() {
        let lifecycle = Lifecycle::new();
        assert_eq!(lifecycle.state(), State::Open);
        assert!(lifecycle.attach(1));
        assert_eq!(lifecycle.begin_close(), Err(CloseError::ChildrenAllocated));

        lifecycle.detach(1);
        assert_eq!(lifecycle.begin_close(), Ok(()));
        assert_eq!(lifecycle.state(), State::Closing);
    }

    #[test]
    fn closing_rejects_new_children() {
        let lifecycle = Lifecycle::new();
        assert_eq!(lifecycle.begin_close(), Ok(()));
        assert!(!lifecycle.attach(1));
        assert!(lifecycle.is_empty());

        lifecycle.finish_close();
        assert_eq!(lifecycle.state(), State::Closed);
        assert_eq!(lifecycle.begin_close(), Err(CloseError::AlreadyClosed));
    }

    #[test]
    fn repeated_close_is_reported() {
        let lifecycle = Lifecycle::new();
        assert_eq!(lifecycle.begin_close(), Ok(()));
        assert_eq!(lifecycle.begin_close(), Err(CloseError::AlreadyClosing));
    }
}
