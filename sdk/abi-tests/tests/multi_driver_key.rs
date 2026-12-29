#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

const SQL_DRIVER_NAME_INFO: u16 = 6;
const SQL_CATALOG_TERM_INFO: u16 = 42;
const SQL_SCROLL_OPTIONS_INFO: u16 = 44;
const SQL_GROUP_BY_INFO: u16 = 88;

const SECOND_KEY: &str = "flex-odbc-alt";

fn mock_sidecar() -> PathBuf {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );
    mock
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

/// A mock forwarder started outside `DriverConfigFixture`, for fixtures whose
/// default key is missing or unusable.
struct ManualForwarder {
    forwarder: GrpcForwarder,
    _trust: Option<DllTrustRootsGuard>,
}

impl ManualForwarder {
    fn start(fixture: &DriverConfigFixture) -> Self {
        let mock = mock_sidecar();
        let command = format!("\"{}\"", mock.display());
        let forwarder = GrpcForwarder::start(&command, fixture.dir(), true)
            .unwrap_or_else(|error| panic!("start the mock forwarder: {error}"));
        let trust = if std::env::var_os("FLEX_ODBC_DLL").is_some() {
            let pem = std::fs::read(forwarder.ca_path()).expect("read the forwarder CA");
            Some(DllTrustRootsGuard::for_environment(&pem).expect("install the test trust roots"))
        } else {
            None
        };
        Self {
            forwarder,
            _trust: trust,
        }
    }

    fn configure(&self, key: &DriverKey) {
        key.set("ProtocolType", "protobuf");
        key.set(
            "TransportEndpoint",
            &format!("https://127.0.0.1:{}", self.forwarder.port()),
        );
        key.set("TransportTlsServerName", "localhost");
        key.set(
            "TransportTokenFile",
            &self.forwarder.token_path().display().to_string(),
        );
    }
}

fn read_report(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn report_lines(path: &Path) -> Vec<String> {
    read_report(path).lines().map(str::to_owned).collect()
}

fn report_has(path: &Path, line: &str) -> bool {
    report_lines(path).iter().any(|entry| entry == line)
}

fn report_count(path: &Path, line: &str) -> usize {
    report_lines(path)
        .iter()
        .filter(|entry| entry.as_str() == line)
        .count()
}

fn report_last_index(path: &Path, line: &str) -> Option<usize> {
    report_lines(path).iter().rposition(|entry| entry == line)
}

fn assert_report_order(path: &Path, expected: &[&str]) {
    let lines = report_lines(path);
    let mut cursor = 0usize;
    for &want in expected {
        let Some(offset) = lines[cursor..].iter().position(|line| line == want) else {
            panic!(
                "report {} lacks {want:?} after line {cursor}: {lines:?}",
                path.display()
            );
        };
        cursor += offset + 1;
    }
}

fn alloc_env(library: &Library) -> SqlHandle {
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let mut env: SqlHandle = std::ptr::null_mut();
    // SAFETY: the output pointer is writable and the input is null.
    assert_eq!(
        unsafe { alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env) },
        SQL_SUCCESS
    );
    env
}

fn alloc_dbc(library: &Library, env: SqlHandle) -> SqlHandle {
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let mut dbc: SqlHandle = std::ptr::null_mut();
    // SAFETY: the output pointer is writable and the environment is live.
    assert_eq!(unsafe { alloc(SQL_HANDLE_DBC, env, &mut dbc) }, SQL_SUCCESS);
    dbc
}

fn free_handle(library: &Library, handle_type: i16, handle: SqlHandle) -> SqlReturn {
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    // SAFETY: the handle is live and its type matches.
    unsafe { free(handle_type, handle) }
}

fn set_env_attr(library: &Library, env: SqlHandle, attribute: i32, value: usize) -> SqlReturn {
    let set: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    // SAFETY: the handle is live and an integer attribute passes the value
    // directly in ValuePtr.
    unsafe { set(env, attribute, value as *mut c_void, 0) }
}

fn set_connect_attr(library: &Library, dbc: SqlHandle, attribute: i32, value: usize) -> SqlReturn {
    let set: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");
    // SAFETY: the handle is live and an integer attribute passes the value
    // directly in ValuePtr.
    unsafe { set(dbc, attribute, value as *mut c_void, 0) }
}

