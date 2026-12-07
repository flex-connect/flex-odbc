//! Test-only helpers shared by the flex-odbc ABI and harness tests.

use std::cell::RefCell;
use std::ffi::{OsStr, OsString};

/// Saves the prior value of each environment variable on its first mutation
/// and restores every saved variable in reverse order when dropped.
///
/// A panic inside a test body still runs `Drop`, so a failed assertion cannot
/// leak process-global environment into a later test.
pub struct EnvGuard {
    saved: RefCell<Vec<(&'static str, Option<OsString>)>>,
}

impl EnvGuard {
    pub fn new() -> Self {
        Self {
            saved: RefCell::new(Vec::new()),
        }
    }

    /// Record `key`'s prior value once, before the first mutation.
    fn save(&self, key: &'static str) {
        let mut saved = self.saved.borrow_mut();
        if !saved.iter().any(|(saved_key, _)| *saved_key == key) {
            saved.push((key, std::env::var_os(key)));
        }
    }

    /// Set `key`, saving its prior value if this guard has not touched it.
    pub fn set(&self, key: &'static str, value: impl AsRef<OsStr>) {
        self.save(key);
        // SAFETY: tests that share a variable run serially (--test-threads=1),
        // so no other thread reads or writes the process environment.
        unsafe { std::env::set_var(key, value) };
    }

    /// Remove `key`, saving its prior value if this guard has not touched it.
    pub fn remove(&self, key: &'static str) {
        self.save(key);
        // SAFETY: as in `set`.
        unsafe { std::env::remove_var(key) };
    }
}

impl Default for EnvGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (key, value) in self.saved.get_mut().drain(..).rev() {
            // SAFETY: as in `set`.
            unsafe {
                match value {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_then_drop_restores_a_prior_some() {
        const KEY: &str = "FLEX_ODBC_TEST_SUPPORT_SET_SOME";
        // SAFETY: this test owns `KEY`; the crate's tests use distinct names.
        unsafe { std::env::set_var(KEY, "prior") };

        {
            let env = EnvGuard::new();
            env.set(KEY, "during");
            assert_eq!(std::env::var_os(KEY).as_deref(), Some(OsStr::new("during")));
        }

        assert_eq!(std::env::var_os(KEY).as_deref(), Some(OsStr::new("prior")));
        // SAFETY: this test owns `KEY`.
        unsafe { std::env::remove_var(KEY) };
    }

    #[test]
    fn set_then_drop_restores_a_prior_none() {
        const KEY: &str = "FLEX_ODBC_TEST_SUPPORT_SET_NONE";
        // SAFETY: this test owns `KEY`.
        unsafe { std::env::remove_var(KEY) };

        {
            let env = EnvGuard::new();
            env.set(KEY, "during");
            assert!(std::env::var_os(KEY).is_some());
        }

        assert!(std::env::var_os(KEY).is_none());
    }

    #[test]
    fn remove_then_drop_restores_a_prior_value() {
        const KEY: &str = "FLEX_ODBC_TEST_SUPPORT_REMOVE";
        // SAFETY: this test owns `KEY`.
        unsafe { std::env::set_var(KEY, "prior") };

        {
            let env = EnvGuard::new();
            env.remove(KEY);
            assert!(std::env::var_os(KEY).is_none());
        }

        assert_eq!(std::env::var_os(KEY).as_deref(), Some(OsStr::new("prior")));
        // SAFETY: this test owns `KEY`.
        unsafe { std::env::remove_var(KEY) };
    }

    #[test]
    fn a_later_mutation_keeps_the_first_prior_value() {
        const KEY: &str = "FLEX_ODBC_TEST_SUPPORT_REPEAT";
        // SAFETY: this test owns `KEY`.
        unsafe { std::env::set_var(KEY, "prior") };

        {
            let env = EnvGuard::new();
            env.set(KEY, "first");
            env.remove(KEY);
            env.set(KEY, "second");
        }

        assert_eq!(std::env::var_os(KEY).as_deref(), Some(OsStr::new("prior")));
        // SAFETY: this test owns `KEY`.
        unsafe { std::env::remove_var(KEY) };
    }

    #[test]
    fn drop_restores_during_unwinding() {
        const KEY: &str = "FLEX_ODBC_TEST_SUPPORT_UNWIND";
        // SAFETY: this test owns `KEY`.
        unsafe { std::env::remove_var(KEY) };

        let result = std::panic::catch_unwind(|| {
            let env = EnvGuard::new();
            env.set(KEY, "during");
            panic!("unwind so the guard's Drop runs");
        });

        assert!(result.is_err());
        assert!(std::env::var_os(KEY).is_none());
    }
}
