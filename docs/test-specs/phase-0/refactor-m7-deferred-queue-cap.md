# Deferred teardown queue cap (Phase 0, tooling)

Plan task: `refactor-m7-deferred-teardown-queue-cap`. Finding: accepted memory
finding M7 (low) in `docs/audits/memory/agreed-findings.md` (section "### M7", lines
335-357; summary row line 83; ledger row line 1411), tracked in
`docs/tracking/items/2026-12/M7.md` (`state: open`).

This is a **tooling** fixture, not an ODBC function capture. The ODBC reference
is silent on the host's internal deferred-teardown queue bound; the cap is
**driver-defined**, so there is no reference URL and no Reference digest. The
change adds a host queue cap and reports a dropped notice through the existing
reporter/diagnostic path; there is no wire, proto, SQLSTATE, diagnostic-template,
or public ABI change. There is no SQL Server scenario, no `ScenarioDefinition`,
no `REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, no
`docs/archive/deferred/open.md` change, and no `.claude/` write. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`, `samples/`, or
scripts changes.

The tester changes only this spec and
`test-harness/tests/deferred_queue_cap.rs` (new). The coder implements the cap
and the required in-crate unit tests in `sdk/src/sidecar.rs` only. The one-PR
scope excludes edits by the tester to `sdk/`, `docs/audits/memory/agreed-findings.md`,
`docs/tracking/`, `docs/archive/deferred/open.md`, baselines, proto, samples, scripts,
and `.claude/`.

## Scope

In scope (one PR; `sdk/src/sidecar.rs` implementation only):

1. **Fixed deferred-notice cap.** Add a private constant in
   `sdk/src/sidecar.rs`: `const MAX_DEFERRED_NOTICES: usize = 64;` (name and
   value pinned).