fn get_connect_attr_u32(
    library: &Library,
    dbc: SqlHandle,
    attribute: i32,
) -> (SqlReturn, u32, i32) {
    let get: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttr\0") }.expect("SQLGetConnectAttr");
    let mut value: u32 = u32::MAX;
    let mut length: i32 = -1;
    // SAFETY: the handle is live and the output buffer is a SQLUINTEGER.
    let return_code = unsafe {
        get(
            dbc,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            4,
            &mut length,
        )
    };
    (return_code, value, length)
}

fn disconnect(library: &Library, dbc: SqlHandle) -> SqlReturn {
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    // SAFETY: the handle is live.
    unsafe { disconnect(dbc) }
}

fn get_info_text(library: &Library, dbc: SqlHandle, info_type: u16) -> (SqlReturn, String, i16) {
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let mut buffer = [0u8; 256];
    let mut length: i16 = -1;
    // SAFETY: the handle is live and the output buffer is writable.
    let return_code = unsafe {
        get_info(
            dbc,
            info_type,
            buffer.as_mut_ptr().cast(),
            buffer.len() as i16,
            &mut length,
        )
    };
    let text = if matches!(return_code, SQL_SUCCESS | SQL_SUCCESS_WITH_INFO) {
        let length = (length.max(0) as usize).min(buffer.len());
        String::from_utf8_lossy(&buffer[..length]).into_owned()
    } else {
        String::new()
    };
    (return_code, text, length)
}

fn get_info_u16(library: &Library, dbc: SqlHandle, info_type: u16) -> (SqlReturn, u16, i16) {
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let mut value: u16 = 0;
    let mut length: i16 = -1;
    // SAFETY: the handle is live and the output buffer is a SQLUSMALLINT.
    let return_code = unsafe {
        get_info(
            dbc,
            info_type,
            std::ptr::addr_of_mut!(value).cast(),
            0,
            &mut length,
        )
    };
    (return_code, value, length)
}

fn get_info_u32(library: &Library, dbc: SqlHandle, info_type: u16) -> (SqlReturn, u32, i16) {
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");
    let mut value: u32 = 0;
    let mut length: i16 = -1;
    // SAFETY: the handle is live and the output buffer is a SQLUINTEGER.
    let return_code = unsafe {
        get_info(
            dbc,
            info_type,
            std::ptr::addr_of_mut!(value).cast(),
            0,
            &mut length,
        )
    };
    (return_code, value, length)
}

fn get_function_supported(library: &Library, dbc: SqlHandle, function_id: u16) -> (SqlReturn, u16) {
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
    let mut supported: u16 = 0;
    // SAFETY: the handle is live and the output pointer is writable.
    let return_code = unsafe { get_functions(dbc, function_id, &mut supported) };
    (return_code, supported)
}

fn native_sql(library: &Library, dbc: SqlHandle, input: &str) -> (SqlReturn, String, i32) {
    let native_sql: Symbol<'_, NativeSqlFn> =
        unsafe { library.get(b"SQLNativeSql\0") }.expect("SQLNativeSql");
    let mut text = input.as_bytes().to_vec();
    text.push(0);
    let mut output = vec![0u8; 512];
    let mut length: i32 = -1;
    // SAFETY: the connection is live and the buffers outlive the call.
    let return_code = unsafe {
        native_sql(
            dbc,
            text.as_mut_ptr(),
            input.len() as i32,
            output.as_mut_ptr(),
            output.len() as i32,
            &mut length,
        )
    };
    let text = if matches!(return_code, SQL_SUCCESS | SQL_SUCCESS_WITH_INFO) {
        let length = (length.max(0) as usize).min(output.len());
        String::from_utf8_lossy(&output[..length]).into_owned()
    } else {
        String::new()
    };
    (return_code, text, length)
}

#[test]
fn sqlconnect_dsn_driver_selects_the_second_key() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);
    seed_user_dsn_for("AltDsn", SECOND_KEY, &BTreeMap::new());

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        sql_connect_to(&library, handles.dbc, "AltDsn", "", ""),
        SQL_SUCCESS
    );
    assert_report_order(
        &alt_report,
        &[
            "request hello",
            "request alloc_env",
            "request alloc_connect",
            "request connect",
        ],
    );
    assert!(report_has(&default_report, "request free_connect"));
    free_pair(&library, &handles);
}

