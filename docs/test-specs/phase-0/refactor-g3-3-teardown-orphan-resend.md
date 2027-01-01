# Teardown orphan resend (G3-3 / G3-X1; Phase 0, tooling/refactor)

Plan tasks: `refactor-g3-3-teardown-orphan-resend` (G3-3 and G3-X1). Findings:
accepted memory findings G3-3 and G3-X1 in
`docs/audits/memory/agreed-findings.md` (`### G3-3`, `### G3-X1`).

This is a **host-local tooling** fixture, not an ODBC function capture. There is
no ODBC reference URL and no Reference digest is needed: the change is
host-local, with no wire, proto, server, or ODBC SQLSTATE/return-code change.
There is no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, and no
`docs/archive/deferred/open.md` change. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `proto/`, `samples/`, `scripts/`, or `docs/archive/deferred/open.md`
changes. The tester changes this spec,
`test-harness/tests/teardown_orphan_resend.rs`, and the test-double mock
(`test-harness/src/bin/mock_sidecar/mod.rs`: one combined fault mode
`disconnect-and-free-connect-fail`). The coder implements the fix and unit
tests in `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/handles/env.rs`,
`sdk/src/odbc/ffi/statement/mod.rs`,
`sdk/src/odbc/ffi/statement/attributes.rs` (`SQLFreeStmt(SQL_DROP)` path via
`notify_free_stmt`), and `sdk/src/odbc/ffi/allocation.rs` as needed, extends
`sdk/src/sidecar_test_support.rs` if the fake client needs a queued notify
outcome, and updates the G3-3 and G3-X1 status in
`docs/audits/memory/agreed-findings.md` only.

## Scope

In scope (host-local; no wire change, no new request body, no new dependency, no
proto change):

1. **G3-3 — record and resend failed `free_stmt` teardown notices.**
   `notify_free_stmt` (`sdk/src/odbc/ffi/statement/mod.rs:193-209`, shared by
   `SQLFreeHandle(SQL_HANDLE_STMT)` and `SQLFreeStmt(SQL_DROP)`) currently
   discards a failed send and nothing retries. Record a failed `free_stmt` on
   the `Connection` (connection id + statement id) and resend it before the
   connection's next request. Keep the existing local success, token free, and
   `08S01` environment diagnostic.
2. **G3-X1 — record and resend failed `Connection::release` teardown notices.**
   `Connection::release` (`sdk/src/odbc/handles/connection.rs:493-526`, called
   from `sdk/src/odbc/ffi/allocation.rs:199-218`) currently discards failed
   `disconnect`/`free_connect` sends and frees the DBC token, leaking the whole
   server connection. Record failed `disconnect`/`free_connect` notices on the
   connection's session/environment (keyed by the released server connection
   id) and resend them before the next request on that session, in
   `disconnect` then `free_connect` order for the same connection. Keep the
   existing local success, token free, and `08S01` environment diagnostic.
3. **Failed deferred writes are covered too.** The existing deferred-notice
   queue in `sdk/src/sidecar.rs` (`NotifyOutcome::Deferred`, `flush_deferred`)
   already handles a busy slot. The gap is `NotifyOutcome::Failed`, including a
   failed deferred write when the slot frees. A failed deferred write must
   record the same orphan as a failed direct send (and keep the existing
   `08S01` diagnostic); a successful deferred write records no orphan.
4. **Test double.** Add one combined mock fault mode
   `disconnect-and-free-connect-fail` so one sidecar process fails both
   `disconnect` and `free_connect` replies. Test double only; no wire change.

Out of scope:

- No wire/proto/envelope change: resends reuse the existing
  `FreeStmtRequest { connection_id, statement_id }`, `DisconnectRequest
  { connection_id }`, and `FreeConnectRequest { connection_id }` bodies and the
  existing `TEARDOWN_TIMEOUT` (`sdk/src/odbc/handles/mod.rs:59`).
- No change to diagnostics text, return codes, or `record_teardown_failure`
  (`08S01` on the environment via `record_teardown_error` /
  `record_teardown_diagnostic`).
- No change to `SQLDisconnect`'s own failure handling (`SQL_SUCCESS_WITH_INFO`
  / `01002` / `HYT01`) and no orphan recording from `SQLDisconnect`'s own
  notice; this task covers `SQLFreeHandle(DBC)`'s `Connection::release` and
  statement-free notifications.
