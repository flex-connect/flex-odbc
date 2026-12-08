//! `EnvGuard` behavior.

use std::ffi::OsStr;

use flex_odbc_test_support::EnvGuard;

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
