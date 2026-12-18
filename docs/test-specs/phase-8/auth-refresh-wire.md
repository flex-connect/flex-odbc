# Mid-session OAuth2 token refresh wire contract (Phase 8)

Tasks: `8-oauth-refresh-contract` (this contract, lane 2), `8-oauth-refresh-wire`
(host and mock, lane 1), and `8-oauth-refresh-samples` (Rust/C#/Java sidecars,
lane 1), amended by `8-oauth-sidecar-config` (owner decision 2026-12-17: the
sidecar is the admin-configured source of truth for OAuth2 provider and client
configuration). Frozen contract for the coder; the architect owns this file.

Normative sources: ADR 0009 decision 6 as amended (the reactive refresh
contract), the Reference digest and shared contract in `README.md`, and RFC 6749
§6 (Refreshing an Access Token). The Microsoft ODBC reference is silent on
mid-session credential refresh; ADR 0009 decides it, and the SQLSTATE meanings
(`28000`, `08003`, `08S01`, `HY000`, `HY008`) come from Appendix A and the
`SQLConnect`/`SQLDriverConnect` pages cited in `README.md`.

There is no ODBC entrypoint and no SQL Server capture for this contract.
`task-tester` is not applicable: no baseline scenario, `REQUIRED_SCENARIOS`
change, or replay assertion exists. The oracle is the host tests named below and
the mock-sidecar modes. No `function-baselines.json` / `query-baselines.json`,
`test-data/expected/*`, `REQUIRED_SCENARIOS`, or export-table change is part of
any of the three tasks.

**F7 amendment (2026-12-10).** Architecture finding F7 closes the host-side
acquisition gap: the blocking OAuth2 token exchange is inside the
connection-cancel span and is bounded by one whole-exchange deadline. The
contract below is frozen for the coder; no wire-protocol, proto, baseline,
`REQUIRED_SCENARIOS`, or export-table change is part of it. The coder
implements the behavior and the tests; this file is the contract only.

## Reference digest — SQLCancelHandle

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancelhandle-function?view=sql-server-ver17
(fetched 2026-12-10). The page is silent on mid-session token refresh; ADR 0009
decisions 6 and 11 remain the oracle for refresh semantics, and this digest
freezes only the cancel-path text the contract relies on.

### Returns

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE

> | SQLSTATE | Error | Description |
> | --- | --- | --- |
> | 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
> | HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by SQLGetDiagRec in the argument \*MessageText buffer describes the error and its cause. |
> | HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
> | HY010 | Function sequence error | An asynchronously executing, statement-related function was called for one of the statement handles associated with the Handle, and HandleType was set to SQL_HANDLE_DBC. The asynchronous function was still executing when SQLCancelHandle was called. (DM) The HandleType argument was SQL_HANDLE_STMT; an asynchronously executing function was called on the associated connection handle; and the function was still executing when this function was called. (DM) SQLExecute, SQLExecDirect, or SQLMoreResults was called for one of the statement handles associated with the Handle and HandleType was set to SQL_HANDLE_DBC, and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. SQLBrowseConnect was called for ConnectionHandle, and returned SQL_NEED_DATA. This function was called before the browsing process completed. |
> | HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
> | HY092 | Invalid attribute/option identifier | HandleType was set to SQL_HANDLE_ENV or SQL_HANDLE_DESC. |
> | HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
> | HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through SQLSetConnectAttr, SQL_ATTR_CONNECTION_TIMEOUT. |
> | IM001 | Driver does not support this function | (DM) The driver associated with the Handle does not support the function. |

### Argument rules

> *HandleType* [Input] The type of the handle on which to cancel processing. Valid values are SQL_HANDLE_DBC or SQL_HANDLE_STMT.
>
> *Handle* [Input] The handle on which to cancel processing.
>
> If *Handle* is not a valid handle of the type specified by *HandleType*, SQLCancelHandle returns SQL_INVALID_HANDLE.

### Canceling Functions Executing on Another Thread

