//! The statement's in-flight (`Executing`/`Preparing`) state guard.

use super::Statement;

/// Which in-flight state an [`InFlightGuard`] wraps.
#[derive(Clone, Copy)]
enum InFlightKind {
    Executing,
    Preparing,
}

/// Restores the statement state wrapped by
/// [`Statement::begin_executing_guard`], [`Statement::deferred_executing_guard`],
/// [`Statement::begin_preparing_guard`], or
/// [`Statement::deferred_preparing_guard`]. Dropping an active guard restores
/// the prior state; [`Self::finish`] restores it explicitly and disarms the
/// drop. A deferred guard is inactive until [`Self::activate`].
pub(crate) struct InFlightGuard<'a> {
    statement: &'a Statement,
    kind: InFlightKind,
    active: bool,
}

impl InFlightGuard<'_> {
    /// Wrap the statement state in the guard's in-flight state. Idempotent: an
    /// already active guard is left unchanged, and a failed activation (an
    /// outer guard is already active) leaves this guard inactive.
    pub(crate) fn activate(&mut self) {
        if self.active {
            return;
        }
        let active = match self.kind {
            InFlightKind::Executing => self.statement.begin_executing(),
            InFlightKind::Preparing => self.statement.begin_preparing(),
        };
        self.active = active;
    }

    /// Restore the prior state and disarm the guard.
    pub(crate) fn finish(mut self) {
        self.restore();
    }

    fn restore(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        match self.kind {
            InFlightKind::Executing => {
                self.statement.finish_executing();
            }
            InFlightKind::Preparing => {
                self.statement.finish_preparing();
            }
        }
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.restore();
    }
}

impl Statement {
    /// Wrap the state in `Executing` for the duration of an execute request;
    /// dropping the returned guard restores the prior state. The guard is
    /// inactive when an execute is already in flight.
    #[allow(dead_code)] // used by the guard unit tests.
    pub(crate) fn begin_executing_guard(&self) -> InFlightGuard<'_> {
        let mut guard = self.deferred_executing_guard();
        guard.activate();
        guard
    }

    /// Return an inactive guard that wraps the state in `Executing` only when
    /// [`InFlightGuard::activate`] is called; dropping an active guard restores
    /// the prior state.
    pub(crate) fn deferred_executing_guard(&self) -> InFlightGuard<'_> {
        InFlightGuard {
            statement: self,
            kind: InFlightKind::Executing,
            active: false,
        }
    }

    /// Wrap the state in `Preparing` for the duration of a prepare request;
    /// dropping the returned guard restores the prior state. The guard is
    /// inactive when a prepare is already in flight.
    #[allow(dead_code)] // used by the guard unit tests.
    pub(crate) fn begin_preparing_guard(&self) -> InFlightGuard<'_> {
        let mut guard = self.deferred_preparing_guard();
        guard.activate();
        guard
    }

    /// Return an inactive guard that wraps the state in `Preparing` only when
    /// [`InFlightGuard::activate`] is called; dropping an active guard restores
    /// the prior state.
    pub(crate) fn deferred_preparing_guard(&self) -> InFlightGuard<'_> {
        InFlightGuard {
            statement: self,
            kind: InFlightKind::Preparing,
            active: false,
        }
    }
}
