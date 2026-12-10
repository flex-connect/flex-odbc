# Agreed architecture findings

Current state (2026-12-10): all five accepted findings (F1, F2, F3, F5, F6) are
fixed and merged, and F4 remains withdrawn. Each accepted finding below
carries a **Resolution** line naming the landed task, branch, and PR; the
Resolution
section records the evidence. Two follow-ups found alongside the fixes are
still open and tracked in `docs/deferred.md`.

Produced by the two-agent anti-pattern audit (2026-12-09) on `origin/main` @
`5b13492`, in the `feat/code-map-evaluation` worktree. The tree is gRPC-only.

- Inputs: `docs/architecture/code-map.md` (cartographer) and
  `docs/architecture/design-review.md` (evaluator, findings F1–F6). Both are
  git-ignored snapshots; this file is the tracked deliverable.
- Reconciliation: one cartographer counter-round re-verified every finding in
  code (file:line). It accepted F1, F2, F3, F5, and F6, and disputed F4. In its
  one allowed reply the evaluator withdrew F4, accepting the counter-round's
  ADR evidence. **5 accepted, 0 rejected, 0 disputed** (F4 withdrawn).
- The evaluator's earlier handoff said 10 `with_mock` call sites; the verified
  count was 9 (at audit time, `sdk/abi-tests/tests/exports.rs:745` plus call
  sites below; that file was split by the F6 fix).
- No source code was changed by this audit. The two snapshots are not
  committed.
- The pre-existing documentation drift found alongside these findings is
  tracked in `docs/architecture/doc-code-audit.md` (D1–D21) and is not re-filed
  here.
- `.claude/agents/architecture-evaluator.md:27` still quoted the pre-G9 OS-code
  rule at audit time (`docs/deferred.md`, 2026-12-07). Queue briefs cannot write
  under `.claude/`, so this round's evaluator brief carried the setup-surface
  exception and did not raise a false placement finding. The agent definition
  was corrected in the 2026-12-09 closeout.

**Status (2026-12-10): all five accepted findings are fixed and merged, and the
documentation drift found alongside the audit is closed.** See Resolution below
for the evidence.

These are findings, not a rewrite plan. Each is scoped to one reviewable PR.
Fix them through the normal roles (`odbc-coder` for code, architect for docs
and specs).

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| F1 | high | concurrency / bounded IPC | Best-effort teardown uses the connection timeout, whose default of 0 is no deadline, so a live-but-unresponsive sidecar can block a free forever | `sdk/src/odbc/ffi/statement.rs`, `connection.rs`, `sdk/src/session.rs` |
| F2 | medium | error handling / diagnostics | Six truncation sites return `SQL_SUCCESS_WITH_INFO` but record `SQL_ERROR`, so `SQL_DIAG_RETURNCODE` lies | `sdk/src/odbc/diag.rs`, `ffi/connection.rs`, `ffi/statement.rs` |
| F3 | medium | error handling / cross-tier | A contained server handler panic maps to fatal `IpcError::Protocol` and shuts down the whole environment | `sdk/src/ipc/grpc.rs`, `ffi/common.rs`, `crates/flex-odbc-server` |
| F5 | low | dead code / naming | Pipe-era `CommandSpec::parse`/`resolve_program` have no production caller after the gRPC-only switch | `sdk/src/platform.rs` |
| F6 | low | test design / duplication | The ABI tier is one 32,237-line file that reloads the same symbols in nearly every test | `sdk/abi-tests/tests/exports.rs` |

### F1 — high — best-effort teardown notifications can wait forever

- **Resolution:** fixed by `arch-f1-teardown-deadline`
  (`feat/teardown-deadline`), PR #307 (`58f664d`). Evidence in the Resolution
  section.
- Evidence: `sdk/src/odbc/ffi/statement.rs:58-75` — `notify_free_stmt` sends
  `FreeStmt` with `dbc.attributes.connection_timeout()` (`:73`) and ignores the
  reply; `sdk/src/odbc/ffi/allocation.rs:208` (`SQLFreeHandle(STMT)`) and
  `sdk/src/odbc/ffi/statement.rs:5625-5629` (`SQLFreeStmt(SQL_DROP)`) call it.
  `sdk/src/odbc/ffi/connection.rs:1375-1397` — `release_connection` sends
  `Disconnect` and `FreeConnect` with the same attribute (`:1382`).
  `sdk/src/odbc/attributes.rs:573` — `connection_timeout` defaults to `0`;
  `:553-555` — 0 maps to `None`. `sdk/src/session.rs:387-400` —
  `wait_for(None)` blocks in `receiver.recv()`. `SQLDisconnect` at
  `connection.rs:698` uses the same attribute. Contrast
  `allocation.rs:201-204`, which already bounds the best-effort `FreeEnv` with
  `env_handshake_deadline()`.