> In a multithread application, the application can cancel an operation that is running on another thread. To cancel the operation, the application calls SQLCancelHandle with the handle used by the function, but on a different thread. The driver and operating system determine how the operation is canceled. The SQLCancelHandle return code indicates whether the driver processed the request, returning either SQL_SUCCESS or SQL_ERROR (no diagnostic information is returned). If processing on the original function is canceled, the original function returns SQL_ERROR and SQLSTATE HY008 (Operation canceled).
>
> If a function is being executed when SQLCancelHandle is called on another thread to cancel the function, it is possible for the function to succeed and return SQL_SUCCESS before the cancel can take effect. A call to SQLCancelHandle has no effect if the operation completed before SQLCancelHandle was able to cancel the operation.

Also verbatim: "If there are no operations in progress on *Handle* the call to
SQLCancelHandle has no effect."

## Decision: reactive refresh only

v1 freezes **one** mid-session path: the sidecar reports a rejected access token
on an operation response, the host acquires a fresh token, sends it to the
sidecar, and retries the failed operation **once**. The host does **not**
proactively refresh near expiry. The cache's 60-second reuse margin
(ADR 0009 §6) stays a connect-time cache rule; it never triggers a mid-session
refresh. The two paths are never both implied.

Rationale: only the sidecar and the data source know that a token was rejected
(early expiry, revocation, or clock skew); a proactive-expiry host rule cannot
recover from those and would need a shared clock. The reactive path is the one
that fixes the observed failure, and it is bounded to one extra acquisition and
one retry.

## Wire contract (protocol version stays 1)

The additions are capability-gated, like cancellation (ADR 0002): no existing
field changes and `PROTOCOL_VERSION` is not bumped.

```proto
message Request {
    // existing fields 1-2 and oneof body entries 10-36
    RefreshAuthRequest refresh_auth = 37;   // new oneof body entry
}
message Response {
    // existing fields 1-2 and oneof body entries 10-14 and 30
    RefreshAuthResponse refresh_auth = 15;  // new oneof body entry
}
message HelloRequest {
    // existing fields 1-6
    bool supports_auth_refresh = 7;  // the host can send refresh_auth
}
message HelloResponse {
    // existing fields 1-6
    bool supports_auth_refresh = 7;  // the sidecar can accept refresh_auth
}
message RefreshAuthRequest {
    uint64 connection_id = 1;
    OAuth2Auth auth = 2;             // access token only; no refresh token or secret
}
message RefreshAuthResponse {
    bool success = 1;
    string sql_state = 2;
    string error_message = 3;
}
```

- `OAuth2Auth` is the message frozen in `auth-wire.md` §3. Reusing it makes the
  access-token-only rule structural: it has no refresh-token or client-secret
  field.
- `Request.refresh_auth` takes the normal ordered data-channel slot. It is not
  an out-of-band control frame like `cancel = 30`; every data request serializes
  through one transport (ADR 0002), so no other operation is in flight while the
  host refreshes.
- An implementation that does not understand entry 37 or 15 treats it as a
  protocol error (`HY000`), as it does today for any unknown envelope entry.
  Capability gating keeps the host from sending it to such a sidecar.

## Capability and version gating

- The feature is enabled **only when both hello bits are true**:
  `HelloRequest.supports_auth_refresh` (the host can send the frame) and
  `HelloResponse.supports_auth_refresh` (the sidecar can accept it).
- Host advertises true only if it implements this contract. A sidecar that does
  not advertise true never receives `refresh_auth`; the host surfaces the
  operation's `28000` unchanged. This is exactly today's behavior.
- A sidecar that advertises true but talks to a host that does not is never
  sent the frame; nothing changes.
- The bit is unrelated to `supports_auth_material` / `supports_auth_config`:
  a sidecar can accept material and not refresh, or accept refresh and not the
  structured auth-config exchange. Only an OAuth2 connection ever triggers the
  feature.

## Rejection signal

- When the data source rejects the connection's access token during a data
  operation, the sidecar returns the ordinary `OperationResponse` with
  `success = false` and `sql_state = "28000"`.
- The sidecar must check the access token **before** performing any part of the
  operation. A rejection leaves the connection, statement, cursor, and any
  result state unchanged, so the host may safely retry the same logical
  operation.
- Only an operation on an **OAuth2** connection, with the capability enabled,
  treats that reply as a refresh trigger. Basic, UID-only, anonymous, bearer,
  and API-key connections surface `28000` unchanged.
