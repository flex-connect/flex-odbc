//! Poison-recovering synchronization helpers.
//!
//! A panic while a lock is held poisons the lock. The host recovers the inner
//! value instead of propagating the panic across the FFI boundary, so every
//! lock acquisition goes through these helpers. A recovered poison is reported
//! on the current thread ([`take_poison_recovered`]) so the FFI firewall poisons
//! the handle instead of reusing possibly inconsistent state (FFI009-assert-unwind-safe-poison-locks).

use std::cell::Cell;
use std::sync::{
    Condvar, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard, WaitTimeoutResult,
};
use std::time::Duration;

thread_local! {
    /// Whether the current thread recovered from a poisoned lock since the
    /// last firewall check.
    static POISON_RECOVERED: Cell<bool> = const { Cell::new(false) };
}

/// Report and clear whether a lock poison was recovered on this thread.
pub(crate) fn take_poison_recovered() -> bool {
    POISON_RECOVERED.with(|flag| flag.replace(false))
}

/// Whether a lock poison was recovered on this thread since the last check,
/// without clearing the flag.
pub(crate) fn poison_recovered() -> bool {
    POISON_RECOVERED.with(Cell::get)
}

/// Record that a lock poison was recovered on this thread.
fn mark_poison_recovered() {
    POISON_RECOVERED.with(|flag| flag.set(true));
}

/// Lock a mutex, recovering from poisoning instead of panicking.
pub(crate) trait MutexExt<T> {
    /// Acquire the mutex, reporting a recovered poison.
    fn lock_recover(&self) -> MutexGuard<'_, T>;
}

#[allow(clippy::disallowed_methods)]
impl<T> MutexExt<T> for Mutex<T> {
    fn lock_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| {
            mark_poison_recovered();
            poisoned.into_inner()
        })
    }
}

/// Read or write an `RwLock`, recovering from poisoning instead of panicking.
pub(crate) trait RwLockExt<T> {
    /// Acquire a shared read guard, reporting a recovered poison.
    fn read_recover(&self) -> RwLockReadGuard<'_, T>;
    /// Acquire an exclusive write guard, reporting a recovered poison.
    fn write_recover(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T> RwLockExt<T> for RwLock<T> {
    fn read_recover(&self) -> RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(|poisoned| {
            mark_poison_recovered();
            poisoned.into_inner()
        })
    }

    fn write_recover(&self) -> RwLockWriteGuard<'_, T> {
        self.write().unwrap_or_else(|poisoned| {
            mark_poison_recovered();
            poisoned.into_inner()
        })
    }
}

/// Wait on a condition variable, recovering from poisoning instead of panicking.
pub(crate) trait CondvarExt {
    /// Wait for a notification, reporting a recovered poison.
    fn wait_recover<'a, T>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T>;
    /// Wait for a notification with a timeout, reporting a recovered poison.
    fn wait_timeout_recover<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult);
}

impl CondvarExt for Condvar {
    fn wait_recover<'a, T>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
        self.wait(guard).unwrap_or_else(|poisoned| {
            mark_poison_recovered();
            poisoned.into_inner()
        })
    }

    fn wait_timeout_recover<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult) {
        self.wait_timeout(guard, timeout)
            .unwrap_or_else(|poisoned| {
                mark_poison_recovered();
                poisoned.into_inner()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_poison_recovered_reports_once_and_clears() {
        let _ = take_poison_recovered();
        let mutex = Mutex::new(0);
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _guard = mutex.lock_recover();
                panic!("poison the mutex");
            }))
            .is_err()
        );
        let value = *mutex.lock_recover();
        assert_eq!(value, 0);
        assert!(take_poison_recovered());
        assert!(!take_poison_recovered());
    }
}
