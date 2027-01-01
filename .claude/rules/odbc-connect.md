---
paths:
  - "sdk/src/odbc/ffi/cancel.rs"
  - "sdk/src/odbc/ffi/allocation.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/ffi/env.rs"
  - "sdk/src/odbc/ffi/mod.rs"
  - "sdk/src/odbc/handles/channel.rs"
  - "sdk/src/odbc/handles/connection.rs"
  - "sdk/src/odbc/handles/env.rs"
  - "sdk/src/odbc/handles/ids.rs"
  - "sdk/src/odbc/handles/mod.rs"
  - "sdk/src/odbc/handles/registry.rs"
  - "sdk/src/odbc/connect.rs"
  - "sdk/src/odbc/auth.rs"
  - "sdk/src/odbc/auth/**"
  - "sdk/src/odbc/auth/**/*"
  - "sdk/src/odbc/enumerate.rs"
  - "sdk/src/odbc/setup_glue.rs"
  - "sdk/src/odbc/mod.rs"
  - "sdk/abi-tests/tests/connect.rs"
  - "docs/test-specs/phase-0/**"
  - "docs/test-specs/phase-0/**/*"
  - "docs/test-specs/phase-2/**"
  - "docs/test-specs/phase-2/**/*"
  - "docs/test-specs/phase-6/**"
  - "docs/test-specs/phase-6/**/*"
  - "docs/test-specs/phase-8/**"
  - "docs/test-specs/phase-8/**/*"
  - "tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/EnvironmentScenarios.cs"
---

## ODBC connection and cancellation

- **Synchronization is a host choice, not a Driver Manager rule.** The DM
  enforces per-handle function-sequence rules (`HY010`) but explicitly permits
  out-of-band `SQLCancel`/`SQLCancelHandle`; different connection handles may run
  concurrently subject to the driver's thread-safety level. Our code assumes the
  ODBC client follows the single-thread-per-connection pattern: it serializes
  calls per connection except out-of-band `SQLCancel`/`SQLCancelHandle`. Do not
  overengineer the host to defend against concurrent non-cancel calls on the
  same connection; a finding whose only trigger is such an interleaving is not a
  valid client case. The per-session serialization in this host is
  deliberate (one data request, ADR 0002 as amended by ADR 0034 decision 2). Do not add locks "because ODBC
  requires them", do not put the cancel path behind the data-channel mutex, and
  do not claim the DM serializes cross-handle calls.
- `SQLCancel`/`SQLCancelHandle` are out-of-band cancellation entrypoints.
  `SQLCancel(stmt)` delegates to `SQLCancelHandle(SQL_HANDLE_STMT, stmt)`. A
  valid `SQL_HANDLE_ENV` or `SQL_HANDLE_DESC` handle is `SQL_ERROR`/`HY092`; a
  freed or unknown token, a null handle, or a handle that does not match
  `HandleType` is `SQL_INVALID_HANDLE`. With no matching operation in
  flight (idle, or a different connection/statement) the call is `SQL_SUCCESS`
  and sends no request; a request that already finished is no longer in flight,
  so a cancel that loses the race is `SQL_SUCCESS`. A matching operation in
  flight when the sidecar did not advertise `HelloResponse.supports_cancel` is
  `SQL_ERROR`/`HYC00`, also with no request. With support, a matching cancel
  sends `CancelRequest` out of band (not behind the data round-trip slot), waits
  for `CancelResponse` under the target operation's deadline, and reports
  `SQL_SUCCESS` when the reply's `success` is true; a transport failure or
  missed acknowledgement is `SQL_ERROR`/`08001`, and the transport abandons the
  in-flight calls while the session stays usable. At most one cancel is
  outstanding: a concurrent cancel that cannot take the control slot is an
  advisory `SQL_SUCCESS` with no request. A request still queued for the data
  slot is tripped in place, so the original call returns `SQL_ERROR`/`HY008`
  without writing its frame. A statement cancel sends the request when support
  is advertised; the server answers the in-flight call with `HY008`, and a
  backend that cannot interrupt keeps running and its late result is discarded
  (ADR 0002 §5). It still returns `HYC00` when the sidecar lacks support and a
  statement operation is in flight. A statement cancel with no request in
  flight ends an open `SQL_NEED_DATA` sequence or streamed-output phase in the
  host and returns `SQL_SUCCESS`; the cancel leaves the original operation's
  diagnostic records
  in place (it resets only the `SQL_DIAG_ROW_COUNT` header), and the original
  operation owns any `HY008` record.
