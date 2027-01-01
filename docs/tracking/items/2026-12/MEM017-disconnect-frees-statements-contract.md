---
id: MEM017-disconnect-frees-statements-contract
kind: grooming
state: resolved
status_text: resolved (2026-12-30, task MEM017-disconnect-frees-statements-contract, PR #1151)
title: the "disconnect frees all statements" sidecar contract is implicit and untested
date: 2026-12-27
track: memory
priority: low
effort: M
rationale: the "disconnect frees all statements" sidecar contract is implicit and untested
evidence: `proto/connection.proto:23-26` (`DisconnectRequest` has no contract comment); the `docs/sidecar-guide.md` disconnect row says only "the session stays open"; host free `sdk/src/odbc/handles/registry.rs:151-188`, `sdk/src/odbc/ffi/connection.rs:709-779`.
action: Document the obligation in `proto/connection.proto` and `docs/sidecar-guide.md`; add a conformance case (open N statements, disconnect, assert the sidecar's statement count is 0 via a test-only counter).
source: docs/memory/agreed-findings.md
plan: PT-08
updated: 2026-12-31
---

**Defect.** The host drops statements and descriptors locally on disconnect and
sends no per-statement `FreeStmt`; a third-party sidecar that frees statements
only on `FreeStmt` leaks every statement open at disconnect. The obligation is
not stated in the proto and is only implied in the guide.

**Evidence.** `proto/connection.proto:23-26` (`DisconnectRequest` has no
contract comment); the `docs/sidecar-guide.md` disconnect row says only "the
session stays open"; host free `sdk/src/odbc/handles/registry.rs:151-188`,
`sdk/src/odbc/ffi/connection.rs:709-779`.

**Scope expansion.** The host cannot repair a non-conforming sidecar because
the tokens are already removed, so only a conformance case can detect it
(verifier B cross-cutting 3). Low, third-party sidecar authors only.

**Fix shape.** Document the obligation in `proto/connection.proto` and
`docs/sidecar-guide.md`; add a conformance case (open N statements, disconnect,
assert the sidecar's statement count is 0 via a test-only counter).

**Status (2026-12-26):** still open — `proto/connection.proto:24-27` has no
statement-free contract comment; `docs/developer/sidecar-guide.md:935` still
says only "the session stays open"; no conformance statement-count test (grep).

**Grok cross-reference (2026-12-27):** Grok Minor 7 (still open).

- PR: #1151
- Resolved (2026-12-30, task MEM017-disconnect-frees-statements-contract): `proto/connection.proto` states on `DisconnectRequest`/`FreeConnectRequest` that a successful `disconnect`/`free_connect` releases every statement under the connection (the host sends no per-statement `free_stmt` on disconnect) while the connection and session stay open; `docs/developer/sidecar-guide.md` states the same in the teardown paragraph and the `disconnect`/`free_connect` rows; the mock sidecar's test-only per-connection statement counter reports `statements <connection_id> opened=<N> open=<M>` on a successful `disconnect`/`free_connect`; fixture `test-harness/tests/disconnect_frees_statements.rs` (2 tests) opens three statements, disconnects, and asserts `opened=3 open=0` with no per-statement `free_stmt`.

- Task: MEM017-disconnect-frees-statements-contract