- No change to the `disconnect`-frees-all-statements contract (G3-4); do not
  edit its proto/docs. The host relies on it: a successful `disconnect` /
  `free_connect` frees all server statements under that connection.
- No change to the deferred queue's FIFO behavior, `NotifyOutcome` variants,
  the `Reservation`/process-stop contract, or `SQLFreeHandle(ENV)`/shutdown.
- No new dependency, no `Cargo.toml`/`Cargo.lock` change, no `.claude/` write,
  no existing test/expectation/baseline/test-data change, no `docs/archive/deferred/open.md`
  change.

## Base state (re-verified at `origin/main` `7e182720`)

- `sdk/src/odbc/ffi/statement/mod.rs:188-209` — `notify_free_stmt` sends
  `request::Body::FreeStmt(FreeStmtRequest { connection_id, statement_id })`
  through `env.notify("free_stmt", dbc, ..., Some(TEARDOWN_TIMEOUT))`, calls
  `env.record_teardown_failure("free_stmt", &outcome)`, and returns `()`; the
  outcome is otherwise discarded and the statement id is never retained.
- `sdk/src/odbc/ffi/statement/attributes.rs:507-511` — `SQLFreeStmt(SQL_DROP)`
  calls `notify_free_stmt(&stmt)` then `handles::free(SQL_HANDLE_STMT, ...)`;
  `SQLFreeHandle(SQL_HANDLE_STMT)` reaches the same helper at
  `sdk/src/odbc/ffi/allocation.rs:236-250` and frees the token unconditionally
  at `:254` (`handles::free`).
- `sdk/src/odbc/handles/connection.rs:493-526` — `Connection::release` resets
  attributes/caches, returns early for host-only `connection_id == 0`, else
  takes the bound session (`env.session_for_dbc(self)`), sends `disconnect`
  when `take_connected()` is true, then sends `free_connect`; both use
  `env.notify(..., Some(TEARDOWN_TIMEOUT))` and only call
  `record_teardown_failure`. Called from `SQLFreeHandle(SQL_HANDLE_DBC)` at
  `sdk/src/odbc/ffi/allocation.rs:199-218`; the token is removed at `:254`.
- `sdk/src/odbc/handles/env.rs:948-958` (`request_on`), `:992-1009`
  (`request_with_connection_then_on`), and `:1070-1099`
  (`request_with_refresh_on`) acquire the per-session slot and write the
  request frame with no teardown-orphan flush. `notify_on`/`notify`
  (`:1020-1056`) send the teardown notice with `call_deadline_on(session,
  Some(TEARDOWN_TIMEOUT))`; `record_teardown_failure` (`:1013-1017`) maps only
  `NotifyOutcome::Failed(_)` to `08S01`.
- `sdk/src/sidecar.rs:279-291` — `NotifyOutcome::{Sent, Deferred, Failed}`;
  `notify` (`:597-624`) queues a `DeferredNotice { request, frame, report }`
  (`:257-261`) when the slot is busy and returns `Deferred`; `flush_deferred`
  (`:632-651`) writes queued notices in order when the slot frees, invokes
  `report(frame, &error)` on a failed write and drops the notice, and invokes
  nothing on success; `send_notice` (`:654-713`) returns `Failed` for a server
  error reply, closed session, deadline, or protocol error.
- `sdk/src/sidecar_test_support.rs:24-193` — `FakeSidecarClient` records
  requests and has a single `set_notify_outcome` slot (`:74-76`) whose value is
  taken once by `notify` (`:137-149`); it has no queued outcome sequence and
  does not hold a `TeardownFailureReporter` to simulate a deferred-write
  failure.
- Mock fault modes and report:
  `test-harness/src/bin/mock_sidecar/mod.rs:5074` (`disconnect-fail`, returns
  `HY000` operation failure), `:5156` (`free-connect-fail`, returns `HY000`
  operation failure), `:6612` (`free-stmt-fail`, returns `HY000` operation
  failure). The report (`MOCK_SIDECAR_REPORT`) logs `request <name>` per frame
  (`:4504-4512`) and `free_stmt <connection_id> <statement_id>` per `free_stmt`
  (`:6597-6611`) before the failure reply.
