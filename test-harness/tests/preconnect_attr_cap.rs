//! Red behavioral fixture for the MEM006-preconnect-attributes-growth pre-connect attribute retention cap spec
//! (`docs/test-specs/phase-0/refactor-m6-preconnect-attr-cap.md`).
//!
//! The host records each successful forwarded `SQLSetConnectAttr` while the DBC
//! is not connected and replays the record when the DBC binds to a non-default
//! session. The fix deduplicates the record by attribute (latest value wins,
//! distinct attributes keep their relative order). The first test fails on the
//! current tree: a repeated pre-connect set for one attribute replays twice.
//! The other two pin distinct-attribute replay and reconnect replay.

#![allow(clippy::expect_used)]
#![allow(clippy::panic)]

use std::path::{Path, PathBuf};

use flex_odbc::ipc::trust_roots::TrustRootsGuard;
use flex_odbc_test_harness::*;
use flex_odbc_test_support::{DriverConfigFixture, DriverKey, EnvGuard};

const ALT_KEY: &str = "flex-odbc-alt";

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

/// A second driver key under `fixture` pointing at the fixture's sidecar.
fn add_sidecar_key(fixture: &DriverConfigFixture, name: &str) -> DriverKey {
    let key = fixture.add_driver_key(name);
    let endpoint = fixture
        .get("TransportEndpoint")
        .expect("the default key has an endpoint");
    let server_name = fixture
        .get("TransportTlsServerName")
        .expect("the default key has a server name");
    let token = fixture
        .get("TransportTokenFile")
        .expect("the default key has a token file");
    key.set("ProtocolType", "protobuf");
    key.set("TransportEndpoint", &endpoint);
    key.set("TransportTlsServerName", &server_name);
    key.set("TransportTokenFile", &token);
    key
}

struct Fixture {
    _env: EnvGuard,
    _config: DriverConfigFixture,
    _roots: Option<TrustRootsGuard>,
    report: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let config = DriverConfigFixture::with_sidecar(mock());
        let _alt = add_sidecar_key(&config, ALT_KEY);
        let roots = config.server_certificate().map(|path| {
            let pem = std::fs::read(path).expect("read the fixture certificate");
            TrustRootsGuard::install(&pem).expect("install the test trust roots")
        });
        let env = EnvGuard::new();
        let report = config.dir().join("report.txt");
        env.set("MOCK_SIDECAR_REPORT", &report);
        env.remove("MOCK_SIDECAR_MODE");
        env.remove("MOCK_SIDECAR_SQLSTATE");
        env.remove("MOCK_SIDECAR_MESSAGE");
        Self {
            _env: env,
            _config: config,
            _roots: roots,
            report,
        }
    }

    fn report(&self) -> String {
        std::fs::read_to_string(&self.report).unwrap_or_default()
    }
}

fn set_attribute(dbc: SQLHDBC, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the connection handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetConnectAttr(dbc, attribute, value as SQLPOINTER, 0) }
}

fn get_uinteger(dbc: SQLHDBC, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live and the output buffer is a
    // SQLUINTEGER, the width these attributes use.
    let return_code = unsafe {
        SQLGetConnectAttr(
            dbc,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLUINTEGER>() as SQLINTEGER,
            &mut length,
        )
    };
    (return_code, value)
}

fn connect(dbc: SQLHDBC, connection_string: &str) -> SQLRETURN {
    let mut input = connection_string.as_bytes().to_vec();
    input.push(0);
    let mut out = [0u8; 128];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut out);
    return_code
}

/// The number of `set_attribute` frames between the last `alloc_connect` and
/// the next `connect`: the pre-connect attributes replayed on that bind.
fn replayed_set_attribute_count(report: &str) -> usize {
    let lines: Vec<&str> = report.lines().collect();
    let alloc_connect = lines
        .iter()
        .rposition(|line| *line == "request alloc_connect")
        .expect("an alloc_connect frame");
    let connect = lines[alloc_connect + 1..]
        .iter()
        .position(|line| *line == "request connect")
        .map(|offset| alloc_connect + 1 + offset)
        .expect("a connect frame after the last alloc_connect");
    lines[alloc_connect + 1..connect]
        .iter()
        .filter(|line| **line == "request set_attribute")
        .count()
}

fn finish(env: SQLHENV, dbc: SQLHDBC) {
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn pre_connect_duplicate_attribute_replays_once_with_latest_value() {
    let fixture = Fixture::new();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_ONLY),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_WRITE),
        SQL_SUCCESS
    );
    assert_eq!(
        connect(dbc, &format!("DRIVER={ALT_KEY};")),
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = fixture.report();
    assert_eq!(
        replayed_set_attribute_count(&report),
        1,
        "a repeated pre-connect attribute replays once: {report:?}"
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_WRITE as SQLUINTEGER)
    );
    finish(env, dbc);
}

#[test]
fn distinct_pre_connect_attributes_all_replay_once() {
    let fixture = Fixture::new();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_ONLY),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(dbc, SQL_ATTR_LOGIN_TIMEOUT, 30), SQL_SUCCESS);
    assert_eq!(
        connect(dbc, &format!("DRIVER={ALT_KEY};")),
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = fixture.report();
    assert_eq!(
        replayed_set_attribute_count(&report),
        2,
        "two distinct attributes replay once each: {report:?}"
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_ONLY as SQLUINTEGER)
    );
    assert_eq!(get_uinteger(dbc, SQL_ATTR_LOGIN_TIMEOUT), (SQL_SUCCESS, 30));
    finish(env, dbc);
}

#[test]
fn reconnect_to_default_key_replays_retained_pre_connect_attribute() {
    let fixture = Fixture::new();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_ONLY),
        SQL_SUCCESS
    );
    assert_eq!(
        connect(dbc, &format!("DRIVER={ALT_KEY};")),
        SQL_SUCCESS,
        "connect alt: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = fixture.report();
    assert_eq!(
        replayed_set_attribute_count(&report),
        1,
        "the alt bind replays once: {report:?}"
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        connect(dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS,
        "connect default: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let report = fixture.report();
    assert_eq!(
        replayed_set_attribute_count(&report),
        1,
        "the default reconnect replays the retained record once: {report:?}"
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_ONLY as SQLUINTEGER)
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
