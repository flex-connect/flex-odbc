//! SDK conformance: replay the captured function baselines against the mock.
//!
//! This is the coverage half of the replay policy (roadmap, orchestration
//! protocol): every flex/portable scenario is either replayed green here, or
//! pending with a reason. Classification itself (policy, pending entries,
//! known calls) is unit-tested in `test-harness/src/replay.rs`.

use flex_odbc_test_harness::{LibraryDriver, SidecarConfig, functions, mock_sidecar_path, replay};

#[test]
fn function_replay_against_the_mock() {
    let _config = SidecarConfig::new(&mock_sidecar_path());

    let document =
        functions::load(&functions::baselines_path()).expect("the checked-in baselines load");
    let summary = replay::replay_document(&LibraryDriver, &document);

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
