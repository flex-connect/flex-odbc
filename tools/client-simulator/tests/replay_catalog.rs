// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]

//! Hermetic direct replay of the checked-in distilled Power BI DirectQuery
//! catalog fixture.
//!
//! The test drives the linked `flex_odbc` library against the repository's mock
//! sidecar. It asserts the captured catalog call sequence (the six metadata
//! functions), the documented PASS/PENDING counts, and that the catalog
//! functions reach the direct dispatch rather than the known-missing set.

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

fn catalog_fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("test-data")
        .join("power-bi")
        .join("direct-query")
        .join("power-bi-directquery-catalog.json")
}

/// The six metadata functions and the sessions that call each one.
fn expected_catalog_calls() -> Vec<(&'static str, &'static [&'static str])> {
    vec![
        (
            "68dc-3d10",
            &[
                "SQLTablesW",
                "SQLColumnsW",
                "SQLPrimaryKeysW",
                "SQLForeignKeysW",
                "SQLGetTypeInfo",
                "SQLGetDiagRecW",
            ],
        ),
        (
            "1d78-701c",
            &[
                "SQLColumnsW",
                "SQLPrimaryKeysW",
                "SQLForeignKeysW",
                "SQLGetTypeInfo",
                "SQLGetDiagRecW",
            ],
        ),
        (
            "be4-1f34",
            &[
                "SQLColumnsW",
                "SQLPrimaryKeysW",
                "SQLForeignKeysW",
                "SQLGetTypeInfo",
            ],
        ),
    ]
}

#[test]
fn checked_in_power_bi_catalog_fixture_replays_against_the_mock() {
    let fixture = Fixture::load(&catalog_fixture_path()).expect("catalog fixture loads");
    assert_eq!(fixture.sessions.len(), 3, "three captured catalog threads");
    let names: Vec<&str> = fixture
        .sessions
        .iter()
        .map(|session| session.name.as_str())
        .collect();
    assert_eq!(names, vec!["68dc-3d10", "1d78-701c", "be4-1f34"]);
    let steps: Vec<usize> = fixture
        .sessions
        .iter()
        .map(|session| session.steps.len())
        .collect();
    assert_eq!(
        steps,
        vec![111, 79, 67],
        "the distilled step counts drifted"
    );
    for function in [
        "SQLTablesW",
        "SQLColumnsW",
        "SQLPrimaryKeysW",
        "SQLForeignKeysW",
        "SQLGetTypeInfo",
        "SQLGetDiagRecW",
    ] {
        assert!(
            !fixture
                .known_missing_functions
                .contains(&function.to_owned()),
            "{function} is dispatched but recorded as missing"
        );
    }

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
    assert_eq!(counts.pass, 254, "the documented PASS count drifted");
    assert_eq!(
        counts.unasserted, 0,
        "the documented unasserted count drifted"
    );
    assert_eq!(counts.pending, 3, "the documented PENDING count drifted");

    // Only the DM-only connection-pooling attribute is unexecuted.
    let pending: BTreeSet<String> = report.pending_functions().into_keys().collect();
    let expected: BTreeSet<String> = ["SQLSetEnvAttr"].into_iter().map(str::to_owned).collect();
    assert_eq!(pending, expected);

    for (session, calls) in expected_catalog_calls() {
        for call in calls {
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