- Existing tests that must stay green: `test-harness/tests/statement_free.rs`
  (`statement_free_notifies_the_sidecar`,
  `a_failed_statement_release_frees_locally_and_leaves_another_connection_usable`),
  `test-harness/tests/connection_release.rs`
  (`a_failed_connection_release_leaves_another_connection_usable`),
  `test-harness/tests/teardown_deadline.rs`, `sdk/src/sidecar.rs`
  `a_teardown_notice_is_deferred_while_the_slot_is_busy_and_delivered_after_release`
  (`:2267`), `a_failed_teardown_send_reports_failed` (`:2320`),
  `a_failed_deferred_teardown_notice_records_08s01_on_the_environment` (`:2348`),
  `sdk/src/odbc/handles/env.rs:1546` and `:1572`,
  `sdk/src/odbc/ffi/connection.rs:3186` (`SQLDisconnect` failed-notice paths).

## Target contract

### Statement-free orphans (G3-3)

- **Record.** A `free_stmt` notification for an existing statement is sent
  through the existing notify path (same `FreeStmtRequest { connection_id,
  statement_id }`, same `TEARDOWN_TIMEOUT`). When the send fails
  (`NotifyOutcome::Failed(_)`), the connection records that `statement_id` as a
  pending free for its connection id. When the send is `Deferred`, no orphan is
  recorded at call time; if the deferred write later fails while the slot
  frees, its `TeardownFailureReporter` records the same pending statement free
  on the connection (and the existing `08S01` diagnostic); a successful
  deferred write records no orphan. `NotifyOutcome::Sent` (including a
  host-only / idle-closed `Reservation::NoSession` mapping to `Sent`) records
  nothing.
- **Resend before the next request.** Before the connection's next forwarded
  request frame (any request body carrying that connection's id), the host
  attempts to resend each pending `FreeStmtRequest { connection_id,
  statement_id }` in recorded order, under the same `TEARDOWN_TIMEOUT`. The
  resend frame(s) must precede the request frame in wire/report order, and the
  request is still sent afterwards with its own reply and return code
  unchanged. A failed resend is notification-only and never fails the request.
  The resend uses the same request body and preserves the connection id and
  statement id.
- **Clear / keep.** A successful resend clears that statement id from the
  connection's pending list. A failed resend keeps it for the connection's next
  request (and records `08S01` on the environment through the existing
  `record_teardown_failure` path). Pending ids are unique; a statement id
  recorded once is resent once per request until it succeeds.
- **Scoping.** Statement-free orphans belong to the connection that freed the
  statement. A request carrying a different connection id (even on the same
  session) does not resend them. Draining/clearing them when the connection is
  disconnected or released is allowed because `disconnect`/`free_connect` frees
  all server statements for that connection (G3-4); they are not resent after
  the connection closes or before `SQLDisconnect`/`SQLFreeHandle(DBC)`.
- **Unchanged entrypoints.** `SQLFreeHandle(SQL_HANDLE_STMT)` and
  `SQLFreeStmt(SQL_DROP)` still free the local token unconditionally and return
  success; a failed initial send or failed resend still posts `08S01` on the
  environment (and logs to stderr) as today.

### Connection teardown orphans (G3-X1)

- **Record at `Connection::release`.** Release keeps its sequence: send
  `disconnect` (only when the DBC was connected) then `free_connect`, both
  through the existing notify path under `TEARDOWN_TIMEOUT`, then forget the
  DBC. The released DBC's `connection_id` is no longer backed by a handle, so
  failed notices are recorded on that connection's session/environment (keyed
  by the session and the released server connection id, in failure order), not
  on the freed `Connection` object alone. The local free return code and the
  existing `08S01` diagnostic are unchanged.
- **Release outcome table.** For one released connected connection:

  | Initial sends | Resulting pending orphans |
  |---|---|
  | `disconnect` sent, `free_connect` sent | none |
  | `disconnect` failed, `free_connect` sent | none: `free_connect` frees the server connection; do not leave a `disconnect` orphan that can never succeed |
  | `disconnect` sent, `free_connect` failed | `free_connect` only |
  | `disconnect` failed, `free_connect` failed | `disconnect` then `free_connect`, in that order |

  A disconnected DBC (release sends only `free_connect`) records only a failed
  `free_connect`. A host-only connection (`connection_id == 0`) returns before
  any send and records nothing.
