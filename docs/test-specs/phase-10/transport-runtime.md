# Transport runtime: envelopes, keepalive, module lifetime, panic firewall (Phase 10, host infrastructure)

Plan task: `10-transport-runtime`. This slice is host transport
infrastructure, not a new ODBC entrypoint. It has no SQL Server capture: it
adds no baseline scenario and changes no `test-data/expected/*`,
`REQUIRED_SCENARIOS`, the golden replay set, or `PENDING_REPLAY`. The baseline
tool is not run.

Methods are named after the ODBC entrypoint without the `SQL` prefix:
`set_stmt_attr`, `cancel_handle`, `exec_direct`, `connect`; host
infrastructure adds `request_with_refresh`, `wait_until`, `acquire_until`,
`shared_runtime`, `apply_keepalive`, `pin_module`, `present`, `dismiss`, and
`run_call`.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancelhandle-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagrec-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### `set_stmt_attr` — SQLSetStmtAttr

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

SQLSTATE rows this slice depends on (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |

`SQL_ATTR_QUERY_TIMEOUT` (verbatim from the same page's statement-attribute
table):

> SQL\_ATTR\_QUERY\_TIMEOUT (ODBC 1.0) | An SQLULEN value corresponding to the
> number of seconds to wait for a SQL statement to execute before returning to
> the application. If *ValuePtr* is equal to 0 (default), there is no timeout.
> If the specified timeout exceeds the maximum timeout in the data source or is
> smaller than the minimum timeout, **SQLSetStmtAttr** substitutes that value
> and returns SQLSTATE 01S02 (Option value changed). Note that the application
> need not call **SQLCloseCursor** to reuse the statement if a **SELECT**
> statement timed out. The query timeout set in this statement attribute is
> valid in both synchronous and asynchronous modes.

The attribute is "the number of seconds to wait for a SQL statement to
execute". `0` is "no timeout" for the ODBC attribute. ADR 0044 removed the
transport-liveness backstop `TransportMaxCallMs`: a call whose ODBC deadline is
`0`/absent waits without a host deadline, and keepalive detects a dead peer.

### `cancel_handle` — SQLCancelHandle

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

SQLSTATE rows this slice depends on (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by [SQLGetDiagRec](sqlgetdiagrec-function) in the argument *\*MessageText* buffer describes the error and its cause. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |

Comments (verbatim):

> If there are no operations in progress on *Handle* the call to
> **SQLCancelHandle** has no effect.

> If a function is being executed when **SQLCancelHandle** is called on another
> thread to cancel the function, it is possible for the function to succeed and
> return SQL\_SUCCESS before the cancel can take effect. A call to
> **SQLCancelHandle** has no effect if the operation completed before
> **SQLCancelHandle** was able to cancel the operation.

A cancel with nothing to cancel is `SQL_SUCCESS`; this slice moves the
SQLSTATE for the remaining outcomes into the ODBC layer and leaves the
outcomes themselves unchanged.

### `execute` — SQLExecute

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_STILL\_EXECUTING,
> SQL\_ERROR, SQL\_NO\_DATA, SQL\_INVALID\_HANDLE, or SQL\_PARAM\_DATA\_AVAILABLE.

SQLSTATE rows this slice depends on (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |

### `SQLGetDiagRec` — the diagnostic record

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_NO\_DATA, or SQL\_INVALID\_HANDLE.

Comment (verbatim):

> **SQLGetDiagRec** retrieves only the diagnostic information most recently
> associated with the handle specified in the *Handle* argument.

`08S01`, `HY000`, `HY008`, `HYT00`, and `HYT01` above are the records this
slice asserts through `SQLGetDiagRec`.

## Decision sources

- `docs/audits/architecture/agreed-findings.md` §G1-1 and the Grok table row 3.3:
  `Sidecar` runs OAuth and synthesizes ODBC SQLSTATEs; the refresh/retry loop
  moves to `odbc::auth::RetryPolicy` called from
  `Environment::request_with_refresh`; clone the body only when
  `refresh.is_some() && supports_auth_refresh()`.
- `docs/audits/memory/agreed-findings.md` §4.2 (the unconditional `body.clone` is
  covered here; the residual `request.clone()` is a bounded transient) and
  §4.3 (one process-wide runtime, which reverses ADR 0007's per-transport
  runtime wording).
- `docs/audits/security/agreed-findings.md` §G6-10: no h2/TCP keepalive and `None`
  deadlines wait forever; the host half lands here as keepalive. ADR 0044
  removed the transport backstop deadline this slice originally added.
- `docs/audits/ffi/agreed-findings.md` §G5-23 (threads outlive the DLL: pin the
  module, join `Presenter`) and §G5-29 (`run_call` panic degrades to a
  timeout: catch and always resolve).
- ADR 0003 §4: the FFI layer stays thin; domain behavior lives on the owning
  object.
- ADR 0007 decisions 3 (a missed deadline cancels only the RPC and keeps the
  session), 6 (gRPC is the only transport), and 7 (per-request deadlines come
  from the ODBC attributes; `0` waits without an ODBC deadline).
- ADR 0009 decision 6 (reactive mid-session refresh; acquisition and retry
  SQLSTATEs).
- The reference's `SQL_ATTR_QUERY_TIMEOUT` `0` is "no timeout". ADR 0044
  removed the transport backstop this slice originally added, so a `0`
  attribute waits without a host deadline; keepalive detects a dead peer.

## Defect summary

1. **Transport owns ODBC policy.** `sdk/src/sidecar.rs:27` imports
   `odbc::auth`; `request_with_refresh_until` (`:437`) owns the refresh/retry
   loop and synthesizes SQLSTATEs at `:324` (`HY008`), `:463-472` (`HY008`,
   `28000`), `:508-512` and `:535-541` (`08S01`), `:550-555` (`HY000`,
   `HY008`). `CancelOutcome::sql_state` (`sdk/src/session.rs:245-259`) creates
   `HYC00`/`HY000`/`08001`; `cancel_outcome` (`:750-790`) defaults an empty
   server state to `HY000`. `request_with_refresh_until` clones the body
   unconditionally at `:446`.
2. **A runtime per transport.** `GrpcTransport::start`
   (`sdk/src/ipc/grpc.rs:86-119`) builds a multi-thread Tokio runtime per
   transport and `GrpcAbort::close` (`:463-465`) shuts it down. Two
   environments therefore run two runtimes; `GrpcSender::send` clones the
   request at `:377`.
3. **No keepalive; `None` waits forever.** `tls_endpoint`
   (`sdk/src/ipc/grpc.rs:133-145`) sets only `connect_timeout`; the plaintext
   test constructor (`:79-84`) does the same. `Session::wait_until`
   (`sdk/src/session.rs:594-609`) calls `recv()` with no bound when the
   deadline is `None`; `request_as` (`sdk/src/sidecar.rs:318-321`) uses the
   unbounded `request_slot()`; `Channel::begin_reopen_until`
   (`sdk/src/odbc/handles/channel.rs:229-289`) waits forever for `None`;
   `Environment::acquire` (`sdk/src/odbc/handles/env.rs:326-332`) passes
   `None` through.
4. **Threads outlive the DLL.** `launcher::Entry::start_idle_thread`
   (`sdk/src/launcher.rs:301-315`), `device_prompt::Presenter::present`
   (`sdk/src/platform.rs:1835-1860`), and `GrpcTransport::start` spawn threads
   with no `GetModuleHandleExW(...PIN...)`; `Presenter::dismiss`
   (`sdk/src/platform.rs:1863-1884`) takes the `JoinHandle` and drops it
   without joining.
5. **`run_call` panic leaves the caller waiting.** `run_call`
   (`sdk/src/ipc/grpc.rs:521-574`) registers `in_flight` at `:529` and removes
   it at `:549`; a panic in `shared.record` or a lock skips both the removal
   and the results send, so `GrpcReceiver::recv` (`:408`) blocks until the
   request's deadline.

## Required behavior

1. `Sidecar` speaks envelopes only. It imports no `odbc::auth`; the
   refresh-and-retry loop lives in `odbc::auth::RetryPolicy` and is called
   from `Environment::request_with_refresh`. No SQLSTATE literal appears in
   non-test `sdk/src/sidecar.rs` or `sdk/src/session.rs`. The queued-cancel
   result and the refresh outcomes travel as transport-neutral values; the
   ODBC layer (`odbc/response.rs`, `odbc/ffi/cancel.rs`, `odbc/auth.rs`) is the
   only place that creates `HY008`, `28000`, `08S01`, `HYC00`, `08001`, and the
   empty-state `HY000` default.
2. The `request::Body` is cloned only when
   `refresh.is_some() && sidecar.supports_auth_refresh()`; every other data
   request moves its body. A retry clone is made once, before the first send.
3. One process-wide Tokio runtime (`OnceLock<Runtime>`, four worker threads,
   thread name `flex-odbc-grpc`) serves every transport. A transport close
   drops its channel and ends its dispatch task before `SQLFreeHandle(ENV)`
   returns; the shared runtime is never shut down. The gRPC send moves the
   request instead of cloning it.
4. Both endpoint constructors set
   `.http2_keep_alive_interval(30 s)`, `.keep_alive_timeout(10 s)`,
   `.keep_alive_while_idle(true)`, and `.tcp_keepalive(60 s)`.
5. There is no `TransportMaxCallMs` registry value (ADR 0044): a stale value
   is ignored, and the host applies no transport backstop.
6. A `None` ODBC deadline waits without a host deadline: the slot wait, the
   reopen wait, the reopen handshake and connection restore, the response wait,
   the refresh/retry stages, and the cancel acknowledgement block until the
   reply or a transport failure. An explicit
   ODBC deadline still computes one absolute instant at entry and maps expiry
   to the operation's existing timeout mapping: `IpcError::Timeout` -> `HYT00`
   for a query or login deadline, `HYT01` for a connection deadline, or
   `08S01`/`08001` on the establish path. No new `IpcError` class is
   introduced.
7. The module is pinned once, before the first background spawn, in
   `launcher::start_idle_thread`, `Presenter::present`, and
   `GrpcTransport::start`, with
   `GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
   GET_MODULE_HANDLE_EX_FLAG_PIN, ...)`. `Presenter::dismiss` posts
   `WM_CLOSE`, then keeps and joins the thread handle under a bounded wait
   (1 s) before dropping it. `Drop for Presenter` still dismisses.
8. `run_call`'s spawned body is wrapped so a panic always removes the
   in-flight entry and sends one per-request error on the results channel
   (`IpcError::Server { code: "HY000" }`). The caller returns promptly with
   that error; the session stays usable and the transport is not marked dead.
9. A cancel targets only the environment's own in-flight request: a cancel in
   one environment never reaches another environment's session.

## Scenarios

One line per test; every test is a host test, not a `ScenarioDefinition`. Each
line names how a potentially blocking wait is bounded.

Unit — `cargo test -p flex-odbc --lib`:

- `exec_direct`/`request_with_refresh`: `a_data_request_without_a_refresh_context_clones_no_body` — a `28000` reply for a non-refresh request is surfaced with no retry frame and no body clone (`refresh_clone_count()` stays 0); the test's responder uses `recv_timeout(2 s)`.
- `exec_direct`/`request_with_refresh`: `a_refresh_retry_clones_the_body_once` — an OAuth2 `28000` with the capability refreshes and retries with exactly one body clone and one `refresh_auth` frame; the responder uses `recv_timeout(2 s)`.
- `cancel_handle`: `cancel_outcome_preserves_an_empty_server_sql_state` — a `CancelResponse { success: false, sql_state: "" }` maps to `Rejected { sql_state: "" }`; no wait.
- `cancel_handle`: `cancel_outcomes_map_to_sqlstates_in_the_odbc_layer` — `cancel_sql_state`: `NoOperation`/`Accepted` -> `None`, `Unsupported` -> `HYC00`, `Rejected("")` -> `HY000`, `Rejected("08003")` -> `08003`, `Transport` -> `08001`; no wait.
- `exec_direct`/`request_with_refresh`: `retry_policy_maps_refresh_failures_to_sqlstates` — acquisition timeout -> `HY008`, acquisition error -> `28000`, rejected reply (empty -> `HY000`, `08003` -> `08003`), malformed reply -> `HY000`, transport failure on the refresh/retry -> `08S01`, cancelled -> `HY008`; no wait.
- `exec_direct`/`request`: `the_transport_sources_create_no_odbc_sqlstates` — the non-test source of `sdk/src/sidecar.rs` and `sdk/src/session.rs` (split at `mod tests`) contains no `"HY008"`, `"HYC00"`, `"HY000"`, `"28000"`, `"08S01"`, or `"08001"` literal; no wait.
- `connect`/`shared_runtime`: `two_transports_share_one_process_runtime` — two plaintext transports report the same runtime pointer and two runtime uses; bounded by the test server's `WAIT` (2 s) address handshake.
- `free_handle`/`shared_runtime`: `a_transport_close_keeps_the_shared_runtime_alive` — after `SessionAbort::close`, the shared runtime still executes a task and the server's live connection count reaches 0 within `WAIT` (2 s).
- `connect`/`apply_keepalive`: `both_endpoint_constructors_apply_keepalive` — the TLS endpoint builder and the plaintext constructor each apply the keepalive settings (`keepalive_endpoint_count()` reaches 2); bounded by the test server's `WAIT` (2 s).
- `connect`/`wait_until`: `a_none_deadline_waits_without_a_timeout` — a `None` deadline with a sender that answers after 50 ms delivers the reply; the test's join is bounded by 5 s. Seam test: red before because `wait_until` was unimplemented; it does not pin the backstop removal (the conformance tests do).
- `connect`/`call_deadline`: `call_deadline_keeps_an_explicit_instant_and_leaves_none_unbounded` — `call_deadline(Some(t))` keeps `t` and a positive report budget, `call_deadline(None)` has `at: None`, and an already-expired instant reports 1 ms; no wait.
- `connect`/`reopen`: `reopen_with_no_deadline_waits_past_the_handshake_constant` — with `ENV_HANDSHAKE_TIMEOUT_OVERRIDE` at 50 ms and a responder that sleeps 150 ms, `ensure_sidecar_on(&session, None)` succeeds (the reopen handshake runs under the caller's ODBC deadline, not the 30 s constant); the responder's 150 ms sleep bounds the wait.
- `connect`/`reopen`: `reopen_handshake_reports_the_callers_budget` — a responder that sleeps 200 ms misses a 100 ms `CallDeadline::after`; the error is `IpcError::Reestablish` whose message says "within 100 ms" (the caller's budget, not the time left); the responder's 200 ms sleep bounds the wait.
- `connect`/`run_call`: `a_panicking_call_task_reports_hy000_and_keeps_the_transport_usable` — an injected task panic returns `IpcError::Server { code: "HY000" }` under 2 s (the request deadline is 5 s), then a second request succeeds; the second request uses `WAIT` (2 s).
- `present`/`dismiss`: `present_then_dismiss_joins_the_prompt_thread` — a test body waits on a release channel; `dismiss` releases it and joins under 1 s; the start wait is `recv_timeout(2 s)`.
- `present`/`pin_module`: `presenting_pins_the_module_before_the_thread_starts` — `present` records the `Presenter` pin site; the body release wait is `recv_timeout(2 s)`.
- `connect`/`pin_module`: `the_transport_pins_the_module_before_the_first_spawn` — a plaintext transport records the `Transport` pin site; bounded by the test server's `WAIT` (2 s).
- launcher/`pin_module`: `starting_the_idle_thread_pins_the_module_first` — `start_idle_thread` records the `Launcher` pin site. The idle thread is process-lifetime (it waits on the entry's condvar and never joins), so the test does not join it; the test binary's exit bounds it.

SDK conformance — `test-harness/tests/transport_runtime.rs` (in-process TLS
`GrpcServer`; every wait bounded by `WAIT` (2 s) or a 2 s elapsed assertion):

- `exec_direct`: `an_unbounded_query_timeout_is_not_cut_off_by_a_transport_backstop` — a stub holds `ExecDirect`; with a stale `TransportMaxCallMs=500` and `SQL_ATTR_QUERY_TIMEOUT=0`, the call is still pending after 800 ms; after the block is released `SQLExecDirect` succeeds (session usable).
- `connect`: `an_unbounded_login_timeout_is_not_cut_off_by_a_transport_backstop` — a stub holds `Connect`; with a stale `TransportMaxCallMs=500` and `SQL_ATTR_LOGIN_TIMEOUT=0`, the call is still pending after 800 ms; after the block is released `SQLDriverConnect` succeeds.
- `cancel_handle`: `a_cancel_in_one_environment_does_not_affect_another` — two environments on one server; A's `ExecDirect` is held and cancelled (`SQL_SUCCESS`, A `HY008`), while B's `SQLExecDirect` succeeds while A is in flight; both workers are joined under 2 s.

SDK conformance — `test-harness/tests/oauth_flows.rs` (existing `auth-refresh*`
mock modes; unchanged, GREEN regression pins):

- `exec_direct`: `rejected_token_refreshes_and_retries_once_end_to_end` — the refresh/retry loop still produces one `refresh_auth` frame and a successful retry after the policy moves to the ODBC layer; bounded by `WAIT`.
- `exec_direct`: `second_rejection_is_not_retried` — a second `28000` is surfaced, no loop; bounded by `WAIT`.
- `exec_direct`: `refresh_acquisition_failure_surfaces_28000` and `malformed_refresh_reply_is_hy000` — the acquisition and malformed-reply SQLSTATEs are unchanged; bounded by `WAIT`.
- `exec_direct`: `a_cancelled_refresh_reports_hy008` — a connection cancel during the refresh span makes the original operation `HY008`; bounded by `WAIT`.

## Expected outcomes

| Call | Return | SQLSTATE | Handle | Match |
| --- | --- | --- | --- | --- |
| non-refresh `28000` reply | surfaced reply, 0 body clones | `28000` | n/a | n/a |
| OAuth2 `28000` with the capability | retry succeeds, 1 body clone | none | n/a | n/a |
| `cancel_outcome` with an empty server state | `Rejected { sql_state: "" }` | n/a | n/a | n/a |
| `cancel_sql_state(Unsupported)` | `Some("HYC00")` | n/a | n/a | n/a |
| `cancel_sql_state(Rejected(""))` | `Some("HY000")` | n/a | n/a | n/a |
| `cancel_sql_state(Rejected("08003"))` | `Some("08003")` | n/a | n/a | n/a |
| `cancel_sql_state(Transport)` | `Some("08001")` | n/a | n/a | n/a |
| refresh acquisition timeout | `HY008` | `HY008` | n/a | n/a |
| refresh acquisition failure | `28000` | `28000` | n/a | n/a |
| malformed `refresh_auth` reply | `HY000` | `HY000` | n/a | n/a |
| transport failure on refresh/retry | `08S01` | `08S01` | n/a | n/a |
| source scan of `sidecar.rs`/`session.rs` | no SQLSTATE literal | n/a | n/a | n/a |
| two transports | same runtime pointer, 2 uses | n/a | n/a | n/a |
| transport close | shared runtime alive, 0 live connections | n/a | n/a | n/a |
| TLS + plaintext endpoints | keepalive applied twice | n/a | n/a | n/a |
| `wait_until(None)` with a delayed reply | reply delivered | n/a | n/a | n/a |
| `call_deadline(None)` | `at: None` | n/a | n/a | n/a |
| injected task panic | `IpcError::Server { code: "HY000" }` under 2 s; second request succeeds | n/a | n/a | n/a |
| `present` then `dismiss` | joined under 1 s | n/a | n/a | n/a |
| `present` | `Presenter` pin site recorded | n/a | n/a | n/a |
| plaintext transport | `Transport` pin site recorded | n/a | n/a | n/a |
| `start_idle_thread` | `Launcher` pin site recorded; idle thread left waiting | n/a | n/a | n/a |
| `SQLExecDirect`, query timeout 0, stale 500 ms `TransportMaxCallMs` | still pending after 800 ms, then `SQL_SUCCESS` | none | STMT | n/a |
| `SQLDriverConnect`, login timeout 0, stale 500 ms `TransportMaxCallMs` | still pending after 800 ms, then `SQL_SUCCESS` | none | DBC | n/a |
| A's `SQLCancel` while A executes | `SQL_SUCCESS`; A `SQL_ERROR` | `HY008` on A | STMT | n/a |
| B's `SQLExecDirect` while A is in flight | `SQL_SUCCESS` | none | STMT | n/a |
| existing `auth-refresh` end-to-end | unchanged | unchanged | STMT | n/a |

## Replay plan

- `DriverApi` methods needed: none new. No `ScenarioDefinition` is added, so no
  P/Invoke wrapper or `ScenarioContext` change is needed.
- Replay test location and scenario filter: unit tests in
  `sdk/src/session.rs`, `sdk/src/sidecar.rs`, `sdk/src/config.rs`,
  `sdk/src/ipc/grpc.rs`, `sdk/src/platform.rs`, `sdk/src/launcher.rs`, and
  `sdk/src/odbc/ffi/cancel.rs`; SDK conformance in
  `test-harness/tests/transport_runtime.rs`; existing regression pins in
  `test-harness/tests/oauth_flows.rs` and
  `test-harness/tests/ipc_deadline.rs`. No scenario filter.
  `REQUIRED_SCENARIOS`, the golden `replayable_scenarios_are_the_expected_set`,
  and the `PENDING_REPLAY` table are unchanged. The SQL Server baseline tool is
  not run.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: body-clone counts, runtime pointer identity and use count,
  keepalive endpoint count, `IpcError::Timeout`/`Server` variants, pin-site
  bits, elapsed-time bounds, `SQLGetDiagRec` SQLSTATEs and message text, and
  the server's live-connection count. `step_matches` is not used.
- Outcome for every scenario: no scenario is a baseline case. Every scenario is
  a host test whose replay class is `replay: n/a`, `portability: n/a`.
  - RED before implementation, by seam (`unimplemented!()`): the two
    `request_with_refresh` clone-count tests, the ODBC-layer
    `cancel_outcomes_map_to_sqlstates_in_the_odbc_layer` test (plus the two
    cancel-ack sidecar tests and
    `a_db_cancel_during_an_auth_config_round_trip_maps_support`, which now
    read that mapping), the
    `retry_policy_maps_refresh_failures_to_sqlstates` test, the two
    `shared_runtime` tests, the `apply_keepalive` test, the `wait_until` and
    `call_deadline` tests, the `run_call` panic test, the two `Presenter`
    tests, the launcher pin test, and the transport pin test.
  - RED before implementation, by behavior: the source scan
    (`sidecar.rs`/`session.rs` still carry SQLSTATE literals) and
    `cancel_outcome_preserves_an_empty_server_sql_state` (the empty state is
    currently defaulted to `HY000`).
  - RED before implementation, by behavior at the boundary: the
    `TransportMaxCallMs` conformance tests are red because the value is not
    read and `None` waits forever. Each call runs on a worker joined under
    `WAIT`, so a missing reply reports a failure instead of wedging the test
    binary. ADR 0044 inverted the expectation: the tests now assert that a
    stale `TransportMaxCallMs` does not cut off a `0` timeout. The
    `reopen_with_no_deadline_waits_past_the_handshake_constant` unit test is
    red before ADR 0044 because the reopen handshake used the 30 s constant
    (shortened to 50 ms) and timed out before the 150 ms responder.
  - GREEN before implementation, regression pins (no behavior change in this
    slice): `a_cancel_in_one_environment_does_not_affect_another`, the
    `oauth_flows.rs` refresh tests, and
    `ipc_deadline::cancel_reaches_a_queued_statement_without_sending_it`.
- Cross-implementation: the conformance tests drive the real
  `flex-odbc-server` crate in-process, so the keepalive/backstop and cancel
  isolation exercise the real server. No new cross-implementation scenario is
  added: the samples have no fault-injection surface for a held call.

## Test seams the coder must wire

The tests name the smallest surface that pins each behavior. The coder owns the
final shape; if a name changes, the test changes with it. Every seam is an
`unimplemented!()` body (or a `#[cfg(test)]` hook) in an implementation file.

- `Session::call_deadline(deadline: Option<Instant>) -> CallDeadline` in
  `sdk/src/session.rs`; `CallDeadline { at: Option<Instant>, report: Duration }`
  carries `None` for an unbounded wait. `wait_until`, `acquire_until`, and the
  sidecar's `request_as`/`notify`/`send_cancel` pass the optional instant
  through. There is no `TransportMaxCallMs` config seam (ADR 0044).
- `Sidecar::refresh_clone_count() -> usize` (test-only) in `sdk/src/sidecar.rs`
  — counts the body clones the conditional-clone helper performs; the helper
  clones only when a refresh retry is possible.
- `session::cancel_outcome` keeps the server's `sql_state` verbatim;
  `odbc::cancel_sql_state(&CancelOutcome) -> Option<&str>` in
  `sdk/src/odbc/ffi/cancel.rs` owns `HYC00`/`HY000`/`08001` and the empty
  default. `CancelOutcome::sql_state` is removed. A malformed cancel stays a
  transport-neutral `Rejected { sql_state: "" }` with its own message, mapped
  to `HY000` by the ODBC layer, rather than a synthesized state in
  `session.rs`.
- `odbc::auth::RetryPolicy` in `sdk/src/odbc/auth.rs` with the moved refresh
  reply classification and the pure SQLSTATE mappings the unit test calls:
  acquisition timeout -> `HY008`, acquisition error -> `28000`, rejected reply
  (empty -> `HY000`), malformed -> `HY000`, transport -> `08S01`, cancelled ->
  `HY008`. `Environment::request_with_refresh` calls it.
- `ipc::grpc::shared_runtime() -> &'static Runtime`,
  `ipc::grpc::runtime_use_count()` (test-only),
  `ipc::grpc::apply_keepalive(Endpoint) -> Endpoint`,
  `ipc::grpc::keepalive_endpoint_count()` (test-only), and
  `ipc::grpc::inject_call_panic(request_id: u64)` (test-only) in
  `sdk/src/ipc/grpc.rs`. `start` uses the shared runtime, both endpoint
  constructors call `apply_keepalive`, and `run_call` wraps its body so a
  panic removes the in-flight entry and sends
  `IpcError::Server { request_id, code: "HY000", message }`.
- `platform::PinSite`, `platform::pin_module(PinSite) -> Result<(), PlatformError>`,
  and `platform::pinned_sites() -> u32` (test-only) in `sdk/src/platform.rs`.
  `launcher::start_idle_thread`, `Presenter::present`, and
  `GrpcTransport::start` call `pin_module` before their first spawn.
- `device_prompt::Presenter::with_body_for_test(body: impl FnOnce(Receiver<()>) + Send + 'static)`
  (test-only) and the bounded join in `dismiss`: test mode sends on the
  body's release channel, then joins the thread handle under 1 s and drops
  it.

## Conflicts / pending

- No SQL Server capture applies: the behavior is host transport lifetime,
  liveness, and layering, and no server response can express a hung sidecar or
  an unloaded DLL.
- ADR 0044 removed the transport backstop and the `TransportMaxCallMs` value;
  a `0` attribute waits without a host deadline and keepalive detects a dead
  peer. No new `IpcError` class is introduced; `IpcError::Timeout` keeps the
  operation's timeout mapping for explicit ODBC deadlines.
- The `auth_config` and `refresh_auth` stages share the same
  `request_with_refresh` bound and the same timeout mapping as `connect`; the
  conformance tests assert the `connect` path and the unit tests assert the
  refresh mapping, so no separate blocked-`auth_config` server mode is added.
- `sdk/src/ipc/grpc.rs:377`'s `request.clone()` removal has no observable
  test (the clone is a transient copy); it is an acceptance item, not a
  scenario.
