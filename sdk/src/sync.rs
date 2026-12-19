//! Poison-recovering synchronization helpers.
//!
//! A panic while a lock is held poisons the lock. The host recovers the inner
//! value instead of propagating the panic across the FFI boundary, so every
//! lock acquisition goes through these helpers.

use std::sync::{
    Condvar, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard, WaitTimeoutResult,
};
use std::time::Duration;

/// Lock a mutex, recovering from poisoning instead of panicking.
pub(crate) trait MutexExt<T> {
    /// Acquire the mutex, ignoring poisoning.
    fn lock_recover(&self) -> MutexGuard<'_, T>;
}

#[allow(clippy::disallowed_methods)]
impl<T> MutexExt<T> for Mutex<T> {
    fn lock_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Read or write an `RwLock`, recovering from poisoning instead of panicking.
pub(crate) trait RwLockExt<T> {
    /// Acquire a shared read guard, ignoring poisoning.
    fn read_recover(&self) -> RwLockReadGuard<'_, T>;
    /// Acquire an exclusive write guard, ignoring poisoning.
    fn write_recover(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T> RwLockExt<T> for RwLock<T> {
    fn read_recover(&self) -> RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write_recover(&self) -> RwLockWriteGuard<'_, T> {
        self.write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Wait on a condition variable, recovering from poisoning instead of panicking.
pub(crate) trait CondvarExt {
    /// Wait for a notification, ignoring poisoning.
    fn wait_recover<'a, T>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T>;
    /// Wait for a notification with a timeout, ignoring poisoning.
    fn wait_timeout_recover<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult);
}

impl CondvarExt for Condvar {
    fn wait_recover<'a, T>(&self, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
        self.wait(guard)
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn wait_timeout_recover<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        timeout: Duration,
    ) -> (MutexGuard<'a, T>, WaitTimeoutResult) {
        self.wait_timeout(guard, timeout)
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