- **Deferred initial sends.** `NotifyOutcome::Deferred` records no orphan at
  call time; if the deferred write later fails, its reporter records that
  frame's orphan (and the existing `08S01` diagnostic); a successful deferred
  write records none. A successful `free_connect` for a connection id
  supersedes any `disconnect` failure for that connection id, including a
  deferred `disconnect` failure reported later: no `disconnect` orphan is kept
  or resent.
- **Resend before the next request on the session.** Before the next forwarded
  request frame on that session (any connection's request on the same session,
  including another DBC's `exec_direct`/`prepare`/`fetch`/catalog/info/
  attribute request, or a session-scoped request such as a new `alloc_connect`),
  the host attempts to resend each pending connection teardown orphan for that
  session in recorded order, under `TEARDOWN_TIMEOUT`. For one connection id
  with both orphans pending, the order is `disconnect` then `free_connect`; the
  request bodies are the existing `DisconnectRequest { connection_id }` and
  `FreeConnectRequest { connection_id }` with the released connection id. The
  resend frame(s) must precede the request frame in wire/report order; the
  request is still sent afterwards with its reply and return code unchanged. A
  failed resend is notification-only and never fails the request.
- **Clear / keep.** A successful resend clears that orphan. A successful
  `free_connect` resend clears both the `free_connect` orphan and any pending
  `disconnect` orphan for the same connection id (the server connection is
  gone; a later `disconnect` could only fail). A successful `disconnect` resend
  clears only the `disconnect` orphan and leaves a pending `free_connect`. A
  failed resend keeps the orphan for the session's next request and records
  `08S01` on the environment through the existing path.
- **Scoping and lifetime.** Connection teardown orphans are scoped to the
  session that owned the released connection. A request on a different session
  (another driver key) does not resend them and never sends them to that
  session's sidecar. They are not resent on `SQLFreeHandle(ENV)`/`free_env`
  shutdown, and when the session is shut down/reopened the old sidecar's server
  state is gone, so a pending orphan need not survive a reopen to a fresh
  sidecar. A failed resend on a dead channel keeps the orphan in place (the
  existing failure path) but does not fail the application request.

### Preserved behavior

- `TEARDOWN_TIMEOUT` stays the fixed 1 s host deadline for initial sends and
  resends, independent of `SQL_ATTR_CONNECTION_TIMEOUT` and query timeouts.
- `record_teardown_failure` / `record_teardown_diagnostic` behavior and the
  `08S01` SQLSTATE on the environment are unchanged (initial and resend
  failures). No new diagnostic record type or SQLSTATE is added.
- The busy-slot deferred queue stays FIFO and non-blocking; a `Deferred`
  outcome still returns promptly without writing a frame while the slot is
  busy.
- `SQLFreeHandle(STMT)`, `SQLFreeStmt(SQL_DROP)`, `SQLFreeHandle(DBC)`, and
  `SQLDisconnect` return codes and local teardown behavior are unchanged; the
  disconnect-frees-all-statements contract (G3-4) is unchanged.

## Required coder unit tests

The behavioral fixture in `test-harness/tests/teardown_orphan_resend.rs` is the
red fixture; the following in-crate tests are the behavior oracle and must
cover the direct-failure, deferred-failure, success-clear, failed-resend-keep,
order, and scoping cases that the process-fixed mock cannot vary. Test names
below are suggested; the coverage is required.

**Test double — `sdk/src/sidecar_test_support.rs`** (only if the fake client
cannot script Deferred-then-failure):

- Extend `FakeSidecarClient` with a queued notify outcome sequence (for example
  `push_notify_outcome`, keeping `set_notify_outcome` working for existing
  tests) and capture the `TeardownFailureReporter` supplied to `notify` when
  the queued outcome is `NotifyOutcome::Deferred`. Add a way to simulate the
  deferred flush firing: on the next `notify`/`request` (or an explicit test
  helper), invoke the captured reporter with a scripted `IpcError` (failure
  path) or invoke nothing (success path). Existing fake-client users stay
  green.

**`sdk/src/odbc/ffi/statement/mod.rs` `mod tests`:**