2. **Cap the queue in `Sidecar::notify`.** When the round-trip slot is busy
   (`self.session.try_acquire()` returns `None`):
   - below the cap: push the new `DeferredNotice` at the back and return
     `NotifyOutcome::Deferred` (unchanged); the reporter is not called.
   - at the cap (`deferred.len() >= MAX_DEFERRED_NOTICES`): `pop_front` the
     oldest notice, `push_back` the new notice (length stays
     `MAX_DEFERRED_NOTICES`), release the `deferred` mutex, then invoke the
     dropped notice's reporter with
     `Some(&IpcError::Protocol(ProtocolError::new(...)))` whose message names
     the cap and that the notice was dropped (for example "the deferred
     teardown queue is full (cap 64); the notice was dropped"). Pass the
     dropped notice's `frame` as the reporter's frame argument. Return
     `NotifyOutcome::Deferred` for the new notice. The reporter must not run
     while the `deferred` mutex is held.
3. **Below-cap behavior unchanged.** FIFO deferral, flush on slot release,
   reporter `None` on success, `Some(error)` on write failure, and the
   `SlotFlushGuard` flush before the next request are unchanged.
4. **`flush_deferred` unchanged.** Pops and writes in FIFO order; a successful
   write calls its reporter with `None`; a failed write logs, drops the
   current notice, calls its reporter with `Some(&error)`, and returns leaving
   the rest queued.
5. **Dropped notice uses the existing reporter/diagnostic path.** The dropped
   notice's reporter is the one the caller passed to `Sidecar::notify`; via the
   environment's existing reporter it calls `record_teardown_diagnostic`, which
   records `08S01` (`SqlState::CommunicationLinkFailure`) on the environment
   with the existing `"The {frame} teardown notice failed: {error}"` template
   and runs existing orphan tracking. No new diagnostic path, SQLSTATE, or
   message template is added; only the dropped notice's `IpcError` display
   text (the queue-full message) is new.
6. **Required coder unit tests.** Add the two in-crate unit tests in
   `sdk/src/sidecar.rs` `mod tests` listed below (red on the base tree; green
   after the fix). Existing sidecar deferred tests stay green unchanged.
7. **Implementation surface.** `sdk/src/sidecar.rs` only: the constant, the
   `Sidecar::notify` cap path, and the required unit tests (plus the M7 status
   text only if the architect asks for it; the tester edits neither
   `docs/audits/memory/agreed-findings.md` nor `docs/tracking/`).

Out of scope:

- No change to `MAX_DEFERRED_NOTICES` beyond the pinned value `64`, and no
  coalescing or per-connection/per-statement deduplication.
- No change to `flush_deferred`, `send_notice`, `SlotFlushGuard`, `Drop for
  Sidecar`, session slot acquisition, cancel, transport, or the `deferred`
  field's type (`Mutex<VecDeque<DeferredNotice>>`).
- No change to `TeardownFailureReporter`, `DeferredNotice`, `NotifyOutcome`,
  `record_teardown_diagnostic`/`record_teardown_error`, or
  `Environment::notify_on_impl`.
- No wire, proto, mock, sample, export-list, SQLSTATE, diagnostic-template
  (existing success/failure text), or public C ABI change.
- No ScenarioDefinition, `REQUIRED_SCENARIOS`, baseline JSON, golden list, or
  `PENDING_REPLAY` change; no `docs/archive/deferred/open.md` entry.
- No new dependency; no change to `Cargo.toml`/`Cargo.lock`; no `.claude/`
  write.

## Base state (re-verified at branch base `3d15d46e`)

- `sdk/src/sidecar.rs:244-246` — `Sidecar.deferred: Mutex<VecDeque<DeferredNotice>>`
  (field at line 246), documented as deferred teardown notices written in
  order when the slot is next free. There is no cap constant and no drop
  policy.
- `sdk/src/sidecar.rs:258-266` — `TeardownFailureReporter` (boxed
  `Fn(&str, Option<&IpcError>) + Send + Sync + 'static`) and `DeferredNotice`
  (`request`, `frame: &'static str`, `report`).
- `sdk/src/sidecar.rs:649-676` — `Sidecar::notify`: `try_acquire()` at `:657`;
  busy-slot path `:658-667` locks `self.deferred`, `push_back`s the notice
  unconditionally, and returns `NotifyOutcome::Deferred`; free-slot path
  `:669-675` wraps the slot in `SlotFlushGuard`, flushes deferred notices,
  then calls `send_notice`.
- `sdk/src/sidecar.rs:685-705` — `flush_deferred`: pops `pop_front` in a loop;
  write failure logs, calls `report(frame, Some(&error))`, and returns;
  success calls `report(frame, None)`.
- `sdk/src/sidecar.rs:1276-1280` — `Drop for Sidecar` calls `terminate`; the
  deque is dropped with the sidecar.
- `sdk/src/sidecar.rs:1590-1601` — `test_sidecar(aborts)` builds a `Sidecar`
  with a live writer channel and recording abort; `:1622-1636`
  `environment_with_test_sidecar` installs it in a registry environment with
  one connection; `:2133-2140` `exec_body`; `:2142-2147` `free_stmt_body`.
- Existing deferred/notify tests in `sdk/src/sidecar.rs` (must stay green
  unchanged): `:2364-2411`
  `a_teardown_notice_is_deferred_while_the_slot_is_busy_and_delivered_after_release`,
  `:2416-2460` `a_successful_deferred_write_reports_success_to_its_reporter`,
  `:2466-2488` `a_failed_teardown_send_reports_failed`, `:2494-2585`
  `a_failed_deferred_teardown_notice_records_08s01_on_the_environment`,
  `:2590-2630`
  `a_deferred_notice_is_written_when_the_in_flight_request_releases_the_slot`,
  `:2635-2677` `deferred_notices_are_written_in_fifo_order_when_the_slot_frees`,
  `:2683-2780`
  `a_deferred_write_on_slot_release_reports_failure_and_success_records_nothing`.
- `sdk/src/odbc/handles/env.rs:71-77` — `record_teardown_diagnostic` sets
  `SqlState::CommunicationLinkFailure`, native error 0, message
  `"The {frame} teardown notice failed: {error}"`; `:81-86`
  `record_teardown_error` also logs `crate::trace::warn`; `:1189-1193`
  `record_teardown_failure` records only `NotifyOutcome::Failed`;
  `:1222-1267` `notify_on_impl` builds the environment reporter closure and
  calls `sidecar.notify`.
- `sdk/src/odbc/ffi/statement/mod.rs:126-151` — `notify_free_stmt` calls
  `env.notify_with_orphan("free_stmt", ...)`; `SQLFreeHandle(SQL_HANDLE_STMT)`
  (`sdk/src/odbc/ffi/allocation.rs:226-243`) and `SQLFreeStmt(SQL_DROP)`
  (`sdk/src/odbc/ffi/statement/attributes.rs:514-518`) send the one `free_stmt`
  notice.
- `test-harness/src/bin/mock_sidecar/mod.rs:37-43` — `async-hold-exec-direct`
  holds `exec_direct` until `MOCK_SIDECAR_ASYNC_RELEASE` exists (bounded
  fallback), reporting `async-hold entered exec_direct`,
  `request exec_direct`, and `async-hold released exec_direct`; `:43-51` logs
  `request {name}` per dispatched request; `:1910-1912` request names use the
  wire name (`free_stmt`).
- `sdk/src/odbc/async_exec.rs:205-250` — `gate_and_poll` blocks statement calls
  with `HY010` while an async operation is in flight on the connection, so the
  harness fixture holds the slot with a synchronous `SQLExecDirect` on a second
  thread (not `SQL_ATTR_ASYNC_ENABLE`); the mock hold mode does not depend on
  host async mode.
- The M7 finding's line references (`sidecar.rs:226`, `:556-566`, `:579-597`,
  `:1122-1126`) are stale against `3d15d46e`; the verified locations above are
  normative for this spec. The finding text is not edited by the tester.