#[test]
fn sqldriverconnect_explicit_driver_selects_the_second_key() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};"),),
        SQL_SUCCESS
    );
    assert_report_order(
        &alt_report,
        &[
            "request hello",
            "request alloc_env",
            "request alloc_connect",
            "request connect",
        ],
    );
    assert!(report_has(&default_report, "request free_connect"));
    free_pair(&library, &handles);
}

#[test]
fn sqldriverconnect_blank_driver_uses_the_flex_odbc_fallback() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);
    seed_user_dsn_for("AltDsn", SECOND_KEY, &BTreeMap::new());

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=;DSN=AltDsn;"),
        SQL_SUCCESS
    );
    assert_eq!(report_count(&default_report, "request alloc_connect"), 1);
    assert_eq!(report_count(&default_report, "request connect"), 1);
    assert_eq!(report_count(&default_report, "request free_connect"), 0);
    assert!(read_report(&alt_report).is_empty());
    free_pair(&library, &handles);
}

#[test]
fn sqldriverconnect_dsn_selects_the_second_key() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);
    seed_user_dsn_for("AltDsn", SECOND_KEY, &BTreeMap::new());

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DSN=AltDsn;"),
        SQL_SUCCESS
    );
    assert_report_order(
        &alt_report,
        &[
            "request hello",
            "request alloc_env",
            "request alloc_connect",
            "request connect",
        ],
    );
    assert!(report_has(&default_report, "request free_connect"));
    free_pair(&library, &handles);
}

#[test]
fn two_connections_under_one_environment_use_their_own_keys() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    fixture.set("SqlGetInfo.SQL_CATALOG_TERM", "default-catalog");
    let alt = add_sidecar_key(&fixture, SECOND_KEY);
    alt.set("SqlGetInfo.SQL_CATALOG_TERM", "alt-catalog");
    alt.set("SqlDialect", "postgres");

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    let alt_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(&library, alt_dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );

    let (return_code, default_term, _) =
        get_info_text(&library, handles.dbc, SQL_CATALOG_TERM_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(default_term, "default-catalog");
    let (return_code, alt_term, _) = get_info_text(&library, alt_dbc, SQL_CATALOG_TERM_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(alt_term, "alt-catalog");

    let input = "SELECT {fn UCASE(name)} FROM t";
    let expected = "SELECT UCASE(name) FROM t";
    let (return_code, default_sql, _) = native_sql(&library, handles.dbc, input);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(default_sql, expected);
    let (return_code, alt_sql, _) = native_sql(&library, alt_dbc, input);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(alt_sql, expected);

    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, alt_dbc), SQL_SUCCESS);
    free_pair(&library, &handles);
}

#[test]
fn missing_default_key_does_not_block_a_registered_second_key() {
    let fixture = DriverConfigFixture::empty();
    let env_guard = EnvGuard::new();
    let alt_report = fixture.dir().join("alt-report.log");
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    let manual = ManualForwarder::start(&fixture);
    let alt = fixture.add_driver_key(SECOND_KEY);
    manual.configure(&alt);

    let library = library();
    let handles = alloc_pair(&library);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    assert_report_order(
        &alt_report,
        &[
            "request hello",
            "request alloc_env",
            "request alloc_connect",
            "request connect",
        ],
    );

    let default_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(&library, default_dbc, "DRIVER=flex-odbc;"),
        SQL_ERROR
    );
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, default_dbc), "IM002");
    assert_eq!(
        free_handle(&library, SQL_HANDLE_DBC, default_dbc),
        SQL_SUCCESS
    );
    free_pair(&library, &handles);
}

#[test]
fn config_failed_default_environment_with_empty_input_reports_the_stored_failure() {
    let _fixture = DriverConfigFixture::unusable();
    let library = library();
    let handles = alloc_pair(&library);

    assert_eq!(driver_connect(&library, handles.dbc, ""), SQL_ERROR);
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, handles.dbc), "IM001");
    assert_eq!(sql_connect_to(&library, handles.dbc, "", "", ""), SQL_ERROR);
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, handles.dbc), "IM001");
    free_pair(&library, &handles);
}