- The trigger is any data-operation reply that can carry `success = false` /
  `28000`: `OperationResponse` for `prepare`, `execute`, `exec_direct`,
  `fetch`, and the catalog requests, and `GetInfoResponse` for `get_info`.
  `describe_param` has its own reply and is **not** a refresh trigger in v1;
  its failure is surfaced unchanged, and the next operation can still trigger
  a refresh.
- The host does not further classify the `28000`. A non-token authorization
  failure may cause one wasted refresh and retry; the second `28000` is
  surfaced, so the behavior stays bounded.

## Host acquisition and retry rules

1. The operation fails with `28000` on an OAuth2 connection and the capability
   is on. The host discards the rejected token for this attempt.
2. The host asks the process-global token cache for a fresh token under the
   connection's existing partition key (ADR 0009 §6):
   - The token that was just rejected is discarded and never reused.
   - With a cached refresh token, request a new access token with
     `grant_type=refresh_token`; a rotated `refresh_token` replaces the cached
     one. One configured deadline, the sidecar provider `http_timeout_ms`
     (0 = default 30000), bounds the whole host-side exchange (see "Cancel and
     deadline interaction").
   - A different, unexpired token that another connection already refreshed for
     the same partition key may be reused instead of making a new request.
   - Mid-session acquisition is **non-interactive only**: it never opens a
     browser, displays a device code, or prompts. It does not start a new
     authorization-code or device-code flow, and it does not repeat a
     client-credentials grant. A rejected client-credentials token therefore
     surfaces `28000` and the application reconnects.
3. If acquisition fails (no refresh token; `invalid_grant`; the token endpoint
   returns an OAuth `error`, a malformed body, a non-success status, a network
   or TLS failure, or a timeout), the original operation returns
   `SQL_ERROR`/`28000` and no `refresh_auth` frame is sent. `invalid_grant`
   evicts the cache entry. The diagnostic names the failure category (and the
   OAuth `error` code when present) and never the raw body or a token value.
4. On success the host sends `Request.refresh_auth` with the connection's
   `connection_id` and the new access token, then resends the **same logical
   operation exactly once** under a new `request_id` with the new token.
5. If the sidecar replies `success = false`, the host surfaces the reply's
   `sql_state` on the original operation (`08003` for a closed connection,
   `HY000` for malformed material, or the sidecar's own state, including
   `28000`) and does **not** retry.
6. A second `28000` from the retried operation is surfaced to the application
   and **not** retried. Any other reply (success, another SQLSTATE,
   `SQL_NO_DATA`) is surfaced normally. There is no loop and no queue of
   deferred operations.
7. Only the application's currently blocked call is retried. The host does not
   replay earlier completed calls or speculative work.

## Sidecar behavior

- On `Request.refresh_auth`, the sidecar validates the target connection:
  - Unknown, already closed (`SQLDisconnect`), or freed connection: reply
    `success = false`, `sql_state = "08003"`; send no diagnostic to the host and
    change nothing.
  - Malformed `OAuth2Auth` (missing kind, empty `access_token`, or `token_type`
    other than `Bearer` case-insensitively): reply `success = false`,
    `sql_state = "HY000"`; keep the previously held token.
  - Valid material: atomically replace the held access token (and its expiry,
    scope, and issuer), zeroize the previous copy, and reply `success = true`.
    Later operations on that connection use the new token.
- The sidecar must never fall back to parsing the connection string after a
  refresh; the refreshed material is authoritative until the next refresh or
  disconnect.
- A sidecar that does not advertise the bit must not be sent the frame. If one
  arrives anyway (a peer bug), the sidecar rejects it as unsupported
  (`HY000`) and does not process it. Do not add a lazy "accept anyway" path.
- `SQLDisconnect` drops and zeroizes the connection's copy and ends refresh for
  it. A later frame for that `connection_id` is `08003`. `SQLFreeHandle(DBC)`
  removes the connection entirely.

## Failure and SQLSTATE mapping

| Condition | SQLSTATE |
|---|---|
| Refresh acquisition fails: no refresh token, `invalid_grant`, OAuth `error`, malformed response, token-endpoint network/TLS failure, or the provider `http_timeout_ms` | `28000` on the original operation, no frame sent |
| Sidecar replies `success = false` for a well-formed `refresh_auth` | the reply's `sql_state` on the original operation (`08003` closed, `HY000` malformed, or the sidecar's own state, including `28000`); no retry |
| Malformed `RefreshAuthResponse`, or an unexpected response body for `refresh_auth` | `HY000` on the original operation |
| `refresh_auth` or retry misses `ipc.timeout.ms`, or the transport fails | `08S01` on the original operation, sidecar killed and reaped (ADR 0002); no retry |
| Cancel wins during the rejection/acquisition/refresh/retry span | `HY008` on the original operation; nothing further is sent: no retry, and no `refresh_auth` frame if the cancel won before it |
| Operation rejected again with `28000` after a successful refresh and retry | `28000`, surfaced once; no further retry |