## Target contract

- `MAX_DEFERRED_NOTICES` is a private crate `usize` constant equal to `64` in
  `sdk/src/sidecar.rs`.
- `Sidecar::notify` on a busy slot queues at most `MAX_DEFERRED_NOTICES`
  notices:
  - When the deque length is below `MAX_DEFERRED_NOTICES`, it pushes the new
    notice at the back and returns `NotifyOutcome::Deferred` with no reporter
    call.
  - When the deque is at `MAX_DEFERRED_NOTICES`, it removes the oldest
    (`pop_front`) notice, pushes the new notice at the back, releases the
    `deferred` mutex, calls the dropped notice's reporter with the dropped
    frame and `Some(&IpcError::Protocol(ProtocolError::new(message)))` where
    `message` names the cap (`64`) and says the notice was dropped, and returns
    `NotifyOutcome::Deferred` for the new notice.
  - The reporter is never invoked while the `deferred` mutex is held.
  - The remaining notices are the newest `MAX_DEFERRED_NOTICES` in original
    FIFO order.
- Below the cap, behavior is unchanged: the free-slot path still flushes
  deferred notices first via `SlotFlushGuard`, `flush_deferred` is still FIFO,
  a successful deferred write calls its reporter with `None`, and a failed
  deferred write drops that notice, calls its reporter with `Some(&error)`,
  and returns leaving the rest queued.
- Through the environment reporter, a dropped notice records one `08S01`
  diagnostic on the environment: state `08S01`, native error `0`, message
  containing the dropped frame name (`free_stmt`) and the queue-full/dropped
  error text, using the existing
  `"The {frame} teardown notice failed: {error}"` template. Existing
  environment reporter effects (orphan tracking for a failed `free_stmt`) still
  run; no new path is added.
- No wire, proto, SQLSTATE, diagnostic-template, or public ABI change.

## Required coder unit tests

The `test-harness` crate cannot see `MAX_DEFERRED_NOTICES` or the `deferred`
deque, so the **red cap assertions** are in-crate unit tests in
`sdk/src/sidecar.rs` `mod tests` added in the implementation commit; the
`test-harness` fixture below is a green behavior-preservation guard.

- **Red cap assertion — `deferred_queue_cap_drops_oldest_and_reports_it` (in
  `sdk/src/sidecar.rs`):** build `test_sidecar`, hold
  `sidecar.session.request_slot()`, and queue `MAX_DEFERRED_NOTICES + 1`
  notices via `sidecar.notify` with unique `FreeStmt` statement ids (for
  example `0..=MAX_DEFERRED_NOTICES`) and per-notice reporters recording
  `(frame, error.is_some(), error message)`. Assert every call returns
  `NotifyOutcome::Deferred`; the deque length (lock `sidecar.deferred`) is
  `MAX_DEFERRED_NOTICES`; the oldest notice's reporter was called exactly once
  with frame `"free_stmt"` and `Some(error)` whose display message names the
  cap (`64`) and that the notice was dropped (and that the error is
  `IpcError::Protocol`); no other reporter was called; the remaining queued
  notices are the newest `MAX_DEFERRED_NOTICES` in FIFO order (statement ids
  `1..=MAX_DEFERRED_NOTICES` once flushed); drop the slot and call
  `sidecar.flush_deferred()`, then assert the remaining `MAX_DEFERRED_NOTICES`
  frames are received in FIFO order from the test channel and each remaining
  reporter is called exactly once with `None`; the dropped reporter is not
  called again. Red on the base tree (the deque holds 65 notices and the
  oldest reporter is never called; the constant does not exist); green after
  the fix.
- **Red environment assertion —
  `dropped_deferred_notice_records_08s01_on_the_environment` (in
  `sdk/src/sidecar.rs`):** use `environment_with_test_sidecar(test_sidecar)`,
  hold `session.request_slot()`, and queue `MAX_DEFERRED_NOTICES + 1` notices
  via `env.notify("free_stmt", &dbc, |connection_id| FreeStmt { connection_id,
  statement_id }, Some(Duration::from_secs(1)))` with rising statement ids.
  Assert every call is `NotifyOutcome::Deferred`, the deque length is
  `MAX_DEFERRED_NOTICES`, and `env.diags().records()` has exactly one record
  with `state_str() == "08S01"`, `native_error == 0`, a message containing the
  dropped frame `free_stmt` and the queue-full/dropped message (for example
  containing `cap 64` and `dropped`). Red on the base tree (65 queued, no
  diagnostic); green after the fix.
