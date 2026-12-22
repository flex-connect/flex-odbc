// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]
#![allow(clippy::too_many_lines)]

//! Hermetic direct replay of the checked-in Power BI import fixture.
//!
//! The test drives the linked `flex_odbc` library against the repository's mock
//! sidecar. It asserts that the captured call sequence reaches execute, fetch,
//! and get-data, that the supported calls pass, and that the missing functions
//! are PENDING rather than failures.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use client_simulator::direct::DirectBackend;
use client_simulator::fixture::Fixture;
use client_simulator::replay::{self, Options};
use client_simulator::report::Status;
use flex_odbc_test_harness::SidecarConfig;

fn mock_sidecar() -> PathBuf {
    let path = flex_odbc_test_harness::target_dir()
        .join("debug")
        .join(format!(
            "flex-odbc-mock-sidecar{}",
            std::env::consts::EXE_SUFFIX
        ));
    if path.is_file() {
        return path;
    }
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "-p",
            "flex-odbc-test-harness",
            "--bin",
            "flex-odbc-mock-sidecar",
        ])
        .status()
        .expect("build the mock sidecar");
    assert!(status.success(), "building the mock sidecar failed");
    assert!(path.is_file(), "{} was not produced", path.display());
    path
}

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("power-bi")
        .join("import")
        .join("power-bi-import.json")
}

/// The `test-trust-roots` driver DLL, when one has been built.
///
/// `scripts/test.ps1` builds it into `target\test-dll` and exports
/// `FLEX_ODBC_DLL`; a plain `cargo test` may not have it.
fn test_dll() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("FLEX_ODBC_DLL").filter(|value| !value.is_empty()) {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    let path = flex_odbc_test_harness::target_dir()
        .join("test-dll")
        .join("debug")
        .join(format!("flex_odbc{}", std::env::consts::DLL_SUFFIX));
    path.is_file().then_some(path)
}

fn direct_query_fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("power-bi")
        .join("direct-query")
        .join("power-bi-directquery.json")
}