`08001` stays a connection-establishment state. A mid-session token-endpoint
failure is reported as `28000` on the operation because the call is already
established and needed authorization; the transport category stays in the
diagnostic text. The connection remains open with the rejected token, and a
later call attempts one refresh again.

## Cancel and deadline interaction

- The application observes one blocking operation that internally spans
  rejection, acquisition, `refresh_auth`, and the single retry. The **host-side
  acquisition is inside the connection-cancel span**: the blocking token
  exchange observes the same DBC cancellation window as the rest of the
  operation. The host checks that window at three points before doing more
  work: (a) before the token `POST`, (b) after the `POST` returns and before
  the `refresh_auth` frame, and (c) after the frame and before the retry. A
  cancel that arrives while the `POST` is outstanding aborts that request (the
  production adapter makes an in-flight request abortable) and is observed
  before any further work, so it cannot leak into a frame or a retry.
- A connection-level `SQLCancelHandle(SQL_HANDLE_DBC, dbc)` that wins anywhere
  in that span makes the original operation `SQL_ERROR`/`HY008` **and
  suppresses both the `refresh_auth` frame and the retry**. On cancel the host
  synthesizes `HY008` on the original operation and sends neither the
  `refresh_auth` frame nor the retry request. This
  holds in the host-side acquisition window, which needs no
  `supports_cancel` bit and sends no sidecar frame: the cancel signals the
  host-local window and abandons the acquisition. The cancel itself follows
  ADR 0009 decision 11's another-thread path: it returns `SQL_SUCCESS` and
  posts no diagnostic on the DBC; the original operation owns the `HY008`
  record.
- Once the `refresh_auth` or retry frame is on the wire it is the connection's
  in-flight request: the existing connection-cancel path targets it, and the
  sidecar answers `CancelRequest` for the refresh like any other in-flight
  request, under the existing `supports_cancel` rule.
- **Advisory only with no request in flight.** Cancellation is advisory and
  the call is a `SQL_SUCCESS` no-op only when no request is in flight and no
  host-side acquisition window is open — the operation completed first, or
  there is nothing to cancel. A cancel while the acquisition window is open is
  not advisory: it abandons the acquisition and returns `HY008` on the original
  operation as above. The no-operations-in-progress rule in the reference
  digest ("If there are no operations in progress on *Handle* the call to
  SQLCancelHandle has no effect") covers the no-request-in-flight case and
  nothing wider.
- A statement-level `SQLCancel` keeps exactly its existing behavior: it is
  advisory, writes no frame, and does not abort the internal refresh or retry.
  It returns `SQL_SUCCESS` when the sidecar advertises `supports_cancel`, or
  `HYC00` when it does not and a statement operation is in flight. This
  section does not change the statement-level rule. Asynchronous execution
  stays off (`SQL_ATTR_ASYNC_ENABLE` on is `HYC00`).
- A canceled operation is never refreshed.
- **One configured deadline.** When no cancel arrives, one configured deadline
  — the sidecar provider `http_timeout_ms` (0 = default 30000) — bounds the
  entire host-side token exchange
  (resolve, connect, send, and receive together). WinHTTP's four independent
  per-phase bounds from `WinHttpSetTimeouts` must not sum into the operation's
  bound; the adapter enforces the configured value as one whole-exchange
  deadline. A stalled exchange surfaces `28000` on the original operation
  after roughly one deadline, with no `refresh_auth` frame sent.
- Each wire request carries its own `ipc.timeout.ms` deadline; the retry does
  not inherit or extend the original request's remaining budget. A missed
  deadline is `08S01` and kills the sidecar, so no retry follows a transport
  failure.
- Interactive consent timeouts (the sidecar provider `interactive_timeout_ms`,
  0 = default 300000, `HY008`) do not apply: mid-session acquisition never
  enters an interactive flow.

## Lifetime, cache, and redaction

- The access token is **per connection** on the sidecar; the cache is
  process-global and in-memory (ADR 0009 §6). After `SQLDisconnect` the sidecar
  copy is gone, but a refreshed token and any rotated refresh token remain in
  the cache for a later connect in the same process.
- `RefreshAuthRequest` carries `connection_id` and `OAuth2Auth` only. It never
  carries the refresh token, the client secret, `code_verifier`, or the
  connection string beyond what the connection already holds.
- Diagnostics and logs never include a token value; the OAuth `error` code is
  reported, never the raw body. The sidecar's `error_message` is category text
  only.
- The mock report records `request refresh_auth` (and the fact of a replacement)
  but never the token value. A unique sentinel access token must not appear in
  `MOCK_SIDECAR_REPORT`, the sidecar stderr tail captured through the test
  harness's new bounded accessor (a bounded tail, so a chatty sidecar cannot
  exhaust the test process; any occurrence fails the assertion),
  `SQLGetDiagRec` text, or `OAuth2Config`'s `Debug`.
