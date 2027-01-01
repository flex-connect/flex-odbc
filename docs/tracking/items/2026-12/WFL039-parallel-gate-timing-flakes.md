---
id: WFL039-parallel-gate-timing-flakes
kind: issue
state: resolved
status_text: resolved (2026-12-29, PR #1111)
title: launch and server tests flake under parallel gate load on tight timing bounds
date: 2026-12-29
track: workflow
priority: medium
effort: S
rationale: two test-side wall-clock bounds assumed an idle machine, so the parallel gate failed on timing-sensitive tests that pass in isolation.
evidence: `sdk/abi-tests/tests/launch.rs`, `crates/flex-odbc-server/src/test_support.rs`, `sdk/src/launcher.rs`
action: raise the launch early-exit bound from 5 s to 15 s and the server test WAIT from 2 s to 10 s.
source: operator note (2026-12-29)
updated: 2026-12-29
---

- Evidence: `sdk/abi-tests/tests/launch.rs` allowed 5 s for three launch
  attempts, but each attempt can spend up to the 2 s stderr drain
  (`STDERR_DRAIN_TIMEOUT` in `sdk/src/launcher.rs`), so the bound was below the
  structural worst case. `crates/flex-odbc-server/src/test_support.rs` set
  `WAIT` to 2 s as a hang guard for TLS connect and handler start.
- Problem: the parallel gate failed `launch_early_exit_diagnostic_reports_exit_code_and_stderr_marker`
  at 10.36 s and `idle_channel_is_closed_and_cleaned_up` with a handler-start
  timeout; both passed in isolation.
- Action: raise the launch early-exit bound from 5 s to 15 s (still well under
  the 30 s deadline the tests distinguish from) and the server test `WAIT` from
  2 s to 10 s.
- Scope: `sdk/abi-tests/tests/launch.rs`, `crates/flex-odbc-server/src/test_support.rs`.
- Resolved (2026-12-29, PR #1111): both bounds are relaxed; no product
  behavior changes.