#[test]
fn config_failed_default_environment_with_a_valid_second_key_connects() {
    let fixture = DriverConfigFixture::unusable();
    let env_guard = EnvGuard::new();
    let alt_report = fixture.dir().join("alt-report.log");
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    let manual = ManualForwarder::start(&fixture);
    let alt = fixture.add_driver_key(SECOND_KEY);
    manual.configure(&alt);

    let library = library();
    let handles = alloc_pair(&library);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    assert_report_order(
        &alt_report,
        &[
            "request hello",
            "request alloc_env",
            "request alloc_connect",
            "request connect",
        ],
    );

    let default_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(&library, default_dbc, "DRIVER=flex-odbc;"),
        SQL_ERROR
    );
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, default_dbc), "IM001");
    assert_eq!(
        free_handle(&library, SQL_HANDLE_DBC, default_dbc),
        SQL_SUCCESS
    );
    free_pair(&library, &handles);
}

#[test]
fn unusable_second_key_reports_im001() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let alt = fixture.add_driver_key(SECOND_KEY);
    alt.set("ProtocolType", "protobuf");
    alt.set("TransportEndpoint", "http://127.0.0.1:1");

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_ERROR
    );
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, handles.dbc), "IM001");
    assert!(read_report(&alt_report).is_empty());
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    assert!(report_has(&default_report, "request connect"));
    free_pair(&library, &handles);
}

#[test]
fn setup_only_second_key_reports_im002() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let alt = fixture.add_driver_key(SECOND_KEY);
    alt.set(
        "SetupSchema",
        &fixture.dir().join("schema.json").display().to_string(),
    );
    alt.set("SetupProvider", "C:\\setup\\flex_odbc_setup.exe");
    alt.set("SqlGetInfo.SQL_GROUP_BY", "1");

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_ERROR
    );
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, handles.dbc), "IM002");
    assert!(read_report(&alt_report).is_empty());
    free_pair(&library, &handles);
}

#[test]
fn unregistered_second_identifier_falls_back_to_flex_odbc() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    assert_eq!(report_count(&default_report, "request alloc_connect"), 1);
    assert_eq!(report_count(&default_report, "request connect"), 1);
    assert_eq!(report_count(&default_report, "request free_connect"), 0);

    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);
    assert_eq!(
        driver_connect(
            &library,
            handles.dbc,
            "DRIVER=C:\\unregistered\\flex_odbc_alt.dll;",
        ),
        SQL_SUCCESS
    );
    assert_eq!(report_count(&default_report, "request alloc_connect"), 1);
    assert_eq!(report_count(&default_report, "request connect"), 2);
    assert_eq!(report_count(&default_report, "request free_connect"), 0);
    assert!(read_report(&alt_report).is_empty());
    free_pair(&library, &handles);
}

#[test]
fn pre_connect_forwarded_attribute_is_replayed_on_the_second_key() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        set_connect_attr(
            &library,
            handles.dbc,
            SQL_ATTR_ACCESS_MODE,
            SQL_MODE_READ_ONLY
        ),
        SQL_SUCCESS
    );
    assert!(report_has(&default_report, "request set_attribute"));
    let (return_code, value, _) = get_connect_attr_u32(&library, handles.dbc, SQL_ATTR_ACCESS_MODE);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(value, SQL_MODE_READ_ONLY as u32);

    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    assert_report_order(
        &alt_report,
        &[
            "request hello",
            "request alloc_env",
            "request alloc_connect",
            "request set_attribute",
            "request connect",
        ],
    );
    let (return_code, value, _) = get_connect_attr_u32(&library, handles.dbc, SQL_ATTR_ACCESS_MODE);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(value, SQL_MODE_READ_ONLY as u32);
    assert!(report_has(&default_report, "request free_connect"));
    free_pair(&library, &handles);
}

#[test]
fn pre_connect_forwarded_attribute_on_host_only_default_session_fails_and_is_not_replayed() {
    let fixture = DriverConfigFixture::empty();
    let env_guard = EnvGuard::new();
    let alt_report = fixture.dir().join("alt-report.log");
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    let manual = ManualForwarder::start(&fixture);
    let alt = fixture.add_driver_key(SECOND_KEY);
    manual.configure(&alt);

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        set_connect_attr(
            &library,
            handles.dbc,
            SQL_ATTR_ACCESS_MODE,
            SQL_MODE_READ_ONLY
        ),
        SQL_ERROR
    );
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, handles.dbc), "08S01");

    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    assert_report_order(
        &alt_report,
        &[
            "request hello",
            "request alloc_env",
            "request alloc_connect",
            "request connect",
        ],
    );
    assert!(!report_has(&alt_report, "request set_attribute"));
    free_pair(&library, &handles);
}

