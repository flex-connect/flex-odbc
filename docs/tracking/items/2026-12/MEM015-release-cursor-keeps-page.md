---
id: MEM015-release-cursor-keeps-page
kind: grooming
state: resolved
status_text: resolved (2026-12-29, task MEM015-release-cursor-keeps-page, PR #1078)
title: `release_cursor` keeps the dead cursor's page after a fatal transport failure
date: 2026-12-27
track: memory
priority: medium
effort: M
rationale: `release_cursor` keeps the dead cursor's page after a fatal transport failure
evidence: `sdk/src/odbc/ffi/statement.rs:160-162` (success arm takes `stmt.result`); `:174-181` (`Err` arm routes to `handle_request_failure`, never takes it); `sdk/src/odbc/response.rs:39-59` (fatal arm calls `env.shutdown()`); `sdk/src/error.rs:234-245` (`transport_applied_fate`).
action: In the `Err` arm, when `!error.transport_applied_fate()`, take `stmt.result` and `close_cursor()` before returning the diagnostic. One arm, one file; a dead-channel unit test pins it.
source: docs/memory/agreed-findings.md
plan: PT-08
updated: 2026-12-31
---

**Defect.** On the `Err` arm of `release_cursor`, the statement's buffered page
(≤64 MiB) is never taken; on a fatal transport failure the channel is already
dead, so a retry can never release it, yet the page survives until
`SQLFreeHandle(STMT)`, `SQLDisconnect`, or a re-execute.

**Evidence.** `sdk/src/odbc/ffi/statement.rs:160-162` (success arm takes
`stmt.result`); `:174-181` (`Err` arm routes to `handle_request_failure`, never
takes it); `sdk/src/odbc/response.rs:39-59` (fatal arm calls `env.shutdown()`);
`sdk/src/error.rs:234-245` (`transport_applied_fate`).

**Scope expansion.** Only the fatal-transport arm is defective;
`Timeout`/`Aborted`/`Reestablish`/`Server` keep the session, so "retain for
retry" is correct there (`ffi/connection.rs:709-779` uses the same pattern
correctly). No deferred or ledger entry.

**Correction to the review.** The review's proposed test
`!error.is_server_failure()` is wrong: it is also true for retryable
`Timeout`/`Aborted`/`Reestablish`, which must keep the page. The correct fatal
test is `!error.transport_applied_fate()` (verifier A).

**Fix shape.** In the `Err` arm, when `!error.transport_applied_fate()`, take
`stmt.result` and `close_cursor()` before returning the diagnostic. One arm,
one file; a dead-channel unit test pins it.

**Status (2026-12-26):** still open — `release_cursor`'s `Err` arm still keeps
the buffered cursor on every error (`sdk/src/odbc/ffi/statement/mod.rs:296-310`);
`finish_dbc` only sets diagnostics and shuts the session
(`sdk/src/odbc/error.rs:128-140`), never takes `stmt.result`.

**Grok cross-reference (2026-12-27):** Grok M1 (same finding, still open).

- PR: #1078
- Resolved (2026-12-29, task MEM015-release-cursor-keeps-page): `release_cursor`'s `Err` arm drops and closes the buffered cursor when `!error.transport_applied_fate()`, so a fatal transport failure releases the dead cursor's page instead of keeping it until `SQLFreeHandle(STMT)`, `SQLDisconnect`, or re-execute; retryable `Timeout`/`Aborted`/`Cancelled`/`Server`/`OversizeRequest`/`Reestablish` failures keep the page for retry. Unit tests in `sdk/src/odbc/ffi/statement/mod.rs` (`a_release_failure_keeps_the_page_for_every_error_class`, `a_fatal_release_failure_drops_the_dead_cursor`) and `test-harness/tests/stmt_state_conformance.rs` (`fatal_release_failure_drops_the_buffered_cursor`).

- Task: MEM015-release-cursor-keeps-page
