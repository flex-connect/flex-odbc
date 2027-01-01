---
id: TST018-cancel-during-exec-direct-timeout
kind: issue
state: resolved
status_text: resolved (2026-12-31, task TST018-cancel-during-exec-direct-timeout, PR #1204)
title: Flaky cancel_during_exec_direct times out waiting for the mock to report request exec_direct
date: 2026-12-31
track: testing
priority: medium
effort: S
rationale: The test waits 10 s for the mock report to contain "request exec_direct"; in PR #1185 CI the report contained only the connect/auth lines, so the test panicked at cancel.rs:108.
evidence: `test-harness/tests/cancel.rs:100-112`, `test-harness/tests/cancel.rs:116-128`, `test-harness/tests/cancel.rs:151-156`
action: Diagnose why exec_direct did not reach the mock within WAIT (thread scheduling, host send path, or mock report flush) and make the synchronization deterministic or raise the bound with evidence.
updated: 2027-01-01
---

- Function: SDK conformance (statement cancellation)
- Found by: CI flake in PR #1185 Conformance tests job 164228701856 (run 53037476339)
- Observed: `cancel_during_exec_direct` panicked at `test-harness/tests/cancel.rs:108` with `the mock never reported "request exec_direct"`; the report contained only `request hello`, `request alloc_env`, `request alloc_connect`, `request connect`, `DSN=mock;`, and `auth anonymous`.
- Expected: The spawned `exec_direct` reaches the mock and the report contains `request exec_direct` before the cancel is sent.
- Needed: Find why the `exec_direct` request did not reach the mock within the 10 s `WAIT` (thread scheduling, host send path, or mock report flush) and make the synchronization deterministic or raise the bound with evidence.
- PR: #1204
- Resolved (2026-12-31, task TST018-cancel-during-exec-direct-timeout): every mock report append now goes through the locked `REPORT_LOCK` helpers in `test-harness/src/bin/mock_sidecar/mod.rs` and writes the whole line plus newline in one append, so concurrent writers cannot interleave chunks or lose `request exec_direct`; `wait_for_report` in `test-harness/tests/cancel.rs` matches only newline-terminated lines. Regression tests: `dispatch_request_report_is_serialized_by_report_lock`, `cancel_exec_direct_reports_request_before_cancel_hold`, `mock_handler_report_appends_use_the_shared_report_helpers`, `wait_for_report_matches_only_newline_terminated_lines`.