- `failed_free_stmt_send_is_recorded_and_resent_before_the_next_request`.
  With a connected fake-sidecar environment, script `free_stmt` notify
  `Failed(IpcError::Server { ... })` and call `notify_free_stmt` (or the
  `SQLFreeHandle(STMT)`/`SQLFreeStmt(SQL_DROP)` path). Assert the environment
  records `08S01`, the connection has the statement id pending, and the next
  request on that connection (drive the `request_with_refresh_on` path used by
  `exec_direct`/statement requests) records `FreeStmtRequest` with the same
  connection/statement ids immediately before the request body. Script the
  resend as `Sent`: assert the following request records no `FreeStmtRequest`
  and the next request still records none (cleared).
- `failed_free_stmt_resend_keeps_the_orphan_for_the_next_request`. Script the
  resend as `Failed(_)`: assert the resend is retried before the following
  request, and `08S01` is recorded for each failed attempt; after a
  subsequently successful resend, a later request has no `FreeStmtRequest`.
- `failed_deferred_free_stmt_write_is_recorded_and_resent`. Script a deferred
  `free_stmt` (`NotifyOutcome::Deferred`): assert no orphan is recorded at call
  time; fire the captured reporter with an error; assert the connection records
  the statement id and `08S01`; assert the next request resends the
  `FreeStmtRequest` before its frame. Also cover a deferred write that succeeds
  (reporter not fired): no orphan, no resend.
- `free_stmt_resend_also_drives_the_connection_request_path`. Drive a request
  through `request_with_connection_then_on` (the `request_with_connection`
  path) with a pending statement free and assert the `FreeStmtRequest` frame
  precedes the request body, so both request helpers flush.

**`sdk/src/odbc/handles/connection.rs` `mod tests`:**

- `failed_release_records_and_resends_disconnect_then_free_connect`. With a
  connected fake-sidecar DBC, script both notify outcomes `Failed(_)` and call
  `release` (or the `SQLFreeHandle(DBC)` path). Assert the environment records
  `08S01` and the session/environment holds both orphans for the released
  connection id. Trigger the next request on another connection of the same
  session with both resend outcomes `Sent`: assert the fake client sees
  `DisconnectRequest`, then `FreeConnectRequest`, both with the released
  connection id, before the request body; assert the following request sends
  neither (cleared).
- `failed_disconnect_with_successful_free_connect_leaves_no_orphan`. Script
  disconnect `Failed(IpcError::Server { ... })` and free_connect `Sent`; call
  `release`; assert `08S01` is recorded, no orphan is kept for either frame, and
  the next request on the session sends no `DisconnectRequest`/`FreeConnectRequest`.
- `failed_release_resend_keeps_the_orphan`. Script both initial outcomes
  `Failed(_)`; script the resend of `disconnect` `Failed(_)` and `free_connect`
  `Sent` (or both `Failed(_)`), and assert a later request resends only the
  still-pending frame(s) in the required order. Script the resend of
  `disconnect` `Failed(_)` and `free_connect` `Sent`: the following request
  sends neither, because a successful `free_connect` clears a pending
  `disconnect` for the same connection id.
- `deferred_release_failure_records_the_orphan`. Script a deferred
  `free_connect` (and/or `disconnect`) whose captured reporter fires with an
  error: assert no orphan at `Deferred` time, then the orphan is recorded when
  the deferred write fails and the next request resends it. Also assert a
  deferred `disconnect` failure reported after `free_connect` succeeded leaves
  no orphan and sends no resend (superseded by the successful `free_connect`).
- `release_with_a_host_only_connection_records_no_orphan`. Existing host-only
  release early-return path records nothing (regression pin).

**`sdk/src/odbc/handles/env.rs` `mod tests`:**

- `teardown_orphans_are_resent_before_the_next_request_on_their_session`.
  Record a connection teardown orphan for a session and assert a request on
  that session (for example another connection's request, and a session-scoped
  request) sends the pending frame(s) before the request body under the
  teardown deadline; assert a different session's request sends nothing.
- `statement_orphans_are_scoped_to_their_connection`. Record a statement-free
  orphan for connection id 1 on a session; a request carrying connection id 2
  on the same session does not resend it; a request carrying connection id 1
  does. Connection teardown orphans on the same session are still resent before
  the connection-id-2 request.
- `failed_deferred_notice_records_the_orphan_and_08s01`. Through the
  notify/notify-on failure reporter, assert a failed deferred teardown write
  records both the existing `08S01` on the environment and the orphan on the
  owning connection/session; a successful deferred write records neither.
