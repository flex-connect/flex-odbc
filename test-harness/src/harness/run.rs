use crate::*;
use flex_odbc::odbc::convert::types::SQL_VARCHAR;
use flex_odbc::platform::{decode_ansi, encode_ansi};
use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

/// Which SDK surface the harness drives.
#[derive(Clone, Debug)]
pub enum DriverMode {
    /// The linked SDK library (rlib).
    Library,
    /// A built driver DLL loaded at runtime.
    Dll(PathBuf),
}

impl DriverMode {
    /// The driver for this mode, shared by the CLI's lifecycle and replay runs.
    pub fn driver(&self) -> Result<Box<dyn DriverApi>, String> {
        match self {
            Self::Library => Ok(Box::new(LibraryDriver::default())),
            Self::Dll(path) => Ok(Box::new(DllDriver::load(path)?)),
        }
    }
}

/// Run the full lifecycle against each command and report per-sidecar results.
pub fn run_commands(mode: &DriverMode, commands: &[String]) -> Vec<(String, Result<(), String>)> {
    let driver = match mode.driver() {
        Ok(driver) => driver,
        Err(error) => {
            return commands
                .iter()
                .map(|command| (command.clone(), Err(error.clone())))
                .collect();
        }
    };

    commands
        .iter()
        .map(|command| {
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                let config = SidecarConfig::from_command(command);
                run_ok_path(
                    driver.as_ref(),
                    &config,
                    Expectations {
                        report: false,
                        pidfile: false,
                        mock: true,
                    },
                );
            }));
            (
                command.clone(),
                outcome.map_err(|payload| panic_message(payload.as_ref())),
            )
        })
        .collect()
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic".to_owned()
    }
}
#[cfg(windows)]
pub fn process_exited(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    const WAIT_OBJECT_0: u32 = 0;

    // SAFETY: the pid came from the sidecar's own pid file.
    let handle = unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return true;
    }

    // SAFETY: `handle` is a valid process handle with SYNCHRONIZE access.
    let wait = unsafe { WaitForSingleObject(handle, 0) };
    // SAFETY: `handle` is valid and owned here.
    unsafe { CloseHandle(handle) };
    wait == WAIT_OBJECT_0
}

#[cfg(not(windows))]
pub fn process_exited(_pid: u32) -> bool {
    true
}

// -------------------------------------------------------------------------
// Shared lifecycle scenario
// -------------------------------------------------------------------------

/// Redact a connection string the way the mock's report does: secret values
/// become `***` while keys and separators stay unchanged.
pub(crate) fn redact_connection_string(text: &str) -> String {
    const SECRET_KEYS: [&str; 7] = [
        "PWD",
        "OAuth2ClientSecret",
        "OAuth2AccessToken",
        "OAuth2RefreshToken",
        "AccessToken",
        "ApiKey",
        "CertificatePassword",
    ];
    fn redact_segment(segment: &str) -> String {
        let Some((key, _)) = segment.split_once('=') else {
            return segment.to_owned();
        };
        let key = key.trim();
        if SECRET_KEYS
            .iter()
            .any(|secret| key.eq_ignore_ascii_case(secret))
        {
            format!("{key}=***")
        } else {
            segment.to_owned()
        }
    }
    let mut out = String::new();
    let mut segment = String::new();
    let mut in_braces = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '{' if !in_braces => {
                // The host grammar starts a braced value at `{`; a `{` inside
                // braces is a literal character.
                in_braces = true;
                segment.push(character);
            }
            '}' if in_braces && characters.peek() == Some(&'}') => {
                // `}}` inside braces is an escaped literal `}` and does not
                // close the braced value.
                segment.push('}');
                segment.push('}');
                characters.next();
            }
            '}' if in_braces => {
                in_braces = false;
                segment.push(character);
            }
            ';' if !in_braces => {
                out.push_str(&redact_segment(&segment));
                out.push(';');
                segment.clear();
            }
            _ => segment.push(character),
        }
    }
    out.push_str(&redact_segment(&segment));
    out
}