#[test]
fn sql_driver_name_is_flex_odbc_dll_on_both_keys() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    let alt_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(&library, alt_dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    for dbc in [handles.dbc, alt_dbc] {
        let (return_code, name, length) = get_info_text(&library, dbc, SQL_DRIVER_NAME_INFO);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(name, "flex_odbc.dll");
        assert_eq!(length, 13);
    }
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, alt_dbc), SQL_SUCCESS);
    free_pair(&library, &handles);
}

#[test]
fn sql_driver_name_override_is_per_key() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let alt = add_sidecar_key(&fixture, SECOND_KEY);
    alt.set("SqlGetInfo.SQL_DRIVER_NAME", "alt-driver.dll");

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    let alt_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(&library, alt_dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    let (return_code, default_name, _) = get_info_text(&library, handles.dbc, SQL_DRIVER_NAME_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(default_name, "flex_odbc.dll");
    let (return_code, alt_name, _) = get_info_text(&library, alt_dbc, SQL_DRIVER_NAME_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(alt_name, "alt-driver.dll");
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, alt_dbc), SQL_SUCCESS);
    free_pair(&library, &handles);
}

#[test]
fn sql_dialect_default_is_per_key_and_connection_override_wins() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let alt = add_sidecar_key(&fixture, SECOND_KEY);
    alt.set("SqlDialect", "postgres");

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    let alt_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(&library, alt_dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    let input = "SELECT {fn UCASE(name)} FROM t";
    let expected = "SELECT UCASE(name) FROM t";
    let (return_code, default_sql, _) = native_sql(&library, handles.dbc, input);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(default_sql, expected);
    let (return_code, alt_sql, _) = native_sql(&library, alt_dbc, input);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(alt_sql, expected);

    let alt_override_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(
            &library,
            alt_override_dbc,
            &format!("DRIVER={SECOND_KEY};SqlDialect=tsql;"),
        ),
        SQL_SUCCESS
    );
    let (return_code, sql, _) = native_sql(&library, alt_override_dbc, input);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(sql, expected);

    let default_override_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(
            &library,
            default_override_dbc,
            "DRIVER=flex-odbc;SqlDialect=postgres;",
        ),
        SQL_SUCCESS
    );
    let (return_code, sql, _) = native_sql(&library, default_override_dbc, input);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(sql, expected);

    assert_eq!(
        free_handle(&library, SQL_HANDLE_DBC, default_override_dbc),
        SQL_SUCCESS
    );
    assert_eq!(
        free_handle(&library, SQL_HANDLE_DBC, alt_override_dbc),
        SQL_SUCCESS
    );
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, alt_dbc), SQL_SUCCESS);
    free_pair(&library, &handles);
}

