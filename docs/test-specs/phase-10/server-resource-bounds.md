# Server resource bounds (Phase 10, server/host infrastructure)

Plan task: `10-server-resource-bounds`. This slice is server/host
infrastructure, not a new ODBC entrypoint. It has no SQL Server capture: it
adds no baseline scenario and changes no `test-data/expected/*`,
`REQUIRED_SCENARIOS`, the golden replay set, or `PENDING_REPLAY`. The baseline
tool is not run.

Methods are named after the ODBC entrypoint without the `SQL` prefix where an
ODBC call is involved (`exec_direct`, `get_info`, `connect`, `disconnect`,
`free_handle`); server infrastructure adds `live_connections`,
`create_session`, and the `ServerConfig` limit fields.

## Reference

No Microsoft ODBC reference page applies: this slice changes no ODBC
entrypoint, SQLSTATE mapping, or wire field. The normative sources are the
project decisions and findings below.

- ADR 0001 §3 (handshake and versioning): any message whose
  `protocol_version` is not the negotiated version is a protocol error.
- ADR 0002 §5 (sidecar responsibilities): one data operation in flight; a
  second data request is `HY010`; the data slot stays busy until the handler
  really returns; handshake and notification-only lifecycle frames (`hello`,
  `free_stmt`, `disconnect`, `free_connect`, `free_env`) are not data requests.
- ADR 0007 §3, §4, §5, §7 (session fate, trust boundary, one session per
  channel, deadlines and keepalive).
- ADR 0008 §2, §5, §7 (authentication before dispatch, no session before
  authentication, secret redaction).
- `docs/memory/agreed-findings.md` G3-6, G3-X2, G3-X3.
- `docs/security/agreed-findings.md` G6-9, G6-10, G6-11, G6-12.
- `docs/sidecar-guide.md` §3 (session lifecycle and idle policy), §4 (gRPC
  transport and v1 envelope), §9 (deadlines and cancellation).

## Decision sources

- **G3-6** (server resource bounds): the server has no connection or stream
  cap, no keepalive, and never reaps a connected session; `idle_watch`
  busy-polls every 10 ms while a connection is connected.
- **G3-X2** (hello bypasses the one-data-call gate): a hello is exempt from the
  busy rule and a repeated hello is accepted; a hello burst is unbounded.
- **G3-X3** (session before TLS/auth; per-connection config clone): the accept
  loop calls `factory.create_session()` on TCP accept, before TLS and
  authentication, and clones `ServerConfig` (including the TLS material and
  token) for every connection.
- **G6-9** (auth after decode, no connection cap, session before TLS): the
  server decodes up to 64 MiB before authentication and has no connection cap;
  a session exists before TLS/auth.
- **G6-10** (no keepalive): the server sets no HTTP/2 or TCP keepalive, so a
  half-open peer is held open.
- **G6-11** (per-call server deadline): the host's deadline does not reach the
  server as a server-side bound; a handler that ignores cancellation runs
  forever and the slot stays busy forever. The in-flight guard already moved
  into the `spawn_blocking` closure in #760 (`service.rs:130-134`); the
  remaining work is the per-call server deadline.
- **G6-12** (envelope version): the server does not check
  `Request.protocol_version`; ADR 0001 §3 requires a protocol error.

## Defect summary

1. **Envelope version.** `SidecarService::dispatch` never reads
   `request.protocol_version`; a v0 or v2 envelope reaches the handler.
2. **Repeated and concurrent hello.** `dispatch` treats every `Hello` as an
   ordinary exempt call; a second hello on the same channel is accepted, and a
   concurrent hello burst is unbounded.
3. **Session before TLS/auth and no connection cap.** `BoundServer::serve`
   calls `factory.create_session()` on TCP accept, before the TLS handshake and
   before `authorize`; `live_connections()` counts accepted channels, not
   authenticated sessions; there is no `max_connections` check.
4. **No stream/concurrency limits.** `Server::builder()` sets only the message
   size; `max_concurrent_streams` and `concurrency_limit_per_connection` are
   not applied.