fn connection_string_bytes(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn optional_connection_string(value: Option<&str>) -> Option<Vec<u8>> {
    value.map(connection_string_bytes)
}
/// Exercise the operations every sidecar must implement.
///
/// Allocates an environment (spawning the sidecar), sets the ODBC version,
/// allocates two connections that share the process, connects/disconnects, and
/// frees everything. Sidecar-specific expectations (report file, pid file) are
/// opt-in because the demo samples do not implement them. Mock-shaped
/// assertions apply only when [`Expectations::mock`] is set; a real driver
/// accepts warnings and a completed connection string instead.
pub fn run_ok_path<C: LifecycleConfig>(
    driver: &dyn DriverApi,
    config: &C,
    expectations: Expectations,
) {
    let (alloc_return, env) = driver.alloc_env();
    assert_eq!(
        alloc_return, SQL_SUCCESS,
        "SQLAllocHandle(ENV) failed; is the sidecar built and configured?"
    );
    let pid = if expectations.pidfile {
        Some(config.read_pid())
    } else {
        None
    };

    assert_eq!(
        driver.set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_SUCCESS,
        "SQLSetEnvAttr failed"
    );

    let (dbc1_return, dbc1) = driver.alloc_connect(env);
    assert_eq!(dbc1_return, SQL_SUCCESS, "SQLAllocHandle(DBC 1) failed");
    let (dbc2_return, dbc2) = driver.alloc_connect(env);
    assert_eq!(dbc2_return, SQL_SUCCESS, "SQLAllocHandle(DBC 2) failed");

    let configured = config.connection_string();
    let parsed = flex_odbc::setup_engine::dsn::ConnectionString::parse_lenient(configured);
    let echoed = configured;
    let reported_line =
        redact_connection_string(&flex_odbc::odbc::auth::wire_connection_string(configured));
    let mut out = vec![0u8; configured.len() + 1];

    let mut input = connection_string_bytes(configured);
    let (first, length) = driver.driver_connect(dbc1, &mut input, &mut out);
    if expectations.mock {
        assert_eq!(
            first,
            SQL_SUCCESS,
            "SQLDriverConnect failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc1)
        );
        assert_eq!(length as usize, echoed.len());
        assert!(
            out[..echoed.len()] == *echoed.as_bytes(),
            "SQLDriverConnect echo mismatch"
        );
    } else {
        assert!(
            first == SQL_SUCCESS || first == SQL_SUCCESS_WITH_INFO,
            "SQLDriverConnect failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc1)
        );
        assert!(
            length > 0,
            "SQLDriverConnect completed connection string is empty"
        );
    }

    let mut input = connection_string_bytes(configured);
    out.fill(0);
    let (second, second_length) = driver.driver_connect(dbc2, &mut input, &mut out);
    if expectations.mock {
        assert_eq!(
            second,
            SQL_SUCCESS,
            "second connection failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc2)
        );
        assert_eq!(second_length as usize, echoed.len());
        assert!(
            out[..echoed.len()] == *echoed.as_bytes(),
            "second SQLDriverConnect echo mismatch"
        );
    } else {
        assert!(
            second == SQL_SUCCESS || second == SQL_SUCCESS_WITH_INFO,
            "second connection failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc2)
        );
        assert!(
            second_length > 0,
            "second SQLDriverConnect completed connection string is empty"
        );
    }

    if expectations.mock && expectations.report {
        let reported = config.reported();
        assert!(
            reported
                .lines()
                .filter(|line| *line == reported_line)
                .count()
                >= 2,
            "the sidecar did not receive both connection strings: {reported:?}"
        );
    }

    if let Some(pid) = pid {
        // Allocating and connecting a second connection must not spawn another
        // sidecar; a new child would overwrite the pid file.
        assert_eq!(
            config.read_pid(),
            pid,
            "a second sidecar was spawned for the same environment"
        );
    }

    // Connecting an already-open connection is an error.
    let mut input = connection_string_bytes(configured);
    let (reconnect, _) = driver.driver_connect(dbc1, &mut input, &mut out);
    assert_eq!(reconnect, SQL_ERROR);
    expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc1, "08002", "reconnect");

    // An environment with live connections cannot be freed.
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_ERROR);
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_ENV,
        env,
        "HY010",
        "free env with connections",
    );

    // Disconnecting leaves the sidecar process running.
    expect_success(driver.disconnect(dbc2), "SQLDisconnect");
    if let Some(pid) = pid {
        assert!(
            !process_exited(pid),
            "the sidecar exited on SQLDisconnect; it should live until SQLFreeEnv"
        );
    }
    assert_eq!(driver.disconnect(dbc2), SQL_ERROR);
    expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc2, "08003", "second disconnect");

    if expectations.mock {
        // A too-small output buffer reports truncation.
        let mut small = [0u8; 8];
        let mut input = connection_string_bytes(configured);
        let (truncated, small_len) = driver.driver_connect(dbc2, &mut input, &mut small);
        if echoed.len() < small.len() {
            assert_eq!(truncated, SQL_SUCCESS);
            assert_eq!(small_len as usize, echoed.len());
            assert!(
                small[..echoed.len()] == *echoed.as_bytes(),
                "SQLDriverConnect small-buffer echo mismatch"
            );
            assert_eq!(small[echoed.len()], 0);
            expect_success(
                driver.disconnect(dbc2),
                "SQLDisconnect after small-buffer connect",
            );
        } else {
            assert_eq!(truncated, SQL_SUCCESS_WITH_INFO);
            assert_eq!(small_len as usize, echoed.len());
            assert!(
                small[..7] == echoed.as_bytes()[..7],
                "SQLDriverConnect truncated echo mismatch"
            );
            assert_eq!(small[7], 0);
            expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc2, "01004", "truncated output");
            expect_success(driver.disconnect(dbc2), "SQLDisconnect after truncation");
        }

        // Non-ASCII values survive the ANSI/UTF-8 boundary.
        let unicode = "DSN=café;";
        let unicode_bytes = encode_ansi(unicode);
        let expected_unicode = decode_ansi(&unicode_bytes);
        let mut unicode_input = unicode_bytes.clone();
        unicode_input.push(0);
        let mut unicode_out = [0u8; 128];
        let (unicode_return, unicode_len) =
            driver.driver_connect(dbc2, &mut unicode_input, &mut unicode_out);
        assert_eq!(
            unicode_return,
            SQL_SUCCESS,
            "non-ASCII connect failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc2)
        );
        assert_eq!(unicode_len as usize, unicode_bytes.len());
        assert_eq!(&unicode_out[..unicode_len as usize], &unicode_bytes[..]);
        if expectations.report {
            let reported = config.reported();
            assert!(
                reported.lines().any(|line| line == expected_unicode),
                "the sidecar did not receive the UTF-8 connection string: expected {expected_unicode:?}, got {reported:?}"
            );
        }
        expect_success(driver.disconnect(dbc2), "SQLDisconnect after non-ASCII");
    }

    // SQLConnect builds a connection string and opens through the same path.
    // It uses the configured lifecycle string's DSN/UID/PWD; mock mode keeps
    // the mock/user/secret fallback when no DSN is configured, while a real
    // driver skips the step when there is no DSN.
    let configured_dsn = parsed.get("DSN").filter(|value| !value.is_empty());
    if expectations.mock {
        let mut server = connection_string_bytes(configured_dsn.unwrap_or("mock"));
        let mut user = if configured_dsn.is_some() {
            optional_connection_string(parsed.get("UID"))
        } else {
            Some(b"user\0".to_vec())
        };
        let mut auth = if configured_dsn.is_some() {
            optional_connection_string(parsed.get("PWD"))
        } else {
            Some(b"secret\0".to_vec())
        };
        assert_eq!(
            driver.connect(dbc2, &mut server, user.as_deref_mut(), auth.as_deref_mut()),
            SQL_SUCCESS,
            "SQLConnect failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc2)
        );
        expect_success(driver.disconnect(dbc2), "SQLDisconnect after SQLConnect");
    } else if let Some(dsn) = configured_dsn {
        let mut server = connection_string_bytes(dsn);
        let mut user = optional_connection_string(parsed.get("UID"));
        let mut auth = optional_connection_string(parsed.get("PWD"));
        let return_code =
            driver.connect(dbc2, &mut server, user.as_deref_mut(), auth.as_deref_mut());
        assert!(
            return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
            "SQLConnect failed: {}",
            driver.diagnostics(SQL_HANDLE_DBC, dbc2)
        );
        expect_success(driver.disconnect(dbc2), "SQLDisconnect after SQLConnect");
    }

    // Empty strings are rejected by the host before sending.
    let mut empty = b"\0".to_vec();
    let (empty_return, _) = driver.driver_connect(dbc2, &mut empty, &mut out);
    assert_eq!(empty_return, SQL_ERROR);
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_DBC,
        dbc2,
        "08001",
        "empty connection string",
    );
    let mut empty_server = b"\0".to_vec();
    assert_eq!(
        driver.connect(dbc2, &mut empty_server, None, None),
        SQL_ERROR
    );
    expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc2, "IM002", "empty DSN");

    if expectations.mock {
        // SQLDescribeParam reads the prepared statement's markers from the
        // sidecar; the mock and the CSV samples report the same shape.
        let (stmt_return, stmt) = driver.alloc_stmt(dbc1);
        assert_eq!(stmt_return, SQL_SUCCESS, "SQLAllocHandle(STMT) failed");
        let mut text =
            b"select customer_id from customers where customer_id = ? and name = ?\0".to_vec();
        expect_success(
            driver.prepare(stmt, Some(&mut text), SQL_NTS_LEN.into()),
            "SQLPrepare with markers",
        );
        let (return_code, data_type, column_size, decimal_digits, nullable) =
            driver.describe_param(stmt, 1);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "SQLDescribeParam failed: {}",
            driver.diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(
            (data_type, column_size, decimal_digits, nullable),
            (SQL_VARCHAR, 10, 0, SQL_NULLABLE)
        );
        let (second_return, _, second_size, _, _) = driver.describe_param(stmt, 2);
        assert_eq!(second_return, SQL_SUCCESS);
        assert_eq!(second_size, 20);
        let (past_return, ..) = driver.describe_param(stmt, 3);
        assert_eq!(past_return, SQL_ERROR);
        expect_sqlstate_with(
            driver,
            SQL_HANDLE_STMT,
            stmt,
            "07009",
            "describe past the markers",
        );
        expect_success(
            driver.free_handle(SQL_HANDLE_STMT, stmt),
            "SQLFreeHandle(STMT)",
        );
    }

    // Freeing the last connection and then the environment reaps the child.
    expect_success(
        driver.free_handle(SQL_HANDLE_DBC, dbc1),
        "SQLFreeHandle(DBC 1)",
    );
    expect_success(
        driver.free_handle(SQL_HANDLE_DBC, dbc2),
        "SQLFreeHandle(DBC 2)",
    );
    expect_success(
        driver.free_handle(SQL_HANDLE_ENV, env),
        "SQLFreeHandle(ENV)",
    );
    if let Some(pid) = pid {
        // A process that exited after `free_env` is signaled asynchronously: a
        // gRPC peer observes the connection close just before the OS marks the
        // process exited. Wait briefly so the assertion is about termination,
        // not scheduler timing.
        let started = std::time::Instant::now();
        while !process_exited(pid) && started.elapsed() < std::time::Duration::from_millis(200) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(
            process_exited(pid),
            "sidecar process {pid} is still running after SQLFreeHandle(ENV)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::redact_connection_string;

    #[test]
    fn redaction_treats_braced_escapes_and_inner_braces_as_literal() {
        assert_eq!(
            redact_connection_string("Server={a{b}}};PWD=secret;"),
            "Server={a{b}}};PWD=***;"
        );
        assert_eq!(
            redact_connection_string("PWD={a}}b{c};UID=u;"),
            "PWD=***;UID=u;"
        );
    }

    #[test]
    fn mock_lifecycle_accepts_a_short_connection_string() {
        use super::{Expectations, LibraryDriver, SidecarConfig, run_ok_path};

        let name = if cfg!(windows) {
            "flex-odbc-mock-sidecar.exe"
        } else {
            "flex-odbc-mock-sidecar"
        };
        let exe = std::env::current_exe().expect("current test executable");
        let mock = exe
            .ancestors()
            .skip(1)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
            .expect("the mock sidecar binary is built in the cargo target profile directory");

        let mut config = SidecarConfig::new(&mock);
        // Shorter than the 8-byte truncation buffer, so the small-buffer
        // connect returns SQL_SUCCESS with a NUL terminator.
        config.set_connection_string("DSN=a;");
        run_ok_path(
            &LibraryDriver::default(),
            &config,
            Expectations {
                report: false,
                pidfile: false,
                mock: true,
            },
        );
    }
}