- The sidecar zeroizes the replaced token, and the host zeroizes its
  intermediate copies (existing `Secret<T>` rules).

## Mock sidecar modes (README shared contract)

Extend `test-harness/src/bin/mock_sidecar.rs`, following the existing
single-mode fault-injection pattern. The default `ok` mode advertises neither
`supports_auth_refresh` nor any auth bit, preserving today's tests.

| `MOCK_SIDECAR_MODE` | Hello bit | Behavior |
|---|---|---|
| `auth-refresh` | true | Reject the first post-connect data operation with `28000`; accept and store the new token after `refresh_auth`; the retry and later operations succeed. Records `request refresh_auth` without the token. |
| `auth-refresh-reject` | true | Advertise true, but reply `success = false`, `sql_state = 28000` to `refresh_auth`; the original operation is `28000` with no retry. |
| `auth-refresh-malformed` | true | Advertise true and reply with an unrelated body, so the host sees `HY000`. |
| `auth-refresh-closed` | true | Advertise true and treat the connection as closed (`08003`). |
| `auth-refresh-hang` | true | Advertise true, read the frame, never reply (host deadline → `08S01`). |
| `auth-refresh-cancel` | true | Advertise `supports_auth_refresh` and `supports_cancel`; reject the first operation with `28000`, hold the refresh open, and answer a `CancelRequest` targeting it (`accepted`/`success`), so the original operation returns `HY008`. |
| `auth-reject-no-refresh` | false | Reject every data operation with `28000` and never receive `refresh_auth`; proves the capability gate. |

- A mode that rejects the token (`MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE = 28000`
  from the README shared contract) is reused for the first rejection. The mock
  must stop rejecting after one accepted `refresh_auth`, so a correct host
  retries exactly once and succeeds. A `MOCK_SIDECAR_AUTH_REJECT_COUNT` (default
  1) allows a test to reject twice and prove the host does not loop.
- The mock validates a received `RefreshAuthRequest`: a known open
  `connection_id`, exactly one `OAuth2Auth` kind, a non-empty `access_token`,
  and a `Bearer` `token_type`; a violation is `HY000`.
- The mock must not record the access token; it records the request name and
  whether it replaced the token.
- `auth-refresh-cancel` is the only refresh mode that also advertises
  `supports_cancel`; without that bit the existing cancel path would return
  `HYC00` for a connection with an operation in flight, not `HY008`.

## Required tests

All waits are bounded (2 s). Tests that mutate `MOCK_SIDECAR_*`, the
process-global cache, or the process-global `ScriptedTransport` run with
`--test-threads=1`. No real network and no real TLS in the default gate; the
token endpoint is the `ScriptedTransport` seam. A stalled-endpoint test blocks
the token `POST` until the cancel window or the configured deadline is
observed; it never sleeps for an unbounded time. The coder adds a
`ScriptedTransport` token mode whose `POST` stays blocked until the request
deadline passes or the test releases it at teardown, and which records the
`timeout` value it received.