- Keep existing tests `a_teardown_notice_with_no_live_channel_records_no_failure`
  (`:1546`) and `a_teardown_notice_on_a_dead_channel_records_the_failure`
  (`:1572`) green.

The coder's unit tests are the behavior oracle; the fixture tests prove the
observable report-frame ordering and preserved entrypoint outcomes against the
real mock sidecar.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib handles::connection::tests -- --test-threads=1
cargo test -q -p flex-odbc --lib handles::env::tests -- --test-threads=1
cargo test -q -p flex-odbc --lib ffi::statement::tests -- --test-threads=1
cargo test -q -p flex-odbc --lib sidecar::tests -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test teardown_orphan_resend -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/teardown_orphan_resend.rs` is the executable form of this
spec. Each test builds its own `SidecarConfig::new(mock)` (mock =
`env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")`), sets `MOCK_SIDECAR_MODE` to
the named fault mode before `alloc_env()` spawns the sidecar (or leaves `ok`),
drives the FFI directly (`SQLAllocHandle`, `SQLDriverConnect`, `SQLExecDirect`,
`SQLFreeHandle`, `SQLFreeStmt`, `SQLGetDiagRec`), reads the mock report (`one
request <name>` line per frame and `free_stmt <connection_id> <statement_id>`
per `free_stmt`), and asserts frame order. It adds no dependency, no wire
change, no SQL Server capture, and no sleep; each test owns its driver
configuration lock and frees its handles. `disconnect-and-free-connect-fail`
is the one test-double mode added to
`test-harness/src/bin/mock_sidecar/mod.rs`: it makes both `disconnect` and
`free_connect` return the failure operation reply (the report still logs the
frames).

| Test | Assertion | Fixture commit (red) |
| --- | --- | --- |
| `failed_free_stmt_is_resent_before_the_connections_next_request` | G3-3: `free-stmt-fail`; `SQLFreeHandle(STMT)` returns success, token invalid, env `08S01`; the failed `free_stmt` reaches the sidecar once; after a second statement's `exec_direct`, report has a second `request free_stmt` with the same `free_stmt <conn> <stmt>` ids before `request exec_direct` | **red**: current tree sends only the initial frame |
| `failed_free_stmt_resend_is_retained_for_the_next_request` | G3-3: `free-stmt-fail`; after the failed free, two `exec_direct` requests; a `free_stmt` frame appears between the first and second `request exec_direct` (failed resend kept) | **red**: no resend between requests |
| `failed_sql_free_stmt_drop_is_resent_before_the_connections_next_request` | G3-3 drop path: `free-stmt-fail`; `SQLFreeStmt(SQL_DROP)` returns success, token invalid, env `08S01`; same resend-before-next-request assertion as the handle-free case | **red**: current tree sends only the initial frame |
| `successful_free_stmt_is_not_resent` | G3-3 green guard: default mode; successful `SQLFreeHandle(STMT)` produces exactly one `free_stmt` frame, before the next request, and none after | **green** |
| `failed_free_connect_is_resent_before_the_next_request_on_the_session` | G3-X1: `free-connect-fail`; release of a connected DBC returns success, token invalid, env `08S01`; report has one `disconnect` then one `free_connect`; after another connection's `exec_direct`, a second `request free_connect` precedes `request exec_direct`; `disconnect` is not resent | **red**: current tree sends only the initial frame |
| `failed_free_connect_resend_is_retained_for_the_next_request` | G3-X1: `free-connect-fail`; release of the first DBC then two `exec_direct` requests on the second; a `free_connect` frame appears between the two `request exec_direct` frames | **red**: no resend between requests |
| `failed_disconnect_and_free_connect_are_resent_in_order` | G3-X1 both fail: `disconnect-and-free-connect-fail`; release sends `disconnect` then `free_connect`, both fail; next request on another connection resends `disconnect` then `free_connect` in that order after the release frames and before `request exec_direct` | **red**: current tree sends only the initial two frames |
| `failed_disconnect_followed_by_successful_free_connect_leaves_no_resend` | G3-X1 green guard: `disconnect-fail`; release has failed disconnect and successful `free_connect`; local free succeeds, token invalid, env `08S01`; next request on the session sees exactly one `disconnect` and one `free_connect` overall (no resend loop, no orphan) | **green** |
| `successful_connection_release_is_not_resent` | G3-X1 green guard: default mode; successful release produces exactly one `disconnect` and one `free_connect` overall, also after another connection's next request | **green** |