- Problem: `SQL_ATTR_CONNECTION_TIMEOUT` of 0 correctly means "no deadline" for
  user operations, but three best-effort paths whose replies are discarded
  reuse it. Against a live-but-unresponsive sidecar, `SQLFreeStmt(SQL_DROP)`,
  `SQLFreeHandle(SQL_HANDLE_STMT)`, `SQLFreeHandle(SQL_HANDLE_DBC)`, or
  `SQLDisconnect` can block a Driver Manager thread forever, defeating the
  project's bounded-IPC goal. A notification whose result is ignored has no
  reason to inherit a user-settable infinite timeout.
- Classification: spec conflict / judgment call. The code matches the phase-7
  contract (`docs/test-specs/phase-7/grpc-only-slice2-deadlines.md:247-249`
  assigns these teardown calls the connection timeout), but that contract
  conflicts with `CLAUDE.md`'s bounded-IPC goal. The fix therefore needs a
  small spec decision as well as code.
- Smallest fix: give teardown its own fixed bound (reuse
  `env_handshake_deadline()` or a short transport constant) in
  `notify_free_stmt` and `release_connection`; for `SQLDisconnect`, adopt the
  fixed teardown bound or state explicitly that a 0 connection timeout may
  block. Amend `grpc-only-slice2-deadlines.md:247-249` to match. Add mock-mode
  `hang-free-stmt`/`hang-free-connect` cases that set no timeout attributes and
  assert the call returns within the bound.
- Scope: one PR in `sdk/src/odbc/ffi/statement.rs` and `connection.rs`, plus
  the phase-7 spec amendment and a conformance test.

### F2 — medium — `SQL_DIAG_RETURNCODE` reports `SQL_ERROR` after truncation warnings

- **Resolution:** fixed by `arch-f2-diag-returncode` (`feat/diag-returncode`),
  PR #310 (`260c269`). Evidence in the Resolution section.
- Evidence: `sdk/src/odbc/diag.rs:69-78` — `DiagSink::set` stores
  `last_return_code = SQL_ERROR`; `:81-91` — `push` stores
  `SQL_SUCCESS_WITH_INFO`; `sdk/src/odbc/ffi/diagnostics.rs:138-143` and
  `:237-241` answer `SQL_DIAG_RETURNCODE` from that field. The six sites that
  return `SQL_SUCCESS_WITH_INFO` but call `set("01004", …)` are
  `sdk/src/odbc/ffi/connection.rs:1953-1955` (`SQLNativeSql`) and `:2068-2070`
  (`SQLNativeSqlW`), and `sdk/src/odbc/ffi/statement.rs:5466-5469`
  (`SQLGetCursorName`), `:5532-5535` (`SQLGetCursorNameW`), `:6193-6196` and
  `:6396-6398` (descriptor text/name, ANSI and wide). The correct pattern is
  `sdk/src/odbc/ffi/common.rs:135-137` and `:154-156`
  (`diags.push("01004", …)`).
- Problem: after any of these truncating calls the function returns
  `SQL_SUCCESS_WITH_INFO`, but a following
  `SQLGetDiagField(handle, 1, SQL_DIAG_RETURNCODE, …)` reports `SQL_ERROR`.
  ODBC requires the last call's return code. This is the same defect class as
  resolved prior finding F14; six sites did not adopt its `push`/return-code
  discipline.