#[test]
fn sql_get_info_override_is_per_key() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    fixture.set("SqlGetInfo.SQL_CATALOG_TERM", "default-catalog");
    fixture.set("SqlGetInfo.SQL_GROUP_BY", "2");
    let alt = add_sidecar_key(&fixture, SECOND_KEY);
    alt.set("SqlGetInfo.SQL_CATALOG_TERM", "alt-catalog");
    alt.set("SqlGetInfo.SQL_GROUP_BY", "4");

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    let alt_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(&library, alt_dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    let (return_code, default_term, _) =
        get_info_text(&library, handles.dbc, SQL_CATALOG_TERM_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(default_term, "default-catalog");
    let (return_code, alt_term, _) = get_info_text(&library, alt_dbc, SQL_CATALOG_TERM_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(alt_term, "alt-catalog");
    let (return_code, default_group, length) =
        get_info_u16(&library, handles.dbc, SQL_GROUP_BY_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(default_group, 2);
    assert_eq!(length, 2);
    let (return_code, alt_group, length) = get_info_u16(&library, alt_dbc, SQL_GROUP_BY_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(alt_group, 4);
    assert_eq!(length, 2);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, alt_dbc), SQL_SUCCESS);
    free_pair(&library, &handles);
}

#[test]
fn two_sidecar_capabilities_differ_per_connection() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);

    let env_guard = EnvGuard::new();
    env_guard.set("MOCK_SIDECAR_MODE", "raw-sql");
    env_guard.remove("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS");
    env_guard.remove("MOCK_SIDECAR_GET_INFO_VALUES");
    env_guard.remove("MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES");
    env_guard.remove("MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED");

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    let (return_code, options, length) =
        get_info_u32(&library, handles.dbc, SQL_SCROLL_OPTIONS_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(options, 0x11);
    assert_eq!(length, 4);
    let (return_code, supported) = get_function_supported(&library, handles.dbc, SQL_API_SQLTABLES);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(supported, SQL_TRUE);
    let input = "SELECT {fn UCASE(name)} FROM t";
    let (return_code, default_sql, _) = native_sql(&library, handles.dbc, input);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(default_sql, input, "raw mode keeps the input unchanged");

    env_guard.set("MOCK_SIDECAR_MODE", "no-static-cursor");
    env_guard.set("MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS", "SQLTABLES");
    let alt_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(&library, alt_dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    let (return_code, options, length) = get_info_u32(&library, alt_dbc, SQL_SCROLL_OPTIONS_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(options, 0x1);
    assert_eq!(length, 4);
    let (return_code, supported) = get_function_supported(&library, alt_dbc, SQL_API_SQLTABLES);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(supported, SQL_FALSE);
    let (return_code, alt_sql, _) = native_sql(&library, alt_dbc, input);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(alt_sql, "SELECT UCASE(name) FROM t");

    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, alt_dbc), SQL_SUCCESS);
    free_pair(&library, &handles);
}

#[test]
fn per_key_hello_advertisement_uses_a_second_mock_sidecar() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);

    let env_guard = EnvGuard::new();
    env_guard.set(
        "MOCK_SIDECAR_GET_INFO_VALUES",
        "SQL_CATALOG_TERM=default-catalog,SQL_GROUP_BY=2",
    );
    env_guard.remove("MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES");
    env_guard.remove("MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED");

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    let (return_code, default_term, _) =
        get_info_text(&library, handles.dbc, SQL_CATALOG_TERM_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(default_term, "default-catalog");
    let (return_code, default_group, _) = get_info_u16(&library, handles.dbc, SQL_GROUP_BY_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(default_group, 2);

    env_guard.set(
        "MOCK_SIDECAR_GET_INFO_VALUES",
        "SQL_CATALOG_TERM=alt-catalog,SQL_GROUP_BY=4",
    );
    let alt_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(&library, alt_dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    let (return_code, alt_term, _) = get_info_text(&library, alt_dbc, SQL_CATALOG_TERM_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(alt_term, "alt-catalog");
    let (return_code, alt_group, _) = get_info_u16(&library, alt_dbc, SQL_GROUP_BY_INFO);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(alt_group, 4);

    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, alt_dbc), SQL_SUCCESS);
    free_pair(&library, &handles);
}

#[test]
fn non_default_session_sends_set_env_attr_with_the_stored_odbc_version() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let env = alloc_env(&library);
    assert_eq!(
        set_env_attr(&library, env, SQL_ATTR_ODBC_VERSION, 2),
        SQL_SUCCESS
    );
    let dbc = alloc_dbc(&library, env);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    assert_report_order(
        &alt_report,
        &[
            "request hello",
            "request alloc_env",
            "request set_env_attr",
            "request alloc_connect",
            "request connect",
        ],
    );
    assert_eq!(report_count(&alt_report, "request set_env_attr"), 1);
    assert_eq!(report_count(&default_report, "request set_env_attr"), 1);
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(&library, SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn rollback_on_failed_alloc_connect_keeps_the_previous_binding() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    env_guard.set("MOCK_SIDECAR_MODE", "die-after-env");
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_ERROR
    );
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, handles.dbc), "08001");
    assert!(report_has(&alt_report, "request hello"));
    assert!(report_has(&alt_report, "request alloc_env"));
    assert_eq!(report_count(&alt_report, "request alloc_connect"), 0);
    assert_eq!(report_count(&alt_report, "request connect"), 0);
    assert_eq!(report_count(&default_report, "request alloc_connect"), 1);
    assert_eq!(report_count(&default_report, "request connect"), 0);
    assert_eq!(report_count(&default_report, "request free_connect"), 0);

    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    assert_eq!(report_count(&default_report, "request alloc_connect"), 1);
    assert_eq!(report_count(&default_report, "request connect"), 1);
    assert_eq!(report_count(&default_report, "request free_connect"), 0);
    free_pair(&library, &handles);
}