### Unit (`sdk/src/oauth/`, `sdk/src/odbc/auth.rs`, `sdk/src/odbc/ffi/cancel.rs`, `sdk/src/session.rs`, `sdk/src/sidecar.rs`)

| Test | Contract |
|---|---|
| `refresh_triggers_only_on_28000_for_an_oauth2_connection_with_the_capability` | A `28000` on an OAuth2 operation refreshes; a non-OAuth2 family, a missing bit, or another SQLSTATE does not. |
| `refresh_request_carries_only_the_access_token` | The frame has `connection_id` and `OAuth2Auth`; no refresh token, client secret, or `code_verifier`. |
| `refresh_uses_the_cached_refresh_token_and_replaces_a_rotated_one` | `grant_type=refresh_token`; a rotated token replaces the cache entry. |
| `refresh_without_a_refresh_token_is_28000_and_sends_no_frame` | No `refresh_auth` is written; the original operation is `28000`. |
| `invalid_grant_during_refresh_evicts_the_entry_and_is_28000` | The cache entry is evicted; no interactive fallback; `28000`. |
| `refresh_then_retry_once_and_a_second_28000_is_surfaced` | Exactly two attempts; the second failure is returned. |
| `proactive_expiry_does_not_trigger_a_refresh` | Crossing the 60-second margin mid-session sends no frame; reconnect-time cache rules only. |
| `refresh_is_not_attempted_when_the_sidecar_lacks_the_capability` | No frame; `28000` surfaces unchanged. |
| `no_refresh_is_attempted_after_disconnect` | The frame is not sent; the call is `08003`/`SQL_INVALID_HANDLE` per the existing disconnect rules. |
| `malformed_refresh_reply_is_hy000` | An unexpected body is `HY000`. |
| `sidecar_refresh_rejection_surfaces_the_reply_sql_state` | A `success = false` reply with `08003`, `HY000`, or `28000` is returned on the original operation; no retry. |
| `refresh_transport_failure_is_08s01_and_kills_the_sidecar` | A missed deadline or transport error tears down the sidecar; no retry. |
| `cancel_during_refresh_returns_hy008_and_suppresses_the_retry` | The original operation is `HY008`; no retry. |
| `the_host_side_acquisition_carries_the_connection_cancel_window` | `RefreshContext` (or its successor) carries the DBC's host-side cancellation window; a signaled window aborts the token exchange instead of waiting for the HTTP timeout, with no wire frame. |
| `cancel_before_the_token_post_skips_the_exchange_and_returns_hy008` | A window already signaled before the `POST` prevents the exchange; the original operation is `HY008`, and no `refresh_auth` frame is sent. |
| `cancel_between_the_token_post_and_the_refresh_frame_sends_no_frame_and_returns_hy008` | A cancel signaled after the exchange returns but before the frame suppresses `refresh_auth`; the original operation is `HY008`. |
| `cancel_between_the_refresh_frame_and_the_retry_suppresses_the_retry_and_returns_hy008` | A cancel signaled after an accepted `refresh_auth` but before the retry suppresses the retry; the original operation is `HY008`. |
| `one_configured_deadline_bounds_the_host_side_exchange` | The exchange hands the sidecar provider `http_timeout_ms` (0 = default 30000) to `HttpTransport` as one whole-request bound; it does not derive or sum per-phase bounds. |
| `refresh_diagnostic_never_includes_the_access_token` | A sentinel token is absent from every diagnostic and `Debug` output. |
| `describe_param_28000_does_not_trigger_a_refresh` | The metadata reply is surfaced unchanged. |

### ABI (`sdk/abi-tests/tests/oauth_abi.rs`)

The ABI tier cannot install `ScriptedTransport`, so it covers only paths that
need no real token endpoint:

| Test | Contract |
|---|---|
| `oauth2_rejection_without_refresh_capability_is_28000_via_diag_rec` | Mock `auth-material-only` with `MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE=28000`: it advertises `supports_auth_material` but not `supports_auth_refresh`; an OAuth2 connection with a pre-acquired token connects, no `refresh_auth` is sent, and `SQLGetDiagRec` reports `28000`. |

### SDK conformance (`test-harness/tests/oauth_flows.rs`)

