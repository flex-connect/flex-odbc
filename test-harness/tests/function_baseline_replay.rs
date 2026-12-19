//! SDK conformance: replay the captured function baselines against the mock.
//!
//! This is the coverage half of the replay policy (roadmap, orchestration
//! protocol): every flex/portable scenario is either replayed green here, or
//! pending with a reason. Classification itself (policy, pending entries,
//! known calls) is unit-tested in
//! `test-harness/src/function_baseline_replay.rs`.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::{
    LibraryDriver, SidecarConfig, function_baseline_replay, function_baselines,
};

#[test]
fn function_baselines_replay_against_the_mock() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let document = function_baselines::load(&function_baselines::baselines_path())
        .expect("the checked-in baselines load");
    let summary = function_baseline_replay::replay_document(&LibraryDriver::default(), &document);

    // A failure here means either a real host deviation from the capture
    // (move the scenario to PENDING_REPLAY with the deviation reason, per
    // docs/deferred.md) or a runner bug.
    assert!(
        summary.failed.is_empty(),
        "replay failures: {}",
        summary
            .failed
            .iter()
            .map(|(name, error)| format!("{name}: {error}"))
            .collect::<Vec<_>>()
            .join("; ")
    );
    assert!(
        summary
            .passed
            .iter()
            .any(|name| name == "connect_truncated_output"),
        "the replayable set is empty or truncated; the runner regressed"
    );
    assert!(
        !summary.pending.is_empty(),
        "every flex/portable scenario replays; PENDING_REPLAY can be pruned"
    );
}

/// Every explicit `PENDING_REPLAY` entry must still be red. When its scenario
/// goes green against the mock — because the deviation was resolved or the
/// awaited entrypoint landed — the entry is stale and this test names it, so
/// a forgotten removal cannot silently skip a scenario forever.
#[test]
fn explicit_pending_entries_still_fail_replay() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let document = function_baselines::load(&function_baselines::baselines_path())
        .expect("the checked-in baselines load");

    for (name, reason) in function_baseline_replay::PENDING_REPLAY {
        let scenario = document
            .scenarios
            .iter()
            .find(|scenario| scenario.name == *name)
            .unwrap_or_else(|| panic!("PENDING_REPLAY entry '{name}' is not in the catalog"));
        let replayed =
            function_baseline_replay::replay_scenario(&LibraryDriver::default(), scenario);
        assert!(
            replayed.is_err(),
            "'{name}' now replays green against the mock; its PENDING_REPLAY entry \
             ({reason}) is stale — remove the entry so the scenario joins the \
             replayed set"
        );
    }
}