#[test]
fn replay_rejection_fails_connect_and_leaves_the_dbc_bound_to_the_resolved_session() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        set_connect_attr(
            &library,
            handles.dbc,
            SQL_ATTR_ACCESS_MODE,
            SQL_MODE_READ_ONLY
        ),
        SQL_SUCCESS
    );
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    env_guard.set("MOCK_SIDECAR_MODE", "set-attribute-fail");
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "HY024");
    env_guard.set("MOCK_SIDECAR_MESSAGE", "replay rejected");
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_ERROR
    );
    assert_eq!(diag_state(&library, SQL_HANDLE_DBC, handles.dbc), "HY024");
    assert!(diag_message(&library, SQL_HANDLE_DBC, handles.dbc).contains("replay rejected"));
    assert_report_order(
        &alt_report,
        &[
            "request hello",
            "request alloc_env",
            "request alloc_connect",
            "request set_attribute",
        ],
    );
    assert_eq!(report_count(&alt_report, "request connect"), 0);
    assert!(report_has(&default_report, "request free_connect"));

    let (return_code, value, _) = get_connect_attr_u32(&library, handles.dbc, SQL_ATTR_ACCESS_MODE);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(value, 0);
    assert!(report_has(&alt_report, "request get_attribute"));
    free_pair(&library, &handles);
}

#[test]
fn reconnect_to_the_default_key_rebinds_and_replays() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        set_connect_attr(
            &library,
            handles.dbc,
            SQL_ATTR_ACCESS_MODE,
            SQL_MODE_READ_ONLY
        ),
        SQL_SUCCESS
    );
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    assert_eq!(
        driver_connect(&library, handles.dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    assert_eq!(report_count(&default_report, "request alloc_connect"), 1);
    assert_eq!(report_count(&default_report, "request set_attribute"), 1);
    assert_eq!(report_count(&default_report, "request connect"), 0);
    assert_eq!(report_count(&default_report, "request free_connect"), 1);

    assert_eq!(disconnect(&library, handles.dbc), SQL_SUCCESS);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    assert_eq!(report_count(&default_report, "request alloc_connect"), 2);
    assert_eq!(report_count(&default_report, "request set_attribute"), 2);
    assert_eq!(report_count(&default_report, "request connect"), 1);
    assert_eq!(report_count(&default_report, "request free_connect"), 1);
    let last_alloc = report_last_index(&default_report, "request alloc_connect")
        .expect("the default session allocated a connection");
    let last_set = report_last_index(&default_report, "request set_attribute")
        .expect("the default session replayed the attribute");
    let last_connect = report_last_index(&default_report, "request connect")
        .expect("the default session connected");
    assert!(last_alloc < last_set);
    assert!(last_set < last_connect);
    assert_eq!(report_count(&alt_report, "request free_connect"), 1);

    let (return_code, value, _) = get_connect_attr_u32(&library, handles.dbc, SQL_ATTR_ACCESS_MODE);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(value, SQL_MODE_READ_ONLY as u32);
    free_pair(&library, &handles);
}

#[test]
fn environment_free_sends_free_env_on_every_session() {
    let mock = mock_sidecar();
    let fixture = DriverConfigFixture::with_sidecar(mock.as_path());
    let _alt = add_sidecar_key(&fixture, SECOND_KEY);

    let env_guard = EnvGuard::new();
    let default_report = fixture.dir().join("default-report.log");
    let alt_report = fixture.dir().join("alt-report.log");
    let default_text = default_report.to_str().expect("report path").to_owned();
    let alt_text = alt_report.to_str().expect("report path").to_owned();
    env_guard.set("MOCK_SIDECAR_REPORT", &default_text);

    let library = library();
    let handles = alloc_pair(&library);
    assert_eq!(
        driver_connect(&library, handles.dbc, "DRIVER=flex-odbc;"),
        SQL_SUCCESS
    );
    env_guard.set("MOCK_SIDECAR_REPORT", &alt_text);
    let alt_dbc = alloc_dbc(&library, handles.env);
    assert_eq!(
        driver_connect(&library, alt_dbc, &format!("DRIVER={SECOND_KEY};")),
        SQL_SUCCESS
    );
    assert_eq!(
        free_handle(&library, SQL_HANDLE_DBC, handles.dbc),
        SQL_SUCCESS
    );
    assert_eq!(free_handle(&library, SQL_HANDLE_DBC, alt_dbc), SQL_SUCCESS);
    assert_eq!(
        free_handle(&library, SQL_HANDLE_ENV, handles.env),
        SQL_SUCCESS
    );
    wait_for_report(&default_report, "request free_env", Duration::from_secs(2));
    wait_for_report(&alt_report, "request free_env", Duration::from_secs(2));
}