#[test]
fn checked_in_power_bi_import_fixture_replays_against_the_mock() {
    let fixture = Fixture::load(&fixture_path()).expect("fixture loads");
    assert_eq!(fixture.sessions.len(), 2, "orders + customers");
    let names: Vec<&str> = fixture
        .sessions
        .iter()
        .map(|session| session.name.as_str())
        .collect();
    assert_eq!(names, vec!["orders", "customers"]);

    let mock = mock_sidecar();
    let command = format!("\"{}\"", mock.display());
    let _config = SidecarConfig::from_command(&command);
    let mut backend = DirectBackend::library();
    let report = replay::run(&fixture, &mut backend, &Options::default());

    let counts = report.counts();
    assert_eq!(
        counts.fail,
        0,
        "unexpected failures: {:?}",
        failures(&report)
    );
    assert_eq!(
        counts.diff,
        0,
        "unexpected differences: {:?}",
        diffs(&report)
    );
    assert_eq!(counts.pass, 226, "the documented PASS count drifted");
    assert_eq!(
        counts.unasserted, 53,
        "the documented unasserted count drifted"
    );
    assert_eq!(counts.pending, 2, "the documented PENDING count drifted");

    // Wide calls that replay through ANSI are labelled with the thunk.
    assert!(
        report.outcomes.iter().any(|outcome| {
            outcome.status == Status::Pass
                && outcome.call == "SQLExecDirectW"
                && outcome
                    .note
                    .as_deref()
                    .is_some_and(|note| note.contains("W→ANSI thunk"))
        }),
        "W→ANSI thunk note is missing from the report"
    );

    // SQLGetInfoW thunks to the ANSI export and passes.
    assert!(
        report.outcomes.iter().any(|outcome| {
            outcome.status == Status::Pass
                && outcome.call == "SQLGetInfoW"
                && outcome
                    .note
                    .as_deref()
                    .is_some_and(|note| note.contains("W→ANSI thunk"))
        }),
        "SQLGetInfoW did not pass through the W→ANSI thunk"
    );

    // The two mapped sample queries reach execute, metadata, fetch, and
    // get-data.
    for session in ["orders", "customers"] {
        assert!(
            has_status(&report, session, "SQLExecDirectW", Status::Pass),
            "{session}: SQLExecDirectW did not pass"
        );
        assert!(
            has_status(&report, session, "SQLFetch", Status::Pass),
            "{session}: no fetch passed"
        );
        assert!(
            has_status(&report, session, "SQLGetData", Status::Pass),
            "{session}: no get-data passed"
        );
        assert!(
            has_status(&report, session, "SQLColAttributeW", Status::Pass),
            "{session}: no column attribute passed"
        );
    }

    // The PENDING set is the known missing surface for these two sessions.
    // SQLGetFunctions, SQLMoreResults, SQLSetConnectAttrW, and SQLSetStmtAttrW
    // now dispatch through the direct backend, so the remaining PENDING surface
    // is the DM-only connection-pooling attribute.
    let pending: BTreeSet<String> = report.pending_functions().into_keys().collect();
    let expected: BTreeSet<String> = ["SQLSetEnvAttr"].into_iter().map(str::to_owned).collect();
    assert_eq!(pending, expected);
    for session in ["orders", "customers"] {
        assert!(
            has_status(&report, session, "SQLMoreResults", Status::Pass),
            "{session}: SQLMoreResults did not pass"
        );
    }
    assert!(
        report.outcomes.iter().any(|outcome| {
            outcome.status == Status::Pass
                && outcome.call == "SQLGetFunctions"
                && outcome.id.contains("get_functions")
        }),
        "SQLGetFunctions did not execute through the direct backend"
    );
    assert!(
        report.outcomes.iter().any(|outcome| {
            outcome.status == Status::Pending
                && outcome.call == "SQLSetEnvAttr"
                && outcome
                    .note
                    .as_deref()
                    .is_some_and(|note| note.contains("DM-managed"))
        }),
        "SQL_ATTR_CONNECTION_POOLING must stay DM-only"
    );

    // The fixture records the functions direct replay did not dispatch when it
    // was extracted; a call direct replay dispatches now must not be reported
    // as missing, but the recorded fixture set is frozen.
    for function in [
        "SQLColumnsW",
        "SQLForeignKeysW",
        "SQLGetDiagRecW",
        "SQLGetTypeInfo",
        "SQLMoreResults",
        "SQLPrimaryKeysW",
        "SQLSetConnectAttrW",
        "SQLSetStmtAttrW",
        "SQLTablesW",
    ] {
        assert!(
            fixture
                .known_missing_functions
                .contains(&function.to_owned()),
            "fixture does not list {function}"
        );
    }
    for function in ["SQLGetFunctions", "SQLGetInfoW"] {
        assert!(
            !fixture
                .known_missing_functions
                .contains(&function.to_owned()),
            "fixture still lists the dispatched call {function}"
        );
    }
}

/// The same import fixture through the CLI's `--direct --dll` path.
///
/// A separate DLL has its own trust-root static: the fixture's in-process
/// guard reaches only the linked SDK, so the simulator must inject the fixture
/// certificate into the loaded DLL before replay.
#[test]
fn the_cli_replays_the_import_fixture_through_a_trust_seeded_dll() {
    let Some(dll) = test_dll() else {
        eprintln!(
            "DLL replay test skipped: FLEX_ODBC_DLL is unset and target\\test-dll\\debug\\flex_odbc.dll is absent"
        );
        return;
    };
    let mock = mock_sidecar();
    let output = Command::new(env!("CARGO_BIN_EXE_client-simulator"))
        .arg("replay")
        .arg("--fixture")
        .arg(fixture_path())
        .arg("--direct")
        .arg("--dll")
        .arg(&dll)
        .arg("--sidecar")
        .arg(format!("\"{}\"", mock.display()))
        .arg("--summary")
        .output()
        .expect("run client-simulator");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "DLL replay failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(stdout.contains("PASS 226"), "stdout: {stdout}");
    assert!(stdout.contains("DIFF 0"), "stdout: {stdout}");
    assert!(stdout.contains("FAIL 0"), "stdout: {stdout}");
}

