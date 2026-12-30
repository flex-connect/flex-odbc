//! SDK conformance: replay the captured function baselines against the mock.
//!
//! This is the coverage half of the replay policy (roadmap, orchestration
//! protocol): every flex/portable scenario is either replayed green here, or
//! pending with a reason. Classification itself (policy, pending entries,
//! known calls) is unit-tested in
//! `test-harness/src/function_baseline_replay.rs`.

#![allow(clippy::expect_used, clippy::panic, clippy::too_many_lines)]

use std::collections::HashMap;
use std::process::Command;

use flex_odbc_test_harness::{
    LibraryDriver, SidecarConfig, function_baseline_replay, function_baselines,
};

fn mock_sidecar() -> &'static str {
    env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")
}

/// Run the harness CLI's replay tier in a child process, which embeds the
/// UTF-8 active-code-page manifest. The `SidecarConfig` guard keeps the mock
/// environment variables alive for the child to inherit.
fn run_replay_cli(extra: &[&str]) -> String {
    let _config = SidecarConfig::new(std::path::Path::new(mock_sidecar()));
    let output = Command::new(env!("CARGO_BIN_EXE_flex-odbc-test-harness"))
        .arg("--library")
        .arg("--replay")
        .arg("--sidecar")
        .arg(mock_sidecar())
        .args(extra)
        .output()
        .expect("spawn the harness CLI");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "harness CLI failed ({}):\n{stdout}\n{stderr}",
        output.status
    );
    stdout
}

fn summary_counts(stdout: &str) -> HashMap<String, usize> {
    let line = stdout
        .lines()
        .find(|line| line.starts_with("SUMMARY tier=replay "))
        .unwrap_or_else(|| panic!("no SUMMARY tier=replay line in output:\n{stdout}"));
    line.split_whitespace()
        .filter_map(|field| field.split_once('='))
        .filter_map(|(key, value)| {
            value
                .parse::<usize>()
                .ok()
                .map(|value| (key.to_owned(), value))
        })
        .collect()
}

fn count(counts: &HashMap<String, usize>, key: &str) -> usize {
    *counts
        .get(key)
        .unwrap_or_else(|| panic!("summary line has no {key}=: {counts:?}"))
}

#[test]
fn function_baselines_replay_against_the_mock() {
    let stdout = run_replay_cli(&[]);
    let counts = summary_counts(&stdout);
    // A failure here means either a real host deviation from the capture
    // (move the scenario to PENDING_REPLAY with the deviation reason, per
    // docs/deferred.md) or a runner bug.
    assert_eq!(count(&counts, "failed"), 0, "{stdout}");
    assert!(count(&counts, "passed") > 0, "the replayable set is empty");
    assert!(
        count(&counts, "pending") > 0,
        "every flex/portable scenario replays; PENDING_REPLAY can be pruned"
    );

    let guard = summary_counts(&run_replay_cli(&["--scenario", "connect_truncated_output"]));
    assert_eq!(
        count(&guard, "passed"),
        1,
        "the replayable set is empty or truncated; the runner regressed"
    );
    assert_eq!(count(&guard, "failed"), 0);
    assert_eq!(count(&guard, "pending"), 0);
}

#[test]
fn ansi_multibyte_cursor_name_scenario_replays_green() {
    let stdout = run_replay_cli(&["--scenario", "get_cursor_name_ansi_multibyte_truncation"]);
    let counts = summary_counts(&stdout);
    assert_eq!(count(&counts, "passed"), 1, "{stdout}");
    assert_eq!(count(&counts, "failed"), 0, "{stdout}");
    assert_eq!(count(&counts, "pending"), 0, "{stdout}");
}

/// Every explicit `PENDING_REPLAY` entry must still be red for its documented
/// deviation: the first failure is a step mismatch (not a runner error), and
/// its call, return code, and SQLSTATE match the documented expected failure.
/// When its scenario goes green against the mock — because the deviation was
/// resolved or the awaited entrypoint landed — the entry is stale and this
/// test names it, so a forgotten removal cannot silently skip a scenario
/// forever.
#[test]
fn explicit_pending_entries_still_fail_replay() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let document = function_baselines::load(&function_baselines::baselines_path())
        .expect("the checked-in baselines load");

    let mut mismatches = Vec::new();
    for entry in function_baseline_replay::PENDING_REPLAY {
        let name = entry.name;
        let scenario = document
            .scenarios
            .iter()
            .find(|scenario| scenario.name == name)
            .unwrap_or_else(|| panic!("PENDING_REPLAY entry '{name}' is not in the catalog"));
        let Some(failure) =
            function_baseline_replay::replay_scenario_failure(&LibraryDriver::default(), scenario)
        else {
            panic!(
                "'{name}' now replays green against the mock; its PENDING_REPLAY entry \
                 ({}) is stale — remove the entry so the scenario joins the \
                 replayed set",
                entry.reason
            );
        };
        let prefix = format!("scenario '{name}':");
        assert!(
            failure.error.starts_with(&prefix),
            "'{name}' failed without the step-mismatch prefix '{prefix}': {}",
            failure.error
        );
        let Some(step) = failure.step else {
            panic!(
                "'{name}' failed with a runner error, not a step mismatch: {}",
                failure.error
            );
        };
        let Some(expected) = entry.expected else {
            continue;
        };
        if step.call != expected.call
            || step.return_code != expected.return_code
            || step.sql_state.as_deref() != expected.sql_state
        {
            mismatches.push(format!(
                "'{name}': failing step {} return {} SQLSTATE {:?}; documented {} return {} SQLSTATE {:?}",
                step.call,
                step.return_code,
                step.sql_state,
                expected.call,
                expected.return_code,
                expected.sql_state
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "PENDING_REPLAY entries failed for an undocumented reason:\n{}",
        mismatches.join("\n")
    );
}
