# Agreed architecture findings

Produced by the two-agent anti-pattern audit (2026-12-05) on `main` @ `390d45d`.

- Inputs: `docs/architecture/code-map.md` (cartographer) and
  `docs/architecture/design-review.md` (evaluator, findings F1–F14).
- Reconciliation: the cartographer accepted 11 of 14; the evaluator's one
  counter-round moved F1 and F14 to accepted; F12 was withdrawn. **13 accepted,
  1 rejected, 0 disputed.**
- No source code was changed by this audit.

These are findings, not a rewrite plan. Each is scoped to one reviewable PR.
Fix them through the normal roles (`odbc-coder` for code, architect for docs).

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| F1 | high | concurrency | The deadline starts after the frame write; a wedged sidecar blocks an ODBC call in `write_frame` | `sdk/src/sidecar.rs` |
| F2 | med | lifetime | `terminate` kills only the direct child; a grandchild holding stdout hangs the reader join | `sdk/src/sidecar.rs`, `platform.rs` |
| F3 | med | conformance | `SQL_MAX_CONCURRENT_ACTIVITIES=1` is advertised but not enforced (D17) | mock + 3 samples |
| F4 | med | error handling | Malformed reply is `08001` on exec-direct/fetch but `HY000` elsewhere | `ffi/statement.rs` |
| F5 | med | duplication | client-simulator's export list drifted; fixture says exported calls are missing | `tools/client-simulator`, fixture |
| F6 | low | error handling | `SQLDisconnect` reports `08001` where ADR 0002 says `08S01` | `ffi/connection.rs` |
| F7 | low | test design | Export checks are one-directional; an extra export passes both gates | ABI tests, `scripts/test.ps1` |
| F8 | low | docs | Comments/README/DEVELOPMENT/roadmap describe replaced behavior | docs + comments |
| F9 | low | dead code | Four unreferenced connect/disconnect proto messages | `proto/connection.proto` |
| F10 | low | test design | ABI env setup and `SidecarConfig::drop` are not exception-safe | ABI tests, harness |
| F11 | low | test design | Fetch-all loops have no bound; a success-forever regression hangs CI | harness tests |
| F13 | low | ownership | No aggregate parameter-size cap before the 64 MiB frame limit | `odbc/convert/parameter.rs` |
| F14 | low | error handling | `SQL_DIAG_RETURNCODE` reports `SQL_ERROR` after a warning-only success | `ffi/diagnostics.rs`, `odbc/diag.rs` |

### F1 — high — the deadline does not cover the frame write

- **Resolved:** `feat/ipc-spine-fixes` — a writer thread bounds the frame write
  with the request deadline.
- Evidence: `sdk/src/sidecar.rs:318-333` writes the frame; the deadline is armed
  only afterwards (`:335-347`). `sdk/src/ipc/frame.rs:23-35` is an unbounded
  `write_all`/`flush`. `send_cancel` takes the same writer mutex
  (`sdk/src/sidecar.rs:368-372,421-424`), so a concurrent `SQLCancel` cannot
  unblock it; only `terminate` (`:451-469`) can, reachable from another thread.
- Problem: a sidecar that stops reading fills the pipe; the next request larger
  than the pipe buffer blocks before the deadline exists. A single-threaded
  caller can block past `ipc.timeout.ms` in `SQLExecute`/`SQLFetch`/
  `SQLDisconnect`/`SQLFreeHandle(ENV)`. The deferred note `docs/deferred.md:1142-1147`
  understates this (it assumes `shutdown` always intervenes).
- Fix: bound the write with the same deadline — a dedicated writer thread with
  `recv_timeout`, or a watchdog that calls `terminate` on expiry. Test: `hang`
  mode + a frame larger than the pipe buffer, assert `08001` within the deadline.
- Scope: one PR in `sdk/src/sidecar.rs` (+ a test).

### F2 — medium — `terminate` can hang on an inherited stdout

- **Resolved:** `feat/ipc-spine-fixes` — a per-environment Job Object reaps the
  sidecar tree on `terminate`.
- Evidence: `sdk/src/sidecar.rs:219-248` pipes the child; `:451-469` kills/reaps
  the direct child then `join`s the reader, blocked in `read_frame`
  (`:601-620`). The Job Object (`platform.rs:313-374`) only kills at host exit.
- Problem: `implementation.cmd` is a full command line, so a wrapper can spawn
  the real sidecar as a grandchild inheriting stdout; killing the wrapper does
  not close it, so `SQLFreeHandle(ENV)`/`Drop` hangs.