/// The checked-in Power BI DirectQuery fixture replays against the mock's
/// modeled query shapes. The two sessions are one 47-step connection that
/// counts customers and one 351-step connection that runs the filtered and
/// unfiltered join shapes, the country/created-at group-bys, and the two count
/// queries.
#[test]
fn checked_in_power_bi_direct_query_fixture_replays_against_the_mock() {
    let fixture = Fixture::load(&direct_query_fixture_path()).expect("DirectQuery fixture loads");
    assert_eq!(fixture.sessions.len(), 2, "two captured sessions");
    let names: Vec<&str> = fixture
        .sessions
        .iter()
        .map(|session| session.name.as_str())
        .collect();
    assert_eq!(names, vec!["7980-398c", "25e0-7db0"]);
    let steps: Vec<usize> = fixture
        .sessions
        .iter()
        .map(|session| session.steps.len())
        .collect();
    assert_eq!(steps, vec![47, 351], "the captured step counts drifted");

    let mock = mock_sidecar();
    let command = format!("\"{}\"", mock.display());
    let _config = SidecarConfig::from_command(&command);
    let mut backend = DirectBackend::library();
    let report = replay::run(&fixture, &mut backend, &Options::default());

    let counts = report.counts();
    assert_eq!(
        counts.fail,
        0,
        "unexpected failures: {:?}",
        failures(&report)
    );
    assert_eq!(
        counts.diff,
        0,
        "unexpected differences: {:?}",
        diffs(&report)
    );
    assert_eq!(counts.pass, 396, "the documented PASS count drifted");
    assert_eq!(
        counts.unasserted, 1,
        "the documented unasserted count drifted"
    );
    assert_eq!(counts.pending, 2, "the documented PENDING count drifted");

    // The PENDING set is only the DM-only connection-pooling attribute; the
    // wide attribute calls now dispatch through the direct backend.
    let pending: BTreeSet<String> = report.pending_functions().into_keys().collect();
    let expected: BTreeSet<String> = ["SQLSetEnvAttr"].into_iter().map(str::to_owned).collect();
    assert_eq!(pending, expected);

    // Every DirectQuery call reaches execute, bind, metadata, fetch, get-data,
    // and the single-result-set end marker in both sessions.
    for session in ["7980-398c", "25e0-7db0"] {
        for call in [
            "SQLExecDirectW",
            "SQLBindParameter",
            "SQLFetch",
            "SQLGetData",
            "SQLColAttributeW",
            "SQLMoreResults",
        ] {
            assert!(
                has_status(&report, session, call, Status::Pass),
                "{session}: {call} did not pass"
            );
        }
    }
}

fn has_status(
    report: &client_simulator::report::Report,
    session: &str,
    call: &str,
    status: Status,
) -> bool {
    report.outcomes.iter().any(|outcome| {
        outcome.session == session && outcome.call == call && outcome.status == status
    })
}

fn failures(report: &client_simulator::report::Report) -> Vec<String> {
    report
        .outcomes
        .iter()
        .filter(|outcome| outcome.status == Status::Fail)
        .map(|outcome| format!("{}: {} ({:?})", outcome.id, outcome.call, outcome.note))
        .collect()
}

fn diffs(report: &client_simulator::report::Report) -> Vec<String> {
    report
        .outcomes
        .iter()
        .filter(|outcome| outcome.status == Status::Diff)
        .map(|outcome| {
            format!(
                "{}: {} expected={} actual={} ({:?})",
                outcome.id, outcome.call, outcome.expected, outcome.actual, outcome.note
            )
        })
        .collect()
}