- Classification: documented-rule violation (`SQL_DIAG_RETURNCODE` in
  `.claude/rules/odbc-behavior.md` and the reference; prior F14's fix).
- Smallest fix: add `DiagSink::set_warning(state, native, message)` that
  replaces the records but records `SQL_SUCCESS_WITH_INFO` (or follow `set`
  with `record_return`), and use it at the six sites. Assert
  `SQL_DIAG_RETURNCODE == SQL_SUCCESS_WITH_INFO` after each truncated call.
- Scope: one PR in `sdk/src/odbc/diag.rs` plus the two FFI files and tests.

### F3 — medium — a contained server-side handler panic tears down the environment

- **Resolution:** fixed by `arch-f3-server-panic`
  (`feat/server-panic-mapping`), PR #308 (`8f06b58`). Evidence in the
  Resolution section.
- Evidence: `crates/flex-odbc-server/src/service.rs:94-96` answers a handler
  panic with `Status::internal`; `:91-93` answers a closed session with
  `failed_precondition`. `crates/flex-odbc-server/src/session.rs:110-138`
  catches the panic and deliberately leaves the session usable.
  `sdk/src/ipc/grpc.rs:431-438` maps every status other than
  `Cancelled`/`Unavailable`/`Unauthenticated`/`PermissionDenied` to
  `IpcError::Protocol`; `:440-447` treats `Protocol` as fatal;
  `sdk/src/odbc/ffi/common.rs:202-210` calls `env.shutdown()` on a fatal
  non-timeout/non-abort error. The mapping is pinned by
  `docs/test-specs/phase-7/grpc-transport-client.md:80,102`.
- Problem: the reference server deliberately contains a per-request panic so
  the session survives, but the host classifies that same status as an
  unrecoverable protocol failure: one buggy handler call marks the transport
  dead and invalidates every connection and statement in the environment.
  `Internal` (a handled per-request failure), `FailedPrecondition`, and a
  genuinely malformed wire reply share one fatal bucket. Each half is
  individually specified; the cross-tier asymmetry is not.
- Classification: judgment call. Both halves are specified
  (`docs/test-specs/phase-7/grpc-server-sdk-rust.md:146-148,283`;
  `grpc-transport-client.md:80,102`), so this is a decision to reconcile, not
  an implementation-vs-spec bug.
- Smallest fix: decide the contract. Either add a non-fatal
  `IpcError::Server` for `Internal`/`FailedPrecondition`, reported as `HY000`
  without `env.shutdown()`, keeping fatal `Protocol` for version/id/shape
  errors; or keep the current rule and document that any server `Internal` is
  environment-fatal despite server-side containment. Add a cross-implementation
  case so host and server agree.
- Scope: one PR in `sdk/src/ipc/grpc.rs` and `ffi/common.rs`, plus the
  transport spec decision and a harness case.

### F5 — low — dead pipe-era command-line API survives the gRPC-only switch

- **Resolution:** fixed by `arch-f5-dead-command-spec`
  (`feat/platform-dead-command-spec`), PR #309 (`131787f`). Evidence in the
  Resolution section.
- Evidence: `sdk/src/platform.rs:398-426` — `CommandSpec::parse` resolves a
  relative program against `base_dir` (the DLL directory); `:469` —
  `resolve_program`. The only uses are the method's own tests
  (`:1021-1042`). The surviving setup-provider path uses
  `CommandSpec::parse_absolute` (`sdk/src/setup/provider.rs:204`, defined at
  `platform.rs:431`), which has its own resolution rule and tests.
- Problem: the host no longer spawns a sidecar command (ADR 0007), so relative
  sidecar-command resolution has no production consumer. The method and its doc
  comment describe a capability that no longer exists, and its tests imply a
  relative command is supported.
- Classification: dead/unreachable code and naming drift; judgment call on
  whether to keep a public helper.
- Smallest fix: delete `CommandSpec::parse`, `resolve_program`, and their
  tests; keep `parse_absolute`. If a relative form is deliberately retained for
  a future client, mark it test-only or document the surviving consumer.
- Scope: one PR in `sdk/src/platform.rs`.

### F6 — low — the ABI tier is one 32,237-line file with duplicated symbol loading

- **Resolution:** fixed by `arch-f6-abi-split` (`feat/abi-exports-split`),
  PR #315 (`aaae092`). Evidence in the Resolution section.
- Evidence: `sdk/abi-tests/tests/exports.rs` is 32,237 lines (30,554 non-blank) with 98 `#[test]`
  functions and 94 separate `let alloc: Symbol<…>` bindings; its `with_mock`
  helper (`:745`) is used by only 9 cases. `sdk/abi-tests/` also holds
  `auth_abi.rs`, `oauth_abi.rs`, and `setup_exports.rs`, so the export-table
  test is the outlier in size.
- Problem: the ABI tier carries the bulk of direct-ABI behavior coverage in one
  translation unit that reloads the same DLL symbols in nearly every test. That
  magnifies compile time, merge conflicts, and duplicated setup, and blurs
  which cases are boundary/ABI-specific versus behavior already covered in
  `test-harness/tests`.
- Classification: judgment call (test organization); not a functional defect.
- Smallest fix: split by domain into sibling `tests/*.rs` files (export table,
  connect/disconnect, statement execution, catalog, diagnostics, timeouts) and
  move symbol loading plus `with_mock`/fixture setup into `tests/common/mod.rs`.
  Do not reduce coverage or move cases between tiers in the same change.
- Scope: one test-only PR.

## Rejected or withdrawn (non-actionable)

- **F4 (withdrawn) — the bundled server advertises `supports_cancel` but does
  not interrupt the work.** Withdrawn by the evaluator in the one counter-round.
  `crates/flex-odbc-server/src/service.rs:84-88` advertises the bit and
  `:67-81` returns the `HY008` cancel reply while the blocking handler
  continues, which is exactly the documented contract: ADR 0002 §5
  (`docs/adr/0002-ipc-concurrency-cancellation.md:210-215`) defines
  cancellation as advisory, lets the original operation finish with `HY008`,
  and says a backend that cannot interrupt returns what it produced; the
  implementation-status note (`:318-320`) says the server SDK advertises
  `supports_cancel=true` and discards the late result. The advertised bit means
  "the sidecar processes a `CancelRequest`", not "the backend work stops", so
  it is not a false capability. The handler-lock stall is a separate
  one-data-request enforcement question, recorded in `docs/deferred.md` as a
  follow-up in the shared server crate, not part of this finding.

## Accepted by design (not findings)

- **Advisory cancellation** — ADR 0002 §5 and the phase-7 implementation-status
  note; the host's statement-cancel no-op and the server's late-result discard
  follow it (F4).
- **Setup Win32 adapters beside the engine** — `sdk/src/setup/dialog.rs`,
  `setup/src/confirm.rs`, and `setup/src/installer.rs` are the accepted
  exception to the `platform.rs` rule (ADR 0005 decision 13).
- **Cross-language sample duplication** — accepted by the prior audit; the
  shared `crates/flex-odbc-server` prevents a second server implementation.
- **`sdk/src/odbc/ffi/statement.rs` as one domain module** — ADR 0003/D16 allow
  a per-domain module; prior F12 was rejected. F6 concerns the ABI *test* file,
  not this module.
- **Registry/locking invariants** — the evaluator verified that the registry is
  never held across an object lock or I/O, fetch releases the result lock
  across the round trip, and teardown joins with a bounded runtime shutdown.
- **Documentation drift** — stale `wire-protocol.md`, `odbc-behavior.md`,
  `DEVELOPMENT.md`, `CLAUDE.md`, and the 86/87/88 export-count prose are
  already tracked in `docs/architecture/doc-code-audit.md` (D5–D17) and belong
  to the docs pass, not a new finding.
- **Protocol-error-is-fatal** — pinned by
  `docs/test-specs/phase-7/grpc-transport-client.md:80,102`; only the
  `Internal`-status consequence is questioned in F3.

## Resolution (2026-12-09)

All five accepted findings are fixed and merged. F4 remains withdrawn, and the
accepted-by-design items are unchanged.

| ID | Status | Evidence |
|---|---|---|
| F1 | fixed — PR #307 (`58f664d`) | Notification-only frees (`free_stmt`, and the `disconnect`/`free_connect` pair from `release_connection`) take the fixed 1 s `TEARDOWN_TIMEOUT`; `SQLDisconnect` deliberately keeps the DBC `SQL_ATTR_CONNECTION_TIMEOUT` (0 may block). The phase-7 spec carries the resolution and `test-harness/tests/teardown_deadline.rs` covers the no-attribute hang. |
| F2 | fixed — PR #310 (`260c269`) | `DiagSink::set_warning` records `SQL_SUCCESS_WITH_INFO`; the six truncation sites use it; ABI tests assert the return code. |
| F3 | fixed — PR #308 (`8f06b58`) | A contained handler panic maps to `IpcError::Server` and stays a per-request `HY000`; the session survives (`handler_panic_is_a_per_request_hy000_and_keeps_the_session`). |
| F5 | fixed — PR #309 (`131787f`) | Pipe-era `CommandSpec::parse`/`resolve_program` removed; `parse_absolute` remains. |
| F6 | fixed — PR #315 (`aaae092`) | `exports.rs` split into domain files with the shared loader in `tests/common/mod.rs`; no coverage moved between tiers. |

The two follow-ups noted alongside the audit remain tracked in
`docs/deferred.md`, not here: the `SQLDisconnect` `HYT01` mapping decision and
the flaky `dropped_channel_fails_fast` test.

## Suggested order

Ranked by structural impact, not effort:

1. **F1** (high) — liveness of every free/disconnect path; needs the small
   phase-7 spec decision plus a fixed teardown bound and hang tests.
2. **F3** (medium) — blast radius of one contained server panic; decide the
   host/server contract, then implement one side of it.
3. **F2** (medium) — a clean, documented-rule violation and a recurrence after
   F14; mechanical and independently reviewable.
4. **F5** (low) — dead code removal, small and isolated.
5. **F6** (low) — the largest churn with no behavior change; do it last so the
   other PRs do not conflict with the split.