- **Existing sidecar.rs deferred tests stay green unchanged** (list in Base
  state), including FIFO ordering and the `08S01` failure cases.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib sidecar::tests -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test deferred_queue_cap -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/deferred_queue_cap.rs` is the executable form of the
behavior-preservation half of this spec. It drives the linked SDK through
`LibraryDriver` against the mock sidecar's deterministic
`async-hold-exec-direct` mode with a release file (no wall-clock hold). One
worker thread runs a synchronous `SQLExecDirect` on one statement and blocks
on the mock's hold, owning the environment's round-trip slot; the test thread
waits for `async-hold entered exec_direct`, frees other statements while the
slot is busy (below the cap), confirms no `request free_stmt` was sent yet,
writes the release file, joins the query thread, and waits boundedly for the
`request free_stmt` report lines. It asserts the deferred frames arrive after
`async-hold released exec_direct` and the environment records no `08S01`
(`SQL_DIAG_NUMBER` 0 and `SQLGetDiagRec` record 1 is `SQL_NO_DATA`). Every wait
is bounded by a 10 s deadline with a 5 ms poll; the release file is removed
after each operation; handles and the fixture environment guard are cleaned
up. Tests hold a process-global `static Mutex` around their whole body because
`SidecarConfig` mutates process-global `MOCK_SIDECAR_*` variables; acceptance
also runs `--test-threads=1`. No dependency is added and no internal helper is
pinned. The fixture does not assert the 64 cap; that red assertion is the
in-crate unit tests above.

| Test | Assertion |
| --- | --- |
| `deferred_free_stmt_notices_are_written_after_the_held_query` | Synchronous `SQLExecDirect` on one statement is held by the mock (`async-hold entered exec_direct`); three other statements are freed via `SQLFreeHandle(SQL_HANDLE_STMT)` while the slot is busy: each returns `SQL_SUCCESS` and no `request free_stmt` is reported before release; after the release file appears the query completes `SQL_SUCCESS`, exactly three `request free_stmt` lines appear after `async-hold released exec_direct`, exactly one `request exec_direct` was sent, and the environment has no diagnostic record (green guard on the base tree) |
| `a_dropped_statement_is_deferred_until_the_held_query_completes` | Same held query; one other statement is freed via `SQLFreeStmt(SQL_DROP)` while the slot is busy: returns `SQL_SUCCESS`, no `request free_stmt` before release; after release the query completes `SQL_SUCCESS`, the one `request free_stmt` line appears after `async-hold released exec_direct`, and the environment has no diagnostic record (green guard on the base tree) |

## Replay plan

- No `DriverApi` method, `SUPPORTED_CALLS`, `KNOWN_CALLS`,
  `REQUIRED_SCENARIOS`, golden list, `PENDING_REPLAY` table entry, or baseline
  JSON change.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling test (`replay: none`, `portability: host`). No SQL Server capture, no
  `ScenarioDefinition`, no baseline JSON, no deviation entry in
  `docs/archive/deferred/open.md`.
- Behavior regression is frozen by `sidecar::tests` and the full suite in the
  acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (base tree) | After implementation |
| --- | --- | --- | --- |
| `deferred_queue_cap_drops_oldest_and_reports_it` (in-crate unit test, added in implementation commit) | host-only tooling | **red**: deque holds `MAX_DEFERRED_NOTICES + 1`, oldest reporter never called, constant absent | **green** |
| `dropped_deferred_notice_records_08s01_on_the_environment` (in-crate unit test, added in implementation commit) | host-only tooling | **red**: 65 notices queued, no `08S01` diagnostic | **green** |
| `deferred_free_stmt_notices_are_written_after_the_held_query` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `a_dropped_statement_is_deferred_until_the_held_query_completes` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |

## Conflicts / pending

- None. The ODBC reference is silent on the internal deferred-teardown queue
  cap (driver-defined), so there is no reference conflict and no capture
  dependency.
- The M7 finding's `sidecar.rs` line references in `docs/audits/memory/agreed-findings.md`
  and `docs/tracking/items/2026-12/M7.md` are stale against branch base
  `3d15d46e` (recorded in Base state); the tester does not edit those files.
  No `docs/archive/deferred/open.md` entry and no delivery-tracking change.
- The harness fixture holds the slot with a synchronous `SQLExecDirect` on a
  worker thread because the host async gate blocks statement calls while an
  async operation is in flight; the mock's `async-hold-exec-direct` mode holds
  the synchronous request identically. This is a fixture detail, not a
  deviation.
