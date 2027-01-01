---
id: TST008-test-root-drop-error-discarded
kind: issue
state: resolved
status_text: resolved (2026-12-28, task Q8, PR #1043)
title: `TestRoot::drop` discards registry delete error
date: 2026-12-27
track: testing
priority: low
effort: M
rationale: `TestRoot::drop` discards registry delete error
evidence: `test-harness/tests/setup_config_dsn.rs`
action: Record/assert the delete error (e.g., panic in `Drop` or log and fail the test).
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `test-harness/tests/setup_config_dsn.rs:79-83`
  (`platform_registry::delete(...).unwrap_or(())` in `TestRoot::drop`).
- **Claim vs proof.** `TestRoot::drop` claims to clean up the unique HKCU tree;
  it discards the delete error.
- **Problem.** A failed registry delete leaks HKCU keys silently; later runs
  see stale state.
- **Smallest proposed fix.** Record/assert the delete error (e.g., panic in
  `Drop` or log and fail the test).
- **Scope.** One reviewable PR (`test-harness/tests/setup_config_dsn.rs`).
- **Status.** open.
- PR: #1043
- Resolved (2026-12-28, task Q8): `TestRoot::drop` now panics with the path
  and Win32 error code on a failed delete and logs to stderr when already
  panicking; test `failed_test_root_delete_panics_with_the_path_and_error` in
  `test-harness/tests/setup_config_dsn.rs`.