| Test | Contract |
|---|---|
| `rejected_token_refreshes_and_retries_once_end_to_end` | `auth-refresh` mock: execute fails `28000`, the host sends `refresh_auth`, the retry succeeds once. |
| `sidecar_without_the_capability_sees_todays_behavior` | `auth-reject-no-refresh`: `28000`, no refresh frame in the report. |
| `second_rejection_is_not_retried` | `MOCK_SIDECAR_AUTH_REJECT_COUNT=2`: exactly two attempts, then `28000`. |
| `refresh_rejection_is_28000` | `auth-refresh-reject`: the original operation is `28000`, no retry. |
| `malformed_refresh_reply_is_hy000` | `auth-refresh-malformed`: `HY000`. |
| `refresh_hang_is_08s01_and_reaps_the_sidecar` | `auth-refresh-hang`: `08S01`, child reaped. |
| `refresh_token_is_never_in_the_mock_report_or_diagnostics` | A sentinel access token and refresh token are absent from the mock report, `SQLGetDiagRec` text on the statement and connection, and the sidecar stderr tail captured through the test harness's new bounded accessor. The capture is a bounded tail, so a chatty sidecar cannot exhaust the test process; any occurrence of either sentinel anywhere in the captured tail fails the assertion. |
| `cancel_during_refresh_is_hy008` | `auth-refresh-cancel`: a connection cancel inside the refresh window returns `HY008` and the retry does not run. |
| `cancel_during_stalled_token_exchange_is_hy008_and_sends_no_refresh` | A `ScriptedTransport` whose token `POST` never replies: `execute` triggers a `28000` rejection, then `SQLCancelHandle(SQL_HANDLE_DBC, dbc)` from another thread returns `SQL_SUCCESS` with no DBC diagnostic; the original operation is `SQL_ERROR`/`HY008` within 2 s, and the mock sidecar report contains no `request refresh_auth` line. |
| `stalled_token_exchange_is_28000_after_one_deadline` | The same stalled token `POST` with no cancel and a small provider `http_timeout_ms`: the original operation surfaces `28000` after roughly one deadline (bounded at 2 s), and no `refresh_auth` frame is in the mock report. |
| `refresh_closed_connection_is_08003` | `auth-refresh-closed`: the original operation surfaces the reply's `08003` and does not retry. |

### Cross-implementation (`test-harness` with `--library`/`--dll`)

The Rust, C#, and Java samples advertise `supports_auth_refresh = true`, accept
`RefreshAuthRequest`, replace the held token, zeroize the old one, and answer
`success = true`; a closed connection is `08003` and malformed material is
`HY000`. A sample that does not advertise the bit never receives the frame.
Each sample's unit tests cover accept, replace, reject, and zeroize; the harness
tier confirms a sidecar that advertises the bit and one that does not both keep
the connection usable.

## Definition of done for the coders

- `8-oauth-refresh-wire`: the proto entries (`Request.refresh_auth = 37`,
  `Response.refresh_auth = 15`, `supports_auth_refresh = 7` in both hello
  messages), the host state machine, the mock modes, and the unit/SDK
  conformance tests above. `PROTOCOL_VERSION` stays 1; no behavior changes when
  either side lacks the bit.
- `8-oauth-refresh-samples`: the Rust, C#, and Java sidecars store, replace,
  reject, and zeroize as frozen; cross-implementation tests stay green for both
  capability states.
- F7 host-side cancellation: `refresh_oauth2` (or its successor) observes the
  DBC cancellation window before the token `POST` and before the
  `refresh_auth` frame and the retry. On cancel the original operation is
  `HY008`, no frame and no retry are sent; in the host-side window the cancel
  returns `SQL_SUCCESS` with no DBC diagnostic, and once a wire request is in
  flight the existing connection-cancel rules apply. With no cancel, one
  sidecar provider `http_timeout_ms` deadline (0 = default 30000) bounds the
  whole exchange, and `WinHttpSetTimeouts` phase bounds do not sum. The unit
  and SDK conformance tests above are added; the statement-level `SQLCancel`
  contract is unchanged.
- No baseline, `test-data/expected/*`, `REQUIRED_SCENARIOS`, or export-table
  change. No change under `sdk/abi-tests/` beyond the one named ABI test.
- Gate (PowerShell): `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `.\scripts\test.ps1`, plus `--test-threads=1` for config/environment tests.
