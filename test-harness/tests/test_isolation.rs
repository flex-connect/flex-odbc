//! The shared driver-config fixture isolates connect-time ODBC.INI reads.
//!
//! A machine with a user or system DSN named like one of the conformance
//! connect strings would otherwise resolve and merge it. The fixture points
//! `FLEX_ODBC_ODBCINI_ROOT` at a fresh empty root, and this test proves the
//! driver's resolution sees nothing there and restores the process environment
//! and deletes the root on drop.

#![cfg(windows)]
#![allow(clippy::too_many_lines)]

use flex_odbc::platform::registry::{self, Root};
use flex_odbc::setup_engine::registry::{OdbcIni, Scope};
use flex_odbc_test_support::{DriverConfigFixture, ODBCINI_ROOT_ENV};

#[test]
fn driver_config_fixture_isolates_odbc_ini() {
    assert_eq!(
        flex_odbc_test_support::ODBCINI_ROOT_ENV,
        flex_odbc::setup_engine::registry::ODBCINI_ROOT_ENV
    );

    let prior = std::env::var_os(ODBCINI_ROOT_ENV);

    let fixture = DriverConfigFixture::new();

    let root = std::env::var(ODBCINI_ROOT_ENV).expect("the fixture sets the ODBC.INI root");
    assert!(!root.trim().is_empty());
    assert!(root.starts_with(r"SOFTWARE\FlexOdbcTests\"));
    assert!(
        registry::open(Root::CurrentUser, &root)
            .expect("open the injected root")
            .is_some()
    );

    let ini = OdbcIni::from_env();
    for scope in [Scope::User, Scope::System] {
        assert!(ini.data_sources(scope).expect("data sources").is_empty());
    }
    for name in ["mock", "café", "😀", "{a;b}}}"] {
        for scope in [Scope::User, Scope::System] {
            assert!(ini.read_dsn_in(scope, name).expect("read").is_none());
            assert!(ini.read_dsn(name).expect("read").is_none());
        }
    }
    assert_eq!(ini.resolve("DSN=mock;"), None);

    drop(fixture);
    assert_eq!(std::env::var_os(ODBCINI_ROOT_ENV), prior);
    assert!(
        registry::open(Root::CurrentUser, &root)
            .expect("open")
            .is_none()
    );
}