- Connection: `SQLAllocHandle(ENV)` (`SQLAllocEnv` through the Driver Manager)
  opens the TLS gRPC channel and runs the `hello`/`alloc_env` handshake. A
  configuration discovery failure does not fail allocation: the environment is
  host-only, and the four connect entrypoints report `IM002` (missing
  configuration) or `IM001` (present but unusable) on the DBC before DSN
  resolution or any request. Only a channel, TLS/authentication, or handshake
  failure fails the allocation (details on stderr, since there is no handle).
  Host-owned `SQLGetInfo` values are available on an allocated-but-never-
  connected DBC so the Driver Manager can classify the driver as 3.x; after a
  later disconnect they are `08003`. Empty connection string → `08001`;
  reconnect while open → `08002`; disconnect when closed → `08003`; empty
  `SQLConnect` DSN → `IM002`.
  `SQLDriverConnectW` mirrors `SQLDriverConnect` at the boundary: the input and
  echoed connection strings are UTF-16LE, `StringLength1`/`BufferLength`/
  `StringLength2Ptr` are `SQLWCHAR` (16-bit unit) counts, a null input is
  `08001`, a negative input length is `HY090`, a negative `BufferLength` (any
  negative value, not only `SQL_NTS`) is treated as no output buffer: no text
  is written, `StringLength2Ptr` is still set when non-null, and the connection
  result (`SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`) is returned so the connection
  stays open (ANSI and wide share the rule; the reference's `HY090` is (DM)),
  and truncation is pair-safe with `01004`.
  `SQLAllocHandle(SQL_HANDLE_STMT)` and `SQLAllocHandle(SQL_HANDLE_DESC)`
  require an open connection (`SQL_ERROR`/`08003` otherwise).
- `SQLDisconnect` invalidates a connection's live statement and explicit
  descriptor handles (ADR 0045 D1); a statement or descriptor call on one afterwards
  returns `SQL_INVALID_HANDLE`. A statement in `SQL_NEED_DATA` on the
  connection is `SQL_ERROR`/`HY010` before any request; a statement in a
  streamed-output phase does not block it and its pending outputs are discarded.
  The `disconnect` notice
  is notification-only and never decides the host state: a sent or deferred
  notice tears the connection down locally and returns `SQL_SUCCESS`; a failed
  notice also tears down locally and returns `SQL_SUCCESS_WITH_INFO` with
  `01002` (the sidecar's own SQLSTATE is superseded by the warning); a missed
  `SQL_ATTR_CONNECTION_TIMEOUT` deadline is `SQL_ERROR`/`HYT01` and keeps the
  connection active with its children for a retry. On a transaction-capable
  connection (`HelloResponse.supports_transactions`, ADR 0036) whose autocommit
  mirror is `Off` or `Unknown`, the host instead sends `disconnect` on the
  connection-scoped request path (no `28000` refresh retry) under
  `SQL_ATTR_CONNECTION_TIMEOUT` to observe `25000`: a `25000` failure reply
  keeps the connection, its statements and descriptors, the open transaction,
  and the mirror intact and posts the sidecar's message on the DBC; any other
  failure reply tears down with `01002`; a transport failure tears down with
  `01002` and shuts the sidecar down; a timeout is `HYT01` and keeps the
  connection active. Other connections keep the notification-only path, where
  `25000` is `01002`.
- `SQLEndTran` validates in order: token, `HandleType`, token kind,
  `CompletionType`, connection state, then the `SQL_NEED_DATA` `HY010` gate. A
  bad `CompletionType` is `SQL_ERROR`/`HY012`; a valid handle of any other type
  is `SQL_ERROR`/`HY092`; a null, freed, or `HandleType`-mismatched token is
  `SQL_INVALID_HANDLE`; an unconnected or disconnected DBC is
  `SQL_ERROR`/`08003`. Without the sidecar's
  `HelloResponse.supports_transactions` (bit 23) the shipped autocommit-only
  no-op stands: a connected DBC returns `SQL_SUCCESS` for `SQL_COMMIT` or
  `SQL_ROLLBACK`, an ENV always returns `SQL_SUCCESS` for a valid completion
  type, and the call sends nothing to the sidecar. With the capability
  (ADR 0036): the host keeps a tri-state autocommit mirror
  (`On`/`Off`/`Unknown`, default `On`, updated on a successful forwarded set or
  connect replay, unchanged on a rejection, `Unknown` on a
  timeout/cancel/transport/malformed outcome, reset `On` on a successful
  disconnect, failed connect, release/free, and `restore_connections_on`; never
  read for `SQLGetConnectAttr`); a DBC with the mirror `On` is a local
  `SQL_SUCCESS` with no request, otherwise it sends `EndTranRequest {
  connection_id, operation }` (`Request.end_tran = 45`) under
  `SQL_ATTR_CONNECTION_TIMEOUT` and maps `SUCCESS` to `SQL_SUCCESS`,
  `SUCCESS_WITH_INFO` to a warning (default `01000`), a failure or
  `success = false` to `SQL_ERROR` with the sidecar SQLSTATE (empty becomes
  `HY000`), `NO_DATA`/unexpected/malformed to `HY000`, a timeout to `HYT01`, a
  cancel to `HY008`, and a transport failure to `08007` with the sidecar shut
  down. ENV scope snapshots the live connections in ascending handle order,
  skips freed/disconnected/unconnected/mirror-`On`/non-capable ones, forwards
  sequentially, continues after a per-connection failure, malformed reply,
  cancel, or `HY010`, stops on a timeout (recorded deviation), marks only the
  failed session's remaining connections `08007` on a transport failure, and
  aggregates `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO` (first warning)/`SQL_ERROR`
  (first failure) on the ENV while each failed DBC keeps its own diagnostic.
  Cursor and prepared state are preserved. `SQL_TXN_CAPABLE` reporting stays
  gated on `HelloResponse.supports_txn_capable` (bit 19) alone; bit 23 is the
  execution gate.
