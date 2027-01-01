---
id: MEM016-stmt-free-teardown-cursor-leak
kind: grooming
state: resolved
status_text: resolved (2026-12-28, task MEM016-stmt-free-teardown-cursor-leak, PR #1067)
title: `SQLFreeHandle(STMT)` teardown is fire-and-forget, so server cursors leak
date: 2026-12-27
track: memory
priority: high
effort: M
rationale: `SQLFreeHandle(STMT)` teardown is fire-and-forget, so server cursors leak
evidence: `sdk/src/odbc/ffi/statement.rs:109-129` (`notify_free_stmt`, `let _`); `sdk/src/odbc/handles/mod.rs:41` (`TEARDOWN_TIMEOUT = 1 s`); `sdk/src/odbc/ffi/allocation.rs:148-152` (token removed regardless); `sdk/src/odbc/ffi/statement.rs:7325-7329` (`SQLFreeStmt(SQL_DROP)` takes the same path).
action: Record failed statement frees on `Connection` and resend them before the connection's next request (or ride them on the next envelope); make `SQLDisconnect`/`FreeConnect` explicitly drop all statements (MEM017-disconnect-frees-statements-contract). Files: `sdk/src/odbc/handles/connection.rs`, `ffi/statement.rs`, `handles/env.rs`.
source: docs/memory/agreed-findings.md
plan: PT-08
updated: 2026-12-31
---

**Defect.** `notify_free_stmt` sends `FreeStmt` under a fixed 1 s deadline and
discards the reply/error; the host then removes the token unconditionally.
Nothing retries; the server keeps the cursor (a sample-style sidecar keeps the
whole result) until disconnect/session close.

**Evidence.** `sdk/src/odbc/ffi/statement.rs:109-129` (`notify_free_stmt`,
`let _`); `sdk/src/odbc/handles/mod.rs:41` (`TEARDOWN_TIMEOUT = 1 s`);
`sdk/src/odbc/ffi/allocation.rs:148-152` (token removed regardless);
`sdk/src/odbc/ffi/statement.rs:7325-7329` (`SQLFreeStmt(SQL_DROP)` takes the
same path).

**Scope expansion.** `Connection::release` (MEM018-connection-release-leak) is the same class and
larger. Host memory is clean; the leak is server-side and ends at channel
close.

**Correction to the review.** Failure mode 2 (server answers
`HY010 "another data request is in flight"`) is refuted (verifier B):
`SessionSlot::cancel` removes the in-flight entry
(`crates/flex-odbc-server/src/session.rs:181-190`) and the host serializes data
calls through one slot (`sdk/src/sidecar.rs:244`), so a cancelled call cannot
cause `Busy`; the real failure is the handler-lock wait
(`session.rs:194-205`). Mode 1 (handler-lock timeout) and mode 3 (aborted
before delivery) hold. Severity medium-high, not high.

**Fix shape.** Record failed statement frees on `Connection` and resend them
before the connection's next request (or ride them on the next envelope); make
`SQLDisconnect`/`FreeConnect` explicitly drop all statements (MEM017-disconnect-frees-statements-contract). Files:
`sdk/src/odbc/handles/connection.rs`, `ffi/statement.rs`, `handles/env.rs`.

**Status (2026-12-26):** still open — `notify_free_stmt` still discards the
reply/error (`sdk/src/odbc/ffi/statement/mod.rs:190-206`);
`record_teardown_failure` only records a diagnostic
(`sdk/src/odbc/handles/env.rs:1015-1019`); no resend/orphan list (grep).

**Grok cross-reference (2026-12-27):** Grok M2 (partly fixed; busy-slot
deferral fixed, failed/timed-out notice still recorded only).

- PR: #1067
- Resolved (2026-12-28, task MEM016-stmt-free-teardown-cursor-leak): a failed or failed-deferred `free_stmt` notice is recorded on the `Connection` and resent before the connection's next request under `TEARDOWN_TIMEOUT`; a successful resend clears it, a failed resend keeps it, and the existing local success and `08S01` diagnostic are preserved. Unit tests in `sdk/src/odbc/ffi/statement/mod.rs`, `sdk/src/odbc/handles/connection.rs`, and `sdk/src/odbc/handles/env.rs`; fixture `test-harness/tests/teardown_orphan_resend.rs`.

- Task: MEM016-stmt-free-teardown-cursor-leak