Coder unit tests in the required list above are the behavior oracle for the
cases the process-fixed mock cannot vary (a successful resend clearing an
orphan, deferred-write failure reporter, scoping to session/connection, and
supersession); they are new tests written with the implementation.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification for every test in this spec: host-only tooling
  (`replay: none`, `portability: host`). No SQL Server capture, no baseline
  JSON, no `docs/archive/deferred/open.md` deviation entry.
- Behavior regression is frozen by the existing `handles::connection::tests`,
  `handles::env::tests`, `ffi::statement::tests`, `sidecar::tests`,
  `test-harness/tests/statement_free.rs`,
  `test-harness/tests/connection_release.rs`,
  `test-harness/tests/teardown_deadline.rs`, and the full suite in the
  acceptance commands, which must stay green.

Per-test outcome:

| Test | Sub-item | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- | --- |
| `failed_free_stmt_is_resent_before_the_connections_next_request` | G3-3 | host-only tooling (`replay: none`, `portability: host`) | red: failed `free_stmt` not resent | **green** |
| `failed_free_stmt_resend_is_retained_for_the_next_request` | G3-3 | host-only tooling (`replay: none`, `portability: host`) | red: failed resend not kept | **green** |
| `failed_sql_free_stmt_drop_is_resent_before_the_connections_next_request` | G3-3 | host-only tooling (`replay: none`, `portability: host`) | red: failed `SQL_DROP` free_stmt not resent | **green** |
| `successful_free_stmt_is_not_resent` | G3-3 | host-only tooling (`replay: none`, `portability: host`) | green (guard) | **green** |
| `failed_free_connect_is_resent_before_the_next_request_on_the_session` | G3-X1 | host-only tooling (`replay: none`, `portability: host`) | red: failed `free_connect` not resent | **green** |
| `failed_free_connect_resend_is_retained_for_the_next_request` | G3-X1 | host-only tooling (`replay: none`, `portability: host`) | red: failed resend not kept | **green** |
| `failed_disconnect_and_free_connect_are_resent_in_order` | G3-X1 | host-only tooling (`replay: none`, `portability: host`) | red: failed pair not resent in order | **green** |
| `failed_disconnect_followed_by_successful_free_connect_leaves_no_resend` | G3-X1 | host-only tooling (`replay: none`, `portability: host`) | green (guard; must stay green after implementation) | **green** |
| `successful_connection_release_is_not_resent` | G3-X1 | host-only tooling (`replay: none`, `portability: host`) | green (guard) | **green** |
| Required coder unit tests in `ffi/statement/mod.rs`, `handles/connection.rs`, `handles/env.rs` (and fake client extension in `sidecar_test_support.rs`) | G3-3 and G3-X1 | host-only tooling (`replay: none`, `portability: host`) | new with implementation | **green** |

## Conflicts / pending

- **Successful-resend clear is unit-tested, not fixture-tested.** The mock's
  fault mode is fixed for the sidecar process, so a fixture resend in
  `free-stmt-fail` / `free-connect-fail` / `disconnect-and-free-connect-fail`
  mode necessarily fails again. The fixture therefore proves ordering and
  failed-resend retention; "a successful resend clears the orphan" is proven by
  the required coder unit tests with `FakeSidecarClient` (and by the green
  guards that a successful initial send is not resent).
- **Combined mock mode added (test double only).** The plan allows a combined
  mode so both `disconnect` and `free_connect` fail in one sidecar process; the
  tester added `disconnect-and-free-connect-fail` to
  `test-harness/src/bin/mock_sidecar/mod.rs` (both reply with the existing
  `HY000` failure operation; the report still logs the frames). No wire change.
- **`SQLDisconnect`'s own failed notice is out of scope.** Its existing
  `01002`/`HYT01`/shutdown handling is not changed and does not feed the
  `Connection::release` orphan list; the task covers `Connection::release`
  (G3-X1) and statement-free notifications (G3-3) only.
- No ODBC reference conflict, no capture dependency, no baseline change, and no
  pending replay entry. No `docs/archive/deferred/open.md` change.
- The coder updates only the G3-3 and G3-X1 status rows/sections in
  `docs/audits/memory/agreed-findings.md`; G3-4's proto/docs stay untouched.