- Fix: per-environment Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`
  terminated in `terminate`, then join; or close the read handle /
  `CancelSynchronousIo` to bound the join; or validate `implementation.cmd` is
  the sidecar itself.
- Scope: one PR in `sdk/src/sidecar.rs` (+ `platform.rs`).

### F3 — medium — advertised concurrency limit is not enforced (D17)

- **Resolved:** `feat/concurrency-limit` — the mock and the three CSV backends
  track one active statement per connection and return the captured
  `SQL_ERROR`/`HY000` busy error from a second statement's cursor-opening
  operation; `concurrency_limit_second_statement_busy` replays green against
  the mock and all three samples. The sidecar cannot observe a host-local
  cursor close (docs/deferred.md).
- Evidence: `sdk/src/odbc/info.rs:72` returns 1; D17 (`docs/roadmap.md:316-326`)
  says the sidecar enforces one active statement and returns the busy SQLSTATE;
  Phase 2 is marked done (`:716`). The mock and all three CSV backends key
  cursors by `(connection, statement)` with no busy check
  (`samples/*/…CsvBackend`, `test-harness/src/bin/mock_sidecar.rs:736-740`).
- Problem: two statements on one connection can hold cursors alternately while
  the driver advertises one; no test catches it.
- Fix: enforce the D17 busy state in the mock and three backends, or record that
  the value is advisory for CSV-only samples and stop deriving it from D17.
  Add a two-statement conformance test either way.
- Scope: one PR across mock + samples.

### F4 — medium — malformed reply SQLSTATE varies by call site

- **Resolved:** `feat/sqlstate-consistency` — data-path and established
  unexpected well-formed replies, including fetch success with no page, are
  `HY000`; transport errors stay `08S01`. Establishing-phase unexpected
  replies in `ffi/allocation.rs`/`ffi/env.rs` remain `08001` per ADR 0002.
- Evidence: `sdk/src/odbc/ffi/statement.rs:124-131,1123-1132,1133-1142` map an
  unexpected well-formed reply to `08001`; prepare/execute/describe-param and
  the catalog adapters use `HY000` (`:296-302,607-613,935-941,2023-2029`). The
  wire rule says protocol errors are `HY000`
  (`.claude/rules/wire-protocol.md:56-57`); ADR 0002 keeps `08001` for
  establishing.
- Fix: map unexpected well-formed bodies (and fetch-success-with-no-page) to
  `HY000`; keep `08S01` for transport errors. Add a `transport_failures` case.
- Scope: one PR in `ffi/statement.rs` + tests.

### F5 — medium — client-simulator export list drifted

- **Resolved:** `feat/client-sim-exports` — the simulator derives its ANSI and
  direct sets from the checked-in `sdk/abi-tests/exported-symbols.txt`, the
  pending reasons report against that list, and the fixture's
  `knownMissingFunctions` drops the now-dispatched calls. Wiring the ABI test
  and `scripts/test.ps1` to the shared list landed in
  `5-export-check-bidirectional`.
- Evidence: `tools/client-simulator/src/direct.rs:21-46` omits landed ANSI
  exports; `replay.rs:181-191` reports them as "not exported"; the checked-in
  `test-data/power-bi/import/power-bi-import.json` still lists exported calls as
  missing and predates later `DISPATCH_CALLS` entries.
- Fix: derive `ANSI_EXPORTS`/`DISPATCH_CALLS` from one checked-in list (add it to
  D2's shared files), correct the "not exported" wording, regenerate the fixture.
- Scope: one PR (tool + fixture).

### F6 — low — `SQLDisconnect` uses `08001` on an established connection

- **Resolved:** `feat/sqlstate-consistency` — an established `SQLDisconnect`
  maps a transport failure to `08S01` and an unexpected reply to `HY000`;
  `08001` remains only for establishing.
- Evidence: `sdk/src/odbc/ffi/connection.rs:595-601,603-614`; pinned by
  `test-harness/tests/transport_failures.rs:93-103`. ADR 0002 (`:82-89`) says
  `08S01` mid-operation; `SQLGetInfo` already does (`connection.rs:443-449`).
- Fix: `08S01` on the transport branch, `HY000` for an unexpected reply; update
  the test.
- Scope: one PR (can share with F4 if the tests are in one file).

### F7 — low — one-directional export checks

- Evidence: `sdk/abi-tests/tests/exports.rs:428-441` and
  `scripts/test.ps1:140-145` only assert expected names are present; extras pass.
- Fix: compare the actual `SQL*` export table both ways from one checked-in list.
- Scope: one PR (ABI test + script).

### F8 — low — documentation and comment drift

- Evidence: `sdk/src/odbc/attributes.rs:160-162`,
  `sdk/src/odbc/ffi/statement.rs:1176-1179`, `sdk/src/ipc/mod.rs:3-4`,
  `DEVELOPMENT.md:481-492,566-569`, `README.md:35-37`,
  `docs/roadmap.md:719`.
- Fix: rewrite each to current behavior; `ipc/mod.rs` must say a socket/gRPC
  transport needs its own ADR and is not an `ipc.mode`.
- Scope: one docs/comment PR.

### F9 — low — dead proto messages

- Evidence: `proto/connection.proto:28-46` defines `ConnectResponse`,
  `DriverConnectRequest`, `DriverConnectResponse`, `DisconnectResponse`; no
  consumer uses them (envelope replies with `OperationResponse`).
- Fix: delete them; standalone messages, so no field tags change.
- Scope: one PR.

### F10 — low — test environment cleanup is not exception-safe

- Evidence: `sdk/abi-tests/tests/exports.rs:935-937` sets three env vars and
  `:1246-1249` removes them after long assertion blocks;
  `test-harness/src/lib.rs:156-170` `remove_var`s instead of restoring.
- Fix: RAII `EnvGuard` (save + restore on `Drop`) used in ABI tests and
  `SidecarConfig`.
- Scope: one test-only PR.

### F11 — low — unbounded fetch loops

- **Resolved:** `feat/fetch-loop-bounds` — each of the four listed loops caps at
  `MAX_FETCH_ROWS = 2 * 100 + 1` (two host pages plus one) and panics if a
  `SQL_SUCCESS` arrives past the cap, so a success-forever sidecar fails instead
  of hanging. The sibling catalog test files named in `docs/deferred.md` keep
  the pattern and are a follow-up.
- Evidence: `test-harness/tests/statement_columns.rs:123-133`,
  `statement_tables.rs:87-97`, `statement_row_count.rs:64-70`,
  `statement_get_type_info.rs:109-119`.
- Fix: bound each loop (e.g. `PAGE_SIZE * 2 + 1`) and assert on overflow.
- Scope: one test-only PR.

### F13 — low — no aggregate parameter-size cap

- Evidence: `sdk/src/odbc/convert/parameter.rs:28-30` caps one parameter at
  1 MiB; `:62-81` collects all bindings with no running total; the 64 MiB frame
  limit is applied only in `write_frame` (`ipc/frame.rs:16,24-35`).
- Fix: accumulate the encoded size and fail with `HY090` before allocating past
  `MAX_FRAME_BYTES`.
- Scope: one PR.

### F14 — low — `SQL_DIAG_RETURNCODE` after a warning-only success

- **Resolved:** `feat/diag-returncode` — `DiagSink` records the operation's
  return code (`clear` success, `set` error, `push` success-with-info), both
  adapters report it, and a warning-only call reports `SQL_SUCCESS_WITH_INFO`.
  Describe-column and column-attribute truncation now `push` their `01004`
  instead of an error `set`, and `record_return` records `SQL_NO_DATA` for the
  fetch, get-data, and unset-catalog paths.
- Evidence: `sdk/src/odbc/ffi/diagnostics.rs:138-148,241-251` report `SQL_ERROR`
  whenever any record exists; warning pushes (`common.rs:134-135,153-154`,
  `connection.rs:207,271,404-405`) create records on `SQL_SUCCESS_WITH_INFO`.
- Problem: a `01004`/`01S02`/`01S07` warning reports `SQL_ERROR` as the last
  return code, which can make an application treat truncation as failure.
- Fix: record the last return code in `DiagSink` and report it from both
  adapters; add an ABI assertion after a truncation call.
- Scope: one PR.

## Rejected (non-actionable)

- **F12 — dead descriptor/registry helpers.** `unbind_parameter` is coherent
  planned descriptor-API surface and `live_handles` is test-only; no caller
  confusion or dead-contract risk was demonstrated, and it is not worth a
  standalone cleanup PR. Revisit when the descriptor field API lands.

## Accepted by design (not findings)

Cross-language duplication in the three samples; the ABI tier's own type aliases
and constants; `ffi/statement.rs` as one domain module (ADR 0003/D16); the
host-local close path (D19); the DM-gated parent-teardown race; the recorded
`SQLGetData` and malformed-success deviations; sample-level cancellation, idle
reuse, async, the DM 3.x path, and the remaining wide surface (all deferred).

## Suggested order

1. **F1** (high, correctness of the IPC deadline) and **F2** (liveness of
   `free_env`) first — both in `sidecar.rs`.
2. **F4 + F6** together (SQLSTATE consistency), then **F3**, **F5**.
3. The low items as small independent PRs, **F8** (docs) last so it records the
   final behavior.
