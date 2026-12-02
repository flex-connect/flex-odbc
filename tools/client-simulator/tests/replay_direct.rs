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
        .join("..")
        .join("..")
        .join("test-data")
        .join("power-bi")
        .join("import")
        .join("power-bi-import.json")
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
    assert_eq!(counts.pass, 218, "the documented PASS count drifted");
    assert_eq!(
        counts.unasserted, 53,
        "the documented unasserted count drifted"
    );
    assert_eq!(counts.pending, 10, "the documented PENDING count drifted");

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

    // SQLGetInfoW now thunks to the ANSI export and passes.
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
    let pending: BTreeSet<String> = report.pending_functions().into_keys().collect();
    let expected: BTreeSet<String> = [
        "SQLGetFunctions",
        "SQLMoreResults",
        "SQLSetConnectAttrW",
        "SQLSetEnvAttr",
        "SQLSetStmtAttrW",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    assert_eq!(pending, expected);

    // The fixture documents the wider missing surface observed in the trace,
    // including the catalog probes on other Power BI threads.
    for function in [
        "SQLColumnsW",
        "SQLForeignKeysW",
        "SQLGetDiagRecW",
        "SQLGetFunctions",
        "SQLGetInfoW",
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