5. **No keepalive.** `Server::builder()` sets no `tcp_keepalive`,
   `http2_keepalive_interval`, or `http2_keepalive_timeout`.
6. **Connected session never reaped.** `idle_watch` returns to a 10 ms sleep
   whenever `connected_count() > 0`; a connected session is never closed, and
   the watcher busy-polls while connected.
7. **No per-call server deadline.** `dispatch` has no server-side deadline; a
   handler that ignores its `CancelToken` runs until it returns.
8. **Per-connection config clone.** `serve_connection` receives
   `self.config.clone()` and rebuilds `TlsIdentity::server_tls()` per
   connection; `SidecarService::new` clones the token and principal per
   connection.

## Required behavior

1. **Envelope version.** At the top of `dispatch` (after `authorize`, before
   cancel, hello, policy, and `begin_call`), a request whose
   `protocol_version != 1` is rejected with
   `Status::failed_precondition("unsupported protocol_version")`. The handler
   never runs. A v1 request dispatches normally.
2. **Repeated and concurrent hello.** The first `hello` on a channel succeeds.
   A repeated `hello` on the same channel returns
   `Status::failed_precondition(...)` and never reaches the handler. Hello has
   its own one-in-flight gate (a small separate limit, not the data busy rule,
   so ADR 0002 §5's exemption of the handshake from the data rule is kept): at
   most one hello runs per channel; a concurrent hello returns
   `Status::failed_precondition(...)` and never reaches the handler. Ordinary
   calls remain usable after a rejected hello.
3. **Connection cap and lazy session creation.** `ServerConfig::max_connections`
   (default `DEFAULT_MAX_CONNECTIONS = 64`; `0` means unlimited) caps live
   sessions. A session is created lazily on the first authorized call after
   `authorize` (not on TCP accept, not before TLS, not before authentication).
   The cap is checked before `create_session`; over the cap returns
   `Status::resource_exhausted(...)` and `create_session` is not called. The
   host maps `ResourceExhausted` to a per-request server failure (non-fatal);
   no host change is needed. `BoundServer::live_connections()` counts live
   sessions: incremented when a session is created after authentication and
   decremented on cleanup. An unauthenticated call or a failed TLS handshake
   creates no session (`creates == 0`, `live == 0`). After a live session
   closes, a new client succeeds.
4. **Stream and concurrency limits.** `ServerConfig::max_concurrent_streams`
   (default `DEFAULT_MAX_CONCURRENT_STREAMS = 16`) and
   `ServerConfig::concurrency_limit_per_connection` (default
   `DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION = 8`) are applied to the tonic
   `Server::builder()`; `0` means unlimited (do not apply the limit). With a
   limit of 1, two concurrent calls on one channel do not both reach the
   handler: the second waits for the first to complete or is refused with
   `ResourceExhausted`; it never reaches dispatch while the first is in flight.
5. **Keepalive.** `ServerConfig::tcp_keepalive` (default
   `DEFAULT_TCP_KEEPALIVE = 60 s`) is applied to each accepted TCP socket
   because tonic discards its builder `tcp_keepalive` setting when serving a
   custom incoming stream via `serve_with_incoming_shutdown`;
   `http2_keepalive_interval` (default `DEFAULT_HTTP2_KEEPALIVE_INTERVAL = 30 s`)
   and `http2_keepalive_timeout` (default
   `DEFAULT_HTTP2_KEEPALIVE_TIMEOUT = 10 s`) are applied to the tonic
   `Server::builder()`. `Duration::ZERO` disables `tcp_keepalive` and
   `http2_keepalive_interval`; a zero `http2_keepalive_timeout` leaves tonic's
   20-second default, which takes effect only while the interval is enabled
   (tonic exposes no disable). No timing test is required; the reviewer verifies
   the socket and builder calls. The sidecar guide documents the defaults.
6. **Connected-session reaper.** `ServerConfig::connected_idle_timeout`
   (default `DEFAULT_CONNECTED_IDLE_TIMEOUT = 3600 s`; `Duration::ZERO`
   disables it) is a hard cap on a connected session's inactivity. `idle_watch`
   closes a connected session when `time_since_activity() >=
   connected_idle_timeout`, even while `connected_count() > 0`; it never closes
   while a call is in flight; any call resets the timer (`touch`). The 10 ms
   busy-poll while connected is removed: the watcher sleeps until the relevant
   deadline. The existing `connected_session_is_not_idle_closed` still passes
   with the default (large) connected cap: `idle_timeout` still does not close
   a connected session.
7. **Per-call server deadline.** `ServerConfig::call_timeout` (default
   `DEFAULT_CALL_TIMEOUT = 300 s`; `Duration::ZERO` disables it) is the only
   source of the server's per-call deadline. The server does not derive its
   deadline from the incoming `grpc-timeout` metadata and does not arm its
   deadline earlier than that header: the host attaches `grpc-timeout` on every
   deadline-bearing call from the ODBC attributes (`SQL_ATTR_CONNECTION_TIMEOUT`,
   `SQL_ATTR_QUERY_TIMEOUT`, `SQL_ATTR_LOGIN_TIMEOUT`, `TransportMaxCallMs`),
   enforces its own local deadline slightly earlier, and maps the outcome by
   call type. A server envelope `HYT00` firing before the host's local deadline
   would preempt reference-required `HYT01` outcomes (and the `08S01`/sidecar
   reap path) and break existing host tests, and the server cannot tell which
   ODBC attribute produced the header. Tonic's existing `GrpcTimeout` layer
   continues to enforce the incoming header unchanged. On expiry of
   `call_timeout`, the server trips the call's `CancelToken` and answers with
   the normal envelope error reply carrying `HYT00`
   (`error_response(request_id, shape, "HYT00", ...)`), not a gRPC
   `DeadlineExceeded` status (the host's `map_status` treats unknown statuses
   as fatal protocol errors; `sdk/` is out of scope). The slot guard stays in
   the `spawn_blocking` closure, so the data slot stays busy until the handler
   really returns; a second data request gets `HY010` until then. A zero
   `call_timeout` leaves the call unbounded.
8. **TLS and config sharing.** `BoundServer` and `serve_connection` share
   `Arc<ServerConfig>` (and `Arc<AuthToken>` / TLS material) instead of
   `config.clone()` per connection; the TLS configuration is built once and
   shared, with no per-connection clone of the certificate chain, key, client
   CA, or token. The coder chooses the mechanism; the reviewer verifies it.

## Scenarios

One line per test; every test is a host/server test, not a
`ScenarioDefinition`. Each line names how the potentially blocking wait is
bounded.

Server unit — `cargo test -p flex-odbc-server`:

- `dispatch`/envelope: `unsupported_protocol_version_is_rejected_before_dispatch`
  — v0 and v2 return `FailedPrecondition` with `unsupported protocol_version`
  and `calls == 0`; v1 dispatches; each call is bounded by `WAIT` (2 s).
- `dispatch`/hello: `repeated_hello_on_the_same_channel_is_rejected` — the
  first hello succeeds, the second returns `FailedPrecondition` and
  `calls == 1`, and a later `alloc_env` succeeds; each call is bounded by
  `WAIT`.
- `dispatch`/hello: `concurrent_hello_burst_runs_at_most_one_hello` — with the
  first hello gated, a concurrent hello returns `FailedPrecondition` within
  `WAIT` and `calls == 1`; the gate is released before any assertion.
- `dispatch`/connection cap: `max_connections_caps_live_sessions` — with
  `max_connections = 1`, the first hello creates one session (`creates == 1`,
  `live == 1`), a second client's hello returns `ResourceExhausted` with
  `creates == 1`, and after the first closes a new client succeeds
  (`creates == 2`); `wait_live` is bounded by `WAIT`.
- `dispatch`/connection cap: `zero_max_connections_is_unlimited` — with
  `max_connections = 0`, two clients both create sessions (`live == 2`);
  `wait_live` is bounded by `WAIT`.
- `dispatch`/session after auth: `unauthenticated_call_creates_no_session` — a
  missing or wrong token returns `Unauthenticated` with `creates == 0` and
  `live == 0`; the authenticated hello creates one session; bounded by `WAIT`.
- `dispatch`/session after auth: `failed_tls_handshake_creates_no_session` —
  with mutual TLS required, a client without a certificate creates no session
  (`creates == 0`, `live == 0`); a client with the minted certificate creates
  one; bounded by `WAIT`.
- `dispatch`/concurrency limit:
  `concurrency_limit_per_connection_serializes_calls` — with
  `concurrency_limit_per_connection = 1`, a second data call while the first
  is gated does not reach the handler within 300 ms; after release the first
  succeeds and the second either was refused with `ResourceExhausted` or runs
  and succeeds; the gate is released before any assertion.
- `dispatch`/stream limit: `max_concurrent_streams_serializes_calls` — with
  `max_concurrent_streams = 1`, the same bounded observation; the gate is
  released before any assertion.
- `dispatch`/keepalive: `keepalive_settings_are_accepted` — a server with all
  three keepalive settings zero still serves a hello; bounded by `WAIT`.
- `dispatch`/defaults: `server_config_defaults_are_pinned` — the eight default
  constants equal the documented values; no wait.
- `dispatch`/connected reaper:
  `connected_session_is_reaped_after_the_connected_idle_timeout` — a connected
  session with a 100 ms cap is closed (`live == 0`, `closes == 1`) within
  `WAIT`; `wait_live` is bounded by `WAIT`.
- `dispatch`/connected reaper:
  `connected_session_activity_resets_the_connected_idle_timer` — a call at
  half the 200 ms cap keeps the session live at the cap and it is reaped after
  the next cap; `wait_live` is bounded by `WAIT`.
- `dispatch`/connected reaper:
  `connected_session_is_not_reaped_while_a_call_is_in_flight` — a gated call
  keeps the session live past 3x the 100 ms cap; after release it is reaped;
  the gate is released before any assertion.
- `dispatch`/connected reaper: `closing_slot_rejects_new_calls_and_dispatch`
  — after `begin_idle_close` claims an idle slot, `begin_call` returns
  `BeginCallError::Closing`, `ensure_session` returns
  `EnsureSessionError::Closed`, and `SidecarService::call` on the closing slot
  answers `FailedPrecondition` without reaching the handler; the dispatch wait
  is bounded by `WAIT`.
- `dispatch`/server deadline:
  `server_call_deadline_answers_hyt00_and_keeps_the_slot_busy` — with a 100 ms
  `call_timeout`, a gated call answers `HYT00` within 800 ms, a second data
  call answers `HY010` while the handler is still gated, and a later call
  succeeds after release; the gate is released before any assertion.
- `dispatch`/server deadline:
  `server_call_deadline_wins_over_a_longer_grpc_timeout` — with a 100 ms
  `call_timeout`, a gated call carrying `grpc-timeout: 10S` answers `HYT00`
  within 800 ms; the gate is released before any assertion.
- `dispatch`/server deadline: `zero_call_timeout_disables_the_server_deadline`
  — with `call_timeout = 0`, a gated call is still pending after 300 ms and
  succeeds after release; the gate is released before any assertion.

SDK conformance — `test-harness/tests/server_bounds.rs`:

- `dispatch`/hello burst: `concurrent_hello_burst_runs_at_most_one_hello` —
  against an in-process `GrpcServer` with a blocked first hello, a concurrent
  hello returns `FailedPrecondition` within 500 ms and a sequential repeated
  hello returns `FailedPrecondition`; the block is released before any
  assertion.
- `dispatch`/connected reaper:
  `connected_session_is_reaped_after_the_connected_idle_timeout` — an
  in-process CSV server with a 200 ms `connected_idle_timeout` reaps an idle
  connected session (`wait_for_live(0)` bounded by `WAIT`); the host's tonic
  channel reconnects to the still-running listener, so the next `SQLExecDirect`
  reaches a fresh lazy session with no connection and is `SQL_ERROR`/`08003`
  under `WAIT` (never a silent success), and `wait_for_live(1)` confirms the
  fresh session.
- `dispatch`/server deadline:
  `server_call_deadline_answers_hyt00_and_keeps_the_slot_busy` — the mock
  sidecar with `MOCK_SIDECAR_CALL_TIMEOUT_MS=300` and `hang-exec-direct`
  (2 s hold): the first `SQLExecDirect` (query timeout 5 s) is
  `SQL_ERROR`/`HYT00` under 1.5 s, a second `SQLExecDirect` is
  `SQL_ERROR`/`HY010` under 0.6 s, and a polled `SQLGetInfo` succeeds after
  the hold (5 s deadline); workers are joined with `join_bounded` (10 s).

## Expected outcomes

| Call | Return | SQLSTATE | Handle | Match |
| --- | --- | --- | --- | --- |
| server v0/v2 envelope | `FailedPrecondition`, `unsupported protocol_version` | n/a | n/a | n/a |
| server v1 envelope | dispatched | n/a | n/a | n/a |
| server repeated hello | `FailedPrecondition`, handler not called | n/a | n/a | n/a |
| server concurrent hello | `FailedPrecondition` under `WAIT`, handler not called | n/a | n/a | n/a |
| server hello over `max_connections` | `ResourceExhausted`, `create_session` not called | n/a | n/a | n/a |
| server hello after a session closes | succeeds, new session created | n/a | n/a | n/a |
| server unauthenticated hello | `Unauthenticated`, `creates == 0`, `live == 0` | n/a | n/a | n/a |
| server failed TLS handshake | no session (`creates == 0`, `live == 0`) | n/a | n/a | n/a |
| server second call over the concurrency/stream limit | waits or `ResourceExhausted`; never reaches handler while first is in flight | n/a | n/a | n/a |
| server keepalive zero | hello succeeds | n/a | n/a | n/a |
| server connected session past `connected_idle_timeout` | closed, `closes == 1`, `live == 0` | n/a | n/a | n/a |
| server connected session with activity | stays live at the cap, reaped after the next cap | n/a | n/a | n/a |
| server connected session with an in-flight call | stays live past 3x the cap | n/a | n/a | n/a |
| server call after the idle-close claim | `FailedPrecondition`, handler not called | n/a | n/a | n/a |
| server call past `call_timeout` | envelope error reply | `HYT00` | n/a | n/a |
| server call past `call_timeout` with a longer incoming `grpc-timeout` | envelope error reply | `HYT00` | n/a | n/a |
| server call with `call_timeout = 0` | stays pending, then succeeds | none | n/a | n/a |
| server second data call while the timed-out handler runs | envelope error reply | `HY010` | n/a | n/a |
| SDK concurrent hello burst | `FailedPrecondition` under 500 ms | n/a | n/a | n/a |
| SDK connected session past the cap | server `live == 0`; next `SQLExecDirect` `SQL_ERROR` (fresh lazy session, no connection) | `08003` | STMT | n/a |
| SDK `SQLExecDirect` past the server deadline | `SQL_ERROR` under 1.5 s | `HYT00` | STMT | n/a |
| SDK second `SQLExecDirect` while the handler holds | `SQL_ERROR` under 0.6 s | `HY010` | STMT | n/a |
| SDK `SQLGetInfo` after the hold | `SQL_SUCCESS` | none | DBC | n/a |

## Replay plan

- `DriverApi` methods needed: none. No `ScenarioDefinition` is added, so no
  P/Invoke wrapper or `ScenarioContext` change is needed.
- Replay test location and scenario filter: server unit tests in
  `crates/flex-odbc-server/src/tests.rs`; SDK conformance in
  `test-harness/tests/server_bounds.rs`. No scenario filter.
  `REQUIRED_SCENARIOS`, the golden `replayable_scenarios_are_the_expected_set`,
  and the `PENDING_REPLAY` table are unchanged. The SQL Server baseline tool is
  not run.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: gRPC `Status` codes and messages, `Metrics::creates`/`calls`/
  `closes`, `BoundServer::live_connections()`, elapsed-time bounds,
  `SQLGetDiagRec` SQLSTATEs, and the mock report. `step_matches` is not used.
- Outcome for every scenario: no scenario is a baseline case. Every scenario is
  a host/server test whose replay class is `replay: n/a`, `portability: n/a`.
  - RED before implementation, by behavior:
    `unsupported_protocol_version_is_rejected_before_dispatch` (the handler
    runs), `repeated_hello_on_the_same_channel_is_rejected` (the second hello
    succeeds), `concurrent_hello_burst_runs_at_most_one_hello` (the second
    hello reaches the handler), `max_connections_caps_live_sessions` (the
    second hello succeeds and `creates` is 2),
    `unauthenticated_call_creates_no_session` and
    `failed_tls_handshake_creates_no_session` (a session is created on accept),
    `concurrency_limit_per_connection_serializes_calls` and
    `max_concurrent_streams_serializes_calls` (the second call reaches dispatch
    and answers `HY010` promptly),
    `connected_session_is_reaped_after_the_connected_idle_timeout`,
    `connected_session_activity_resets_the_connected_idle_timer`, and
    `connected_session_is_not_reaped_while_a_call_is_in_flight` (a connected
    session is never reaped), the two server-deadline tests that expect
    `HYT00` (no server deadline; the gated call blocks), and the three SDK
    conformance tests (no hello gate, no connected reaper, no server deadline).
  - GREEN before implementation, regression pins (no behavior change in this
    slice): `zero_max_connections_is_unlimited`,
    `keepalive_settings_are_accepted`, `server_config_defaults_are_pinned`,
    `zero_call_timeout_disables_the_server_deadline`, and the existing
    `connected_session_is_not_idle_closed`.
  - Fault injection: the SDK server-deadline test uses the mock's
    `hang-exec-direct` (2 s hold) and the new
    `MOCK_SIDECAR_CALL_TIMEOUT_MS` environment variable; the connected-reaper
    and hello-burst tests use the in-process `GrpcServer` with a short
    `connected_idle_timeout` and a blocked `StubCall::Hello`.
- Cross-implementation: no new cross-implementation scenario is added. The
  cross-implementation binary has no fault-injection surface for server
  limits; the Rust sample's server uses the new defaults and the existing
  cross-implementation tier must stay green.

## Test seams the coder must wire

The tests name the smallest surface that pins each behavior. The coder owns the
final shape; if a name changes, the test changes with it.

- `ServerConfig` fields with defaults and doc comments in
  `crates/flex-odbc-server/src/config.rs`, re-exported from `lib.rs`:
  `max_connections: usize` (`DEFAULT_MAX_CONNECTIONS = 64`),
  `max_concurrent_streams: u32` (`DEFAULT_MAX_CONCURRENT_STREAMS = 16`),
  `concurrency_limit_per_connection: usize`
  (`DEFAULT_CONCURRENCY_LIMIT_PER_CONNECTION = 8`),
  `tcp_keepalive: Duration` (`DEFAULT_TCP_KEEPALIVE = 60 s`),
  `http2_keepalive_interval: Duration`
  (`DEFAULT_HTTP2_KEEPALIVE_INTERVAL = 30 s`),
  `http2_keepalive_timeout: Duration`
  (`DEFAULT_HTTP2_KEEPALIVE_TIMEOUT = 10 s`),
  `connected_idle_timeout: Duration`
  (`DEFAULT_CONNECTED_IDLE_TIMEOUT = 3600 s`), and
  `call_timeout: Duration` (`DEFAULT_CALL_TIMEOUT = 300 s`).
- `BoundServer::live_connections()` — already exists; its meaning changes to
  live authenticated sessions (created after `authorize`, decremented on
  cleanup).
- `SidecarService::dispatch` — the envelope-version check, the hello gate, the
  per-call deadline, and the `HYT00` error reply are behavior changes, not new
  public API.
- `BoundServer::serve` / `serve_connection` — lazy session creation after
  authentication, the `max_connections` check, the tonic builder limits and
  keepalive, the connected reaper, and `Arc<ServerConfig>` sharing are behavior
  changes; the coder chooses the sharing mechanism.
- `test-harness/src/bin/mock_sidecar.rs` — read
  `MOCK_SIDECAR_CALL_TIMEOUT_MS` (milliseconds, default `DEFAULT_CALL_TIMEOUT`)
  into `ServerConfig::call_timeout`; `test-harness/src/lib.rs` clears the
  variable in `SidecarConfig`.
- `test-harness/src/grpc_conformance.rs` — `CsvSession` implements
  `connected_count` by delegating to `CsvBackend::connected_count`, so the
  in-process CSV server reports a connected session to the reaper.
- `samples/rust-sample/src/grpc.rs` and `tools/perf/src/mock/server.rs`
  construct `ServerConfig` and need the new fields; the coder updates them
  (the tester does not edit `samples/` or `tools/perf`).

## Conflicts / pending

- No SQL Server capture applies: the behavior is server resource bounds and a
  server-side deadline, and no server response can express a hung handler or a
  half-open channel. The mock's bounded 2 s `hang-exec-direct` hold and the
  in-process `GrpcServer` are the fault injection.
- The server deadline answers `HYT00` in the normal envelope reply, not a gRPC
  `DeadlineExceeded` status. The host's `map_status` treats unknown statuses as
  fatal protocol errors and `sdk/` is out of scope; the envelope reply is
  mapped by the host to the statement/connection as usual.
- **Incoming `grpc-timeout` is not a server deadline (architect decision,
  option (a)).** The host attaches `grpc-timeout` on every deadline-bearing
  call from ODBC attributes (`SQL_ATTR_CONNECTION_TIMEOUT`,
  `SQL_ATTR_QUERY_TIMEOUT`, `SQL_ATTR_LOGIN_TIMEOUT`, `TransportMaxCallMs`),
  enforces its own local deadline slightly earlier, and maps the outcome by
  call type. A server envelope `HYT00` firing before the host's local deadline
  would preempt reference-required `HYT01` outcomes (the
  `ipc_deadline.rs` and `teardown_deadline.rs` connection-timeout tests), the
  `08S01` sidecar-reap path (`oauth_flows.rs`), and the transport-backstop
  `HYT00` diagnostic (`transport_runtime.rs`), and the server cannot tell which
  ODBC attribute produced the header. Therefore the server's per-call deadline
  comes only from `ServerConfig::call_timeout`; it does not parse or honor the
  incoming header and does not arm earlier than it. Tonic's existing
  `GrpcTimeout` layer continues to enforce the incoming header unchanged, and
  the host's earlier local deadline keeps all host timeout mappings unchanged.
  The `parse_grpc_timeout_accepts_the_grpc_units` and
  `incoming_grpc_timeout_metadata_bounds_the_call` scenarios were removed in
  this fixture revision; `server_call_deadline_wins_over_a_longer_grpc_timeout`
  remains to prove the server's own `call_timeout` beats a longer incoming
  header.
- `ResourceExhausted` from the connection cap is a per-request server failure
  in the host's `map_status` (non-fatal); no host change is needed. The
  conformance tests do not drive the host through the cap (the in-process
  server tests pin it); the host mapping is existing behavior.
- After the server reaps a connected session, the host's tonic `Channel`
  reconnects automatically to the still-running listener. The server creates a
  fresh lazy session on the next authorized call, and that session's
  `CsvBackend` has no connection, so the host's next `SQLExecDirect` is
  `SQL_ERROR`/`08003` ("connection not open"), not `08S01`. The SDK test pins
  that the reaped session is gone (`wait_for_live(0)`), the next call fails
  rather than silently succeeding, and a fresh session is created
  (`wait_for_live(1)`).
- The stream/concurrency limit test accepts either a queued second call or a
  `ResourceExhausted` refusal, because tonic's `concurrency_limit_per_connection`
  and HTTP/2 `SETTINGS_MAX_CONCURRENT_STREAMS` may queue or refuse; the pinned
  contract is that the second call never reaches the handler while the first is
  in flight.
- Keepalive has no timing test; the reviewer verifies the accepted-socket TCP
  keepalive and the tonic builder HTTP/2 calls, and the sidecar guide documents
  the defaults. The original wording placed all three on the tonic builder;
  review found tonic discards `tcp_keepalive` under
  `serve_with_incoming_shutdown`, so requirement 5 was corrected to the
  accepted-socket application and the tonic 20-second timeout default.
- The TLS/config sharing requirement is verified by review, not by a timing or
  allocation test.
