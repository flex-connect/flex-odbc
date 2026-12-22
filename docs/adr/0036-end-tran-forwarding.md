# 0036 — `SQLEndTran` commit/rollback forwarding

- **Status:** Proposed
- **Date:** 2026-12-22
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0001 (one sidecar per environment), ADR 0002 (per-environment
  serialization, deadlines, cancel), ADR 0003 (host code placement by object),
  ADR 0007 (gRPC transport, governed requests, additive evolution), ADR 0010
  (cursors; `SQL_CB_PRESERVE`), ADR 0012 (attribute pass-through; decision 3
  sidecar-owned connection attributes), ADR 0015 (sample implementations and
  conformance tiers), ADR 0017 (reserved-field and stage-2 removal precedent),
  ADR 0019 (capability-gated additive request precedent), ADR 0026
  (`HelloRequest.supports_type_info = 13` / `HelloResponse.supports_type_info =
  18`, `Request.get_type_info = 44`), ADR 0027 (`SQL_TXN_CAPABLE` forwarding;
  `HelloResponse.supports_txn_capable = 19`; decision 3 delegates the final
  transaction capability shape to the H2 transaction-policy ADR), ADR 0028
  (`HelloRequest.supports_get_info_advertisement = 15`),
  ADR 0029 (`HelloRequest.supports_parameter_arrays = 16` /
  `HelloResponse.supports_parameter_arrays = 22`, governed-request precedent),
  ADR 0031 (hello capability widening), `docs/compliance/agreed-findings.md`
  C4-2/H2, `docs/deferred/open.md`
  `DEF-2026-12-17-sql-txn-capable-stays-at-the-reference-d`,
  `docs/test-specs/phase-5/sql-end-tran.md`,
  `docs/test-specs/phase-4/sql-get-info.md` (H2 tension note),
  `docs/developer/sidecar-guide.md` §5–§6, `proto/driver.proto`,
  `proto/connection.proto`, `crates/flex-odbc-proto/build.rs`,
  `crates/flex-odbc-proto/src/lib.rs`,
  `crates/flex-odbc-server/src/authorization.rs`,
  `crates/flex-odbc-server/src/service.rs`,
  `crates/flex-odbc-server/src/tests.rs`, `sdk/src/sidecar.rs`,
  `sdk/src/session.rs`, `sdk/src/odbc/attributes.rs`,
  `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/handles/env.rs`,
  `sdk/src/odbc/ffi/connection.rs`, `sdk/src/odbc/ffi/cancel.rs`,
  `sdk/src/odbc/connect.rs`, `sdk/src/odbc/info.rs`, `sdk/src/odbc/diag.rs`,
  `sdk/src/odbc/response.rs`, `sdk/src/ipc/grpc.rs`,
  `test-harness/src/bin/mock_sidecar/`,
  `test-harness/tests/server_operation_enum.rs`,
  `test-harness/src/grpc_conformance.rs`, `tools/perf/src/mock/server.rs`,
  `samples/rust-sample/` (including `src/controller/mod.rs`),
  `samples/csharp-sample/`, `samples/java-sample/`; Microsoft ODBC 3.5
  Programmer's Reference:
  [SQLEndTran](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlendtran-function?view=sql-server-ver17),
  [SQLSetConnectAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17),
  [SQLDisconnect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17),
  [SQLGetInfo](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17),
  [Auto-Commit Mode](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/auto-commit-mode?view=sql-server-ver17),
  [Commit Mode](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/commit-mode?view=sql-server-ver17),
  [Effect of Transactions on Cursors and Prepared Statements](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/effect-of-transactions-on-cursors-and-prepared-statements?view=sql-server-ver17)
- **Amends:** none to an accepted decision. This ADR exercises the delegation
  in ADR 0027 decision 3 and settles the H2 transaction-policy scope it left
  open (transaction execution, autocommit ownership, the `SQLEndTran` wire
  path, the `SQL_SQL_CONFORMANCE` interaction, and the companion InfoTypes).
  ADR 0027's reporting bit `HelloResponse.supports_txn_capable = 19` and the
  `SQL_TXN_CAPABLE` forwarding mechanism are unchanged; ADR 0012 decision 3
  (connection attributes, including `SQL_ATTR_AUTOCOMMIT` and
  `SQL_ATTR_TXN_ISOLATION`, stay sidecar-owned and forwarded raw) is unchanged
  for a transaction-capable connection. One host-local capability gate is added
  in front of the raw forward: `SQL_AUTOCOMMIT_OFF` is refused with `HYC00`
  without a request when the connection's sidecar does not advertise execution
  capability (section 3); it is a capability gate like `SQLSetPos`'s `HYC00`,
  not attribute policy ownership. The host's current autocommit-only no-op
  contract is kept as the capability-absent fallback and as the autocommit-mode
  behavior.
- **Wire impact:** additive. `HelloRequest.supports_transactions = 17` (next
  free; the host sets it on every hello like the other request bits) and
  `HelloResponse.supports_transactions = 23` (next free). `Request.end_tran =
  45` (next free) carrying a new `EndTranRequest` message and `EndTranOperation`
  enum in `proto/connection.proto`; the reply reuses `Response.operation = 11`
  (`OperationResponse`), so no new `Response.body` entry. `end_tran` is a
  governed request: `crates/flex-odbc-proto/build.rs` adds it to `GOVERNED`
  (24 → 25) and `authorization.rs` extracts its `connection_id`. No
  `PROTOCOL_VERSION` bump, no new `ServerConfig` flag, no new attribute id. The
  host sends `end_tran` only to a sidecar that advertised bit 23 and only after
  the host advertised bit 17; a sidecar without bit 23 never receives it and
  keeps the autocommit-only no-op, and the host refuses `SQL_AUTOCOMMIT_OFF`
  locally with `HYC00` for that connection.
- **Grill:** required — [notes](0036-end-tran-forwarding-grill-notes.md)

## Context

### Shipped state: an autocommit-only host

The host and every sidecar are autocommit-only today:

- `SQLSetConnectAttr(SQL_ATTR_AUTOCOMMIT, ...)` is forwarded raw to the sidecar
  (`sdk/src/odbc/ffi/connection.rs:1230`, `sdk/src/odbc/attributes.rs`). The
  mock (`test-harness/src/bin/mock_sidecar/handlers/attributes.rs:249`) and the
  Java H2 sample (`samples/java-sample/.../WireBackend.java:2551`) accept only
  `SQL_AUTOCOMMIT_ON` and reject `SQL_AUTOCOMMIT_OFF` with
  `SQL_ERROR`/`HYC00` "transaction support is not implemented"; the CSV samples
  reject it the same way. `SQL_ATTR_TXN_ISOLATION` accepts
  `SQL_TXN_READ_COMMITTED` and rejects the other three levels with `HYC00`.
- `SQLEndTran` (`sdk/src/odbc/ffi/connection.rs:1018`) is a host-local no-op.
  `Connection::end_tran` (`sdk/src/odbc/handles/connection.rs:412`) and
  `Environment::end_tran` (`sdk/src/odbc/handles/env.rs:1130`) validate the
  handle, `HandleType`, token kind, `CompletionType` (`HY012`), and the DBC
  connected flag (`08003`), clear diagnostics, and return `SQL_SUCCESS` without
  sending a frame. The validation order and 22 scenarios are pinned in
  `docs/test-specs/phase-5/sql-end-tran.md` and exercised by
  `sdk/abi-tests/tests/connect.rs::end_tran_through_the_dll` (the `HY010`
  `SQL_NEED_DATA` step is added in Slice 1).
- `SQLGetInfo(SQL_SQL_CONFORMANCE)` returns the host-owned constant
  `SQL_SC_SQL92_ENTRY` (`sdk/src/odbc/info.rs:676`), available even before
  connect. `SQL_TXN_CAPABLE` follows ADR 0027: the host sends `get_info`
  InfoType 46 only when the sidecar advertised
  `HelloResponse.supports_txn_capable = 19`, validates the reply 0–4, caches
  it, and falls back to `SQL_TC_NONE` (0) when the bit is absent
  (`sdk/src/odbc/info.rs:844`). `SQL_CURSOR_COMMIT_BEHAVIOR` and
  `SQL_CURSOR_ROLLBACK_BEHAVIOR` are host-owned `SQL_CB_PRESERVE`
  (`sdk/src/odbc/info.rs:229`). `SQL_DEFAULT_TXN_ISOLATION` (26) and
  `SQL_TXN_ISOLATION_OPTION` (72) are connection-required reference defaults
  (0), not host-owned: they require an open connection (`08003` before connect)
  and the host answers the reference default.
- `SQLDisconnect` treats the sidecar `disconnect` frame as notification-only
  (`sdk/src/odbc/ffi/connection.rs:914`): a sent or deferred notice tears the
  connection down locally and returns `SQL_SUCCESS`; a failed notice also tears
  down locally and returns `SQL_SUCCESS_WITH_INFO`/`01002`; a missed
  `SQL_ATTR_CONNECTION_TIMEOUT` deadline is `SQL_ERROR`/`HYT01` and keeps the
  connection active. The sidecar's own failure SQLSTATE is carried in
  `IpcError::Server { code, .. }` (`sdk/src/sidecar.rs:605`) but is currently
  superseded by `01002`.

ADR 0027 deliberately stopped at reporting: it said a real sidecar must not
advertise a non-`NONE` `SQL_TXN_CAPABLE` until the H2 transaction-policy ADR
forwarded transaction control, and delegated the final transaction capability
shape (including any execution capability gating autocommit OFF and `SQLEndTran`
forwarding) to that ADR. `docs/compliance/agreed-findings.md` C4-2/H2 records
the contradiction: the host advertises `SQL_SC_SQL92_ENTRY` while its fallback
`SQL_TXN_CAPABLE` is `SQL_TC_NONE`.

### What the reference requires

Verbatim from the Microsoft ODBC 3.5 Programmer's Reference pages above:

- **`SQLEndTran` arguments.** `CompletionType` is "One of the following two
  values: SQL_COMMIT SQL_ROLLBACK." A value that is neither is
  `HY012` ("(DM) The value specified for the argument *CompletionType* was
  neither SQL\_COMMIT nor SQL\_ROLLBACK."). `HandleType` is
  `SQL_HANDLE_ENV` or `SQL_HANDLE_DBC`; any other value is `HY092`. An
  unconnected DBC is `08003` (DM). The Diagnostics table also lists `08007`,
  `25S01`, `25S02`, `25S03`, `40001`, `40002`, `HY000`, `HY001`, `HY008`,
  `HY010`, `HY013`, `HY115`, `HY117`, `HYC00` ("The driver or data source does
  not support the **ROLLBACK** operation."), `HYT01`, `IM001`, `IM017`, and
  `IM018`.
- **`SQLEndTran` semantics.**
  - "If no transactions are active, **SQLEndTran** returns SQL\_SUCCESS with no
    effect on any data sources."
  - "When a driver is in autocommit mode, the Driver Manager does not call
    **SQLEndTran** in the driver. **SQLEndTran** always returns SQL\_SUCCESS
    regardless of whether it is called with a *CompletionType* of SQL\_COMMIT
    or SQL\_ROLLBACK."
  - "Drivers or data sources that do not support transactions (**SQLGetInfo**
    *option* SQL\_TXN\_CAPABLE is SQL\_TC\_NONE) are effectively always in
    autocommit mode and therefore always return SQL\_SUCCESS for
    **SQLEndTran** whether or not they are called with a *CompletionType* of
    SQL\_COMMIT or SQL\_ROLLBACK."
  - Environment scope: "the driver will attempt to commit or roll back
    transactions, depending on the value of *CompletionType*, on all
    connections that are in a connected state on that environment. Connections
    that are not active do not affect the transaction." "The Driver Manager
    will return SQL\_SUCCESS only if it receives SQL\_SUCCESS for each
    connection. If the Driver Manager receives SQL\_ERROR on one or more
    connections, it returns SQL\_ERROR to the application, and the diagnostic
    information is placed in the diagnostic data structure of the environment.
    To determine which connection or connections failed during the commit or
    rollback operation, the application can call **SQLGetDiagRec** for each
    connection." "The Driver Manager does not simulate a global transaction
    across all connections and therefore does not use two-phase commit
    protocols."
  - A shared environment is `HY092`.
  - Cursor behavior is selected by `SQL_CURSOR_COMMIT_BEHAVIOR` /
    `SQL_CURSOR_ROLLBACK_BEHAVIOR`: `SQL_CB_DELETE` closes cursors and discards
    prepared state, `SQL_CB_CLOSE` closes cursors and keeps prepared state, and
    `SQL_CB_PRESERVE` "does not affect open cursors associated with the
    connection. Cursors remain at the row they pointed to prior to the call to
    **SQLEndTran**."
- **`SQLSetConnectAttr`.** `SQL_ATTR_AUTOCOMMIT` (102) accepts
  `SQL_AUTOCOMMIT_OFF` ("manual-commit mode") and `SQL_AUTOCOMMIT_ON`
  ("autocommit mode", the default). "Any open transactions on the connection
  are committed when SQL\_ATTR\_AUTOCOMMIT is set to SQL\_AUTOCOMMIT\_ON to
  change from manual-commit mode to autocommit mode." For
  `SQL_ATTR_TXN_ISOLATION` (108), the application must call `SQLEndTran` before
  changing the level; a change while a transaction is open is `HY011`
  ("Attribute cannot be set now").
- **`SQLDisconnect`.** "If an application calls SQLDisconnect while there is an
  incomplete transaction associated with the connection handle, the driver
  returns SQLSTATE 25000 (Invalid transaction state), indicating that the
  transaction is unchanged and the connection is open. An incomplete
  transaction is one that has not been committed or rolled back with
  **SQLEndTran**." The diagnostics table row adds "The transaction remains
  active."
- **Connection timeout SQLSTATE conflict.** The `SQLSetConnectAttr`
  `SQL_ATTR_CONNECTION_TIMEOUT` description says "The driver should return
  SQLSTATE HYT00 (Timeout expired) anytime that it is possible to time out in a
  situation not associated with query execution or login", while the
  `SQLEndTran` and `SQLDisconnect` diagnostics rows name `HYT01`. The
  function-specific `HYT01` row wins, consistent with the existing
  `SQLDisconnect` rule.
- **`SQLGetInfo`.**
  - `SQL_TXN_CAPABLE` (46) is `SQL_TC_NONE` (0), `SQL_TC_DML` (1),
    `SQL_TC_ALL` (2), `SQL_TC_DDL_COMMIT` (3), or `SQL_TC_DDL_IGNORE` (4):
    "(Because support of transactions is mandatory in SQL-92, a SQL-92
    conformant driver [any level] will never return SQL\_TC\_NONE.)"
  - `SQL_SQL_CONFORMANCE` (118) is `SQL_SC_SQL92_ENTRY` (1),
    `SQL_SC_FIPS127_2_TRANSITIONAL` (2), `SQL_SC_SQL92_INTERMEDIATE` (4), or
    `SQL_SC_SQL92_FULL` (8); no "no conformance" constant is defined.
  - `SQL_DEFAULT_TXN_ISOLATION` (26) is "the default transaction isolation
    level supported by the driver or data source, or zero if the data source
    does not support transactions."
  - `SQL_TXN_ISOLATION_OPTION` (72) is the bitmask of supported isolation
    levels: "A SQL-92 Entry level-conformant driver will always return
    SQL\_TXN\_SERIALIZABLE as supported."

### Scope note: `SQL_COMMIT_AND_ROLLBACK`

The task description names `SQL_COMMIT_AND_ROLLBACK` alongside `SQL_COMMIT` and
`SQL_ROLLBACK`. The reference defines only the two `CompletionType` values
`SQL_COMMIT` (0) and `SQL_ROLLBACK` (1); the repository defines only those two
(`sdk/src/odbc/mod.rs:69-71`) and contains no `SQL_COMMIT_AND_ROLLBACK`
identifier. This ADR therefore defines no third operation: any `CompletionType`
outside `{SQL_COMMIT, SQL_ROLLBACK}` stays `SQL_ERROR`/`HY012` before any
request, and the wire enum has only commit and rollback arms.

## Decision

### 1. Capability negotiation: an execution bit reconciled with ADR 0027

Two additive hello fields, both boolean, no protocol-version bump:

- **`HelloRequest.supports_transactions = 17`** — the host can send
  `EndTranRequest` and understands the transaction attribute policy. The host
  sets it `true` on every hello in `sdk/src/sidecar.rs::run_handshake`, like
  every other request capability bit.
- **`HelloResponse.supports_transactions = 23`** — the sidecar can execute
  transaction control: it accepts `SQL_AUTOCOMMIT_OFF`, commits on an
  OFF→ON change, rejects a `SQL_ATTR_TXN_ISOLATION` change with an open
  transaction as `HY011`, answers `disconnect` with `25000` while a transaction
  is active, and processes `end_tran`.

Reconciliation with ADR 0027:

- **`HelloResponse.supports_txn_capable = 19` stays the reporting gate** for
  `SQLGetInfo(SQL_TXN_CAPABLE)` (InfoType 46). The host's `txn_capable` path
  (`sdk/src/odbc/info.rs:844`) is unchanged and consults only bit 19; there is
  **no second independent gate** for `SQL_TXN_CAPABLE` reporting.
- **Bit 23 alone is the execution gate.** `transaction_capable(dbc)` is the
  bound session's `supports_transactions` (bit 23), independent of bit 19. The
  two bits mean different things: bit 23 says commit/rollback can be forwarded
  and `SQL_AUTOCOMMIT_OFF` is honored; bit 19 says InfoType 46 can be reported.
- **Sidecar contract, both directions.** A sidecar sets bit 23 only when the
  host advertised `HelloRequest.supports_transactions` (field 17) and the
  sidecar supports transaction control. A sidecar that sets bit 23 must also
  set bit 19 and answer `get_info` InfoType 46 with a non-`NONE` value (1–4)
  for every connection; a sidecar that reports a non-`NONE` InfoType 46 must
  set bit 23. The host trusts the hello contract, as for every other capability
  bit (ADR 0027 decision 3), and its defensive behavior for the two
  contract-violating combinations is: bit 23 without bit 19 is execution-capable
  but `SQL_TXN_CAPABLE` reports the `SQL_TC_NONE` fallback (reporting stays
  gated by bit 19); bit 19 without bit 23 is not execution-capable, so
  `SQL_AUTOCOMMIT_OFF` is refused locally and `SQLEndTran` no-ops even though
  `SQL_TXN_CAPABLE` may report 1–4.
- **Host-local capability gate for `SQL_AUTOCOMMIT_OFF`.** A set of
  `SQL_ATTR_AUTOCOMMIT` to `SQL_AUTOCOMMIT_OFF` on a connection whose sidecar
  session lacks bit 23 is `SQL_ERROR`/`HYC00` with no request (and no mirror or
  pre-connect record change), in both the connected and pre-connect state. The
  gate uses the same effective-session resolution as the forwarded set (the
  default session before connect, the bound session after) and runs before the
  request. On a host-only (config-failed) environment there is no session, so
  the gate is skipped and the existing no-transport mapping applies
  (`SQL_ERROR`/`08S01`), as for every forwarded attribute
  (`sql-attributes.md`, host-only environment). This prevents an application
  from entering manual-commit
  mode on a connection whose `SQLEndTran` cannot forward, including against a
  sidecar that would accept `OFF` raw. If the default session advertises bit 23
  but the session bound at connect does not, the connect replay rejects the
  recorded `OFF` with `HYC00` and fails the connect. `SQL_AUTOCOMMIT_ON` still
  forwards raw to the sidecar's policy.
- **Old host, new sidecar.** The sidecar keys its behavior on the host's
  request bit. When `HelloRequest.supports_transactions` is absent or false, a
  transaction-capable sidecar behaves exactly as before this ADR for that
  session: it leaves bit 23 false, rejects `SQL_AUTOCOMMIT_OFF` with `HYC00`,
  answers `SQL_TXN_CAPABLE` with `SQL_TC_NONE` (0) so an old host's fallback
  stays truthful, and does not accept `end_tran`. An old host therefore never
  sees a transaction-capable claim it cannot forward.
- **New host, old sidecar.** A sidecar that omits field 23 (proto3 false) is
  not transaction-capable: the host refuses `SQL_AUTOCOMMIT_OFF` locally with
  `HYC00` (the same SQLSTATE the old sidecar itself answered, now without the
  request), never sends `end_tran`, and keeps the host-local no-op.

### 2. Wire request: `end_tran = 45` and `EndTranRequest`

- `proto/driver.proto`, `Request.body`:
  `EndTranRequest end_tran = 45;` (field 44 is `get_type_info`).
- `proto/connection.proto` (the domain file; `driver.proto` imports it):
  ```proto
  // SQLEndTran commit/rollback (ADR 0036). The operation mirrors the two ODBC
  // CompletionType values; any other value never crosses the wire.
  message EndTranRequest {
      uint64 connection_id = 1;
      EndTranOperation operation = 2;
  }

  enum EndTranOperation {
      END_TRAN_OPERATION_UNSPECIFIED = 0;
      END_TRAN_OPERATION_COMMIT = 1;
      END_TRAN_OPERATION_ROLLBACK = 2;
  }
  ```
  The enum follows the `SetPosOperation` precedent (`proto/statement.proto:117`):
  an explicit `UNSPECIFIED = 0` arm, and the host never sends it.
- **Reply:** the existing `Response.operation = 11` (`OperationResponse`),
  carrying `success`, `sql_state`, `error_message`, `status`, and
  `diagnostics`. No new `Response.body` field. `OperationResponse`'s
  result/page/affected-rows/output/parameter fields are unused for `end_tran`
  and are ignored by the host.
- **Governed request:** `end_tran` joins `GOVERNED` in
  `crates/flex-odbc-proto/build.rs` (24 → 25 entries); `Operation::EndTran` is
  generated and `Operation::governed()` is true. `authorization.rs` adds
  `request::Body::EndTran(end_tran) => (id(end_tran.connection_id), None, None)`
  to `request_context`. No `ServerConfig` flag and no `service.rs` change: like
  every other data operation, authorization is the listener's policy over the
  classified request. The proto schema compatibility guard passes because the
  change is additive.
- **Sidecar reply rules.** A sidecar that receives `end_tran`:
  - commits or rolls back the connection's active transaction per `operation`
    and answers `OperationResponse` with `success = true` (or
    `status = SUCCESS_WITH_INFO` with a warning SQLSTATE/message when the
    backend warns); when no transaction is active it still answers
    `SUCCESS` (the reference's no-active-transaction rule);
  - answers `OperationResponse` with `success = false`, the backend's SQLSTATE
    and message (and `diagnostics` when present) when commit or rollback fails;
    `HYC00` is the appropriate reply when the backend cannot roll back
    (reference `HYC00` row);
  - never answers `NO_DATA`;
  - answers `HY012` for `END_TRAN_OPERATION_UNSPECIFIED` or an unknown enum
    value;
  - follows the mock/sidecar convention for an unknown connection id
    (`HY000`) and a closed connection (`08003`);
  - answers `HYC00` when transaction support is not active for the session
    (bit 23 withheld, or the host did not advertise field 17).

### 3. Autocommit ownership: sidecar policy, host read-only mirror

**Ownership.** The sidecar remains the owner of `SQL_ATTR_AUTOCOMMIT` (102) and
`SQL_ATTR_TXN_ISOLATION` (108): validation, storage, read-back, and policy stay
forwarded raw under ADR 0012 decision 3, with no new attribute id and no change
to the `set_attribute`/`get_attribute` messages. The host adds no attribute
policy of its own; the single host-local gate is the execution-capability check
on `SQL_AUTOCOMMIT_OFF` (section 1): a connection whose sidecar lacks bit 23
answers `HYC00` with no request.

- A sidecar with execution capability (bit 23 advertised) accepts and stores
  `SQL_AUTOCOMMIT_OFF` and `SQL_AUTOCOMMIT_ON`, defaults to ON, and returns the
  stored value from `SQLGetConnectAttr`. A successful set to ON while the
  stored value was OFF commits any open transaction before switching to
  autocommit mode (reference). A `SQL_ATTR_TXN_ISOLATION` set while a
  transaction is open is `SQL_ERROR`/`HY011` and leaves the stored value
  unchanged. Any other value of `SQL_ATTR_AUTOCOMMIT` is `HY024` (existing
  policy).
- A sidecar without execution capability keeps the pre-0036 policy:
  `SQL_AUTOCOMMIT_OFF` is `HYC00`, the getter returns ON, and
  `SQL_ATTR_TXN_ISOLATION` keeps its existing policy.
- `SQLDisconnect` on a transaction-capable sidecar with an incomplete
  transaction (not committed or rolled back with `SQLEndTran`) answers
  `OperationResponse success = false, sql_state = "25000"` and keeps the
  connection open and the transaction unchanged (section 5).

**Host mirror.** The host keeps a read-only, tri-state mirror of the
connection's autocommit mode in `ConnectionAttributes`
(`sdk/src/odbc/attributes.rs`), next to the timeout atomics:
`autocommit: AtomicU8` with `On`, `Off`, and `Unknown`, default `On`.

- It is updated on a forwarded `set_attribute` for `SQL_ATTR_AUTOCOMMIT`:
  - a `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO` reply stores `Off` when the value
    was `SQL_AUTOCOMMIT_OFF` and `On` otherwise (the sidecar rejects invalid
    values, so the mirror never sees one on a successful reply); a pre-connect
    success is also recorded in `pre_connect_attributes` as today;
  - a non-success reply (the sidecar rejected the value, for example `HY024`
    or `HYC00`) leaves a known state unchanged;
  - a timeout (`HYT01`), cancel (`HY008`), transport failure, or
    malformed/unexpected reply sets `Unknown`, because the sidecar handler may
    have applied the value after the client stopped waiting (ADR 0002).
- A successfully replayed pre-connect `SQL_ATTR_AUTOCOMMIT` set during
  `replay_pre_connect_attributes` (`sdk/src/odbc/connect.rs:642`) updates the
  mirror by the same rules; a rejected replay leaves a known state unchanged
  and fails the connect, and an outcome-unknown replay sets `Unknown` and
  fails the connect.
- It resets to `On` on teardown: successful disconnect, failed connect,
  connection release/free, and `restore_connections_on`
  (`sdk/src/odbc/handles/env.rs:838`). A transparent reopen re-allocates the
  server connection autocommit-ON with no transaction, so the reopen loses the
  transaction and reverts the mirror to `On`. `shutdown_on` does not touch
  connections, so no reset is placed there. A pre-connect `Off` recorded before
  a failed connect is cleared with the pre-connect record on free.
- It is **never** read for `SQLGetConnectAttr(SQL_ATTR_AUTOCOMMIT)` (that still
  forwards to the sidecar) and never changes the attribute policy. Its only
  readers are `SQLEndTran` (whether to cross the wire) and `SQLDisconnect`
  (whether the disconnect is transaction-relevant): `Off` and `Unknown` take
  the forwarding/observing paths when the sidecar is execution-capable, and
  `On` takes the local no-op / notification path.

The sidecar's stored value is authoritative. The mirror is stale only after an
outcome-unknown failure (timeout, cancel, transport, malformed reply) or a
sidecar that violates the capability contract (for example returns success for
OFF without implementing it), which is the same trust model as every other
hello bit. `Unknown` routes conservatively: `SQLEndTran` forwards `end_tran`
(sidecar contract: `end_tran` in autocommit mode is a `SUCCESS` no-op) and
`SQLDisconnect` uses the observing request path, so a sidecar that did apply
`Off` still gets its commit/rollback and its `25000`.

### 4. Host `SQLEndTran` behavior

**Validation order is unchanged** (`docs/test-specs/phase-5/sql-end-tran.md`,
pinned):

1. Null token, or a token absent from the handle registry → `SQL_INVALID_HANDLE`,
   no diagnostic.
2. `HandleType` other than `SQL_HANDLE_ENV`/`SQL_HANDLE_DBC` →
   `SQL_ERROR`/`HY092` on the resolved handle.
3. A live token whose kind is not the requested `HandleType` →
   `SQL_INVALID_HANDLE`, no diagnostic.
4. `CompletionType` other than `SQL_COMMIT` (0) / `SQL_ROLLBACK` (1) →
   `SQL_ERROR`/`HY012` on the resolved handle, before any connection check or
   request.
5. `HandleType = SQL_HANDLE_DBC` and the connection is not connected →
   `SQL_ERROR`/`08003` on the DBC.
6. `HandleType = SQL_HANDLE_DBC` and a statement on the connection is in
   `SQL_NEED_DATA` → `SQL_ERROR`/`HY010` on the DBC, before any request (the
   host's existing `has_pending_need_data` gate, the same one `SQLDisconnect`
   and `SQLSetConnectAttr` use). This applies to both the shipped and the
   forward path.
7. Routing below.

`HY012`/`HY092` remain host-enforced for direct-FFI callers even though the
reference marks them (DM); the `SQL_NEED_DATA` clause of the reference's `HY010`
row is also (DM) and the host enforces it the same way. `SQL_COMMIT_AND_ROLLBACK`
is not a value; any other `CompletionType` is step 4.

**DBC scope.** Let `transaction_capable(dbc)` be
`capabilities().supports_transactions` (bit 23) for the DBC's bound session
(section 1).

- **Local no-op path** — `!transaction_capable(dbc)` **or** the autocommit
  mirror is `On`: clear the DBC's diagnostics and return `SQL_SUCCESS` with no
  request. This preserves today's contract for every old sidecar (autocommit /
  no-transaction paragraphs of the reference) and keeps the autocommit-mode
  rule for direct-FFI callers (the DM does not call the driver in autocommit
  mode, and the host does not send a transaction request for a connection in
  autocommit mode).
- **Forward path** — `transaction_capable(dbc)` and the mirror is `Off` or
  `Unknown`: send `EndTranRequest { connection_id: dbc.connection_id(),
  operation }` through the connection's bound session on the existing
  connection-scoped request path (`env.request_with_refresh`, the `get_info`
  path, including the single `28000` refresh retry when both peers advertised
  `supports_auth_refresh`), under the DBC's `SQL_ATTR_CONNECTION_TIMEOUT`
  deadline. The request is a data-channel request and therefore serializes
  with the environment's other requests (ADR 0002); no registry or object lock
  is held across the round trip. The deadline SQLSTATE is `HYT01`: the
  reference's `SQL_ATTR_CONNECTION_TIMEOUT` description says `HYT00`, but the
  function-specific `SQLEndTran` diagnostics row names `HYT01` and wins, as
  for `SQLDisconnect`.

Reply mapping for the forward path. `SQLEndTran` uses a dedicated mapping, not
the shared `map_reply`: `status = ERROR` or `success = false` is `SQL_ERROR`
(even when `status` is `SUCCESS`), `status = SUCCESS` is `SQL_SUCCESS`,
`status = SUCCESS_WITH_INFO` is a warning, and `NO_DATA` is an unexpected reply.

| Reply / failure | Return | Diagnostics / effect |
|---|---|---|
| `Response.operation`, `SUCCESS` | `SQL_SUCCESS` | clear DBC diagnostics |
| `Response.operation`, `SUCCESS_WITH_INFO` | `SQL_SUCCESS_WITH_INFO` | post the reply's SQLSTATE (default `01000`) and diagnostics on the DBC |
| `Response.operation`, `ERROR` or `success = false` | `SQL_ERROR` | post the sidecar's SQLSTATE (empty → `HY000`), message, and diagnostics on the DBC; transaction state is the sidecar's (a sidecar-supplied `25S01`/`25S02`/`25S03`/`40001`/`40002`/`HYC00` passes through) |
| `Response.operation`, `NO_DATA` | `SQL_ERROR`/`HY000` | unexpected reply; sidecar must answer `SUCCESS` |
| any other response body, or malformed body | `SQL_ERROR`/`HY000` | unexpected reply; session stays usable |
| missed `SQL_ATTR_CONNECTION_TIMEOUT` deadline | `SQL_ERROR`/`HYT01` | session stays usable |
| cancelled (`IpcError::Cancelled`, or a sidecar `HY008` reply) | `SQL_ERROR`/`HY008` | post on the DBC; transaction outcome unknown; autocommit mirror unchanged, so a retry or `SQLDisconnect` applies |
| transport failure | `SQL_ERROR`/`08007` | sidecar shut down; the reference's `08007` row ("cannot be determined whether the requested COMMIT or ROLLBACK occurred before the failure") |

The DBC's own diagnostics are cleared on entry as today; a success clears them,
an error posts the mapped record. `SQL_SUCCESS_WITH_INFO` is now a possible
return for a forwarded call (reference Returns list); the local no-op path
never returns it. The host synthesizes no `25S01`/`25S02`/`25S03` (no global
transaction or two-phase commit; the reference says the Driver Manager does not
simulate one); a sidecar-supplied value passes through.

**ENV scope.** The reference describes the Driver Manager fanning out to each
driver connection; for direct-FFI callers the host is the only actor, so it
performs the fan-out itself:

- Snapshot the live connection handles in ascending handle-id order (the
  `Environment.connections` set is unordered; ascending order makes the
  fan-out deterministic and testable). No registry or object lock is held
  across a round trip: resolve each DBC fresh before its turn and skip one
  that was freed or disconnected meanwhile.
- Skip connections that are unconnected, whose autocommit mirror is `On`, or
  whose sidecar is not transaction-capable (no active transaction to end; the
  reference says inactive connections do not affect the transaction and the DM
  does not call the driver in autocommit mode). If no connection is eligible
  (including an empty ENV and a config-failed ENV), clear the ENV diagnostics
  and return `SQL_SUCCESS` with no request.
- Send one `EndTranRequest` per eligible connection, sequentially, in the
  snapshot order, each through its own connection-scoped path and deadline as
  in the DBC path. The environment's per-request serialization (ADR 0002) is
  respected by the existing channel slot.
- An eligible connection with a statement in `SQL_NEED_DATA` gets no request
  and counts as a per-connection `HY010` failure; the fan-out continues.
- A per-connection failure reply (`ERROR`/`success = false`) posts its
  SQLSTATE/message/diagnostics on that DBC and the fan-out **continues** to the
  remaining eligible connections: the reference says the driver attempts all
  connected connections and the application can inspect each connection. The
  first failure (in order) is retained for the ENV diagnostic. A malformed or
  unexpected per-connection reply is `HY000` on that DBC and also continues; a
  cancelled per-connection request is `HY008` on that DBC and also continues.
- A per-connection timeout (`HYT01`) stops the fan-out: the connection timeout
  applies per request, and continuing would multiply the latency across the
  remaining connections. The failure posts on that DBC and on the ENV;
  remaining connections keep their transactions untouched. This stop is a
  recorded deviation from the reference's "will attempt to commit or roll back
  transactions ... on all connections that are in a connected state on that
  environment" (Consequences, recorded deviations).
- A transport failure (`08007`) marks only that DBC's bound session failed:
  the failure posts on that DBC, later DBCs bound to the same failed session
  are skipped (each receives the same `08007` record without a request, so
  per-connection diagnostics identify it), and the fan-out continues for DBCs
  bound to other sessions (an environment holds one session per configuration
  location, `sdk/src/odbc/handles/env.rs:269`).
- Aggregate result after the loop:
  - no failure and no warning → `SQL_SUCCESS`, clear ENV diagnostics;
  - at least one warning and no failure → `SQL_SUCCESS_WITH_INFO`, post the
    first warning's SQLSTATE/message on the ENV (each warning stays on its
    DBC);
  - at least one failure → `SQL_ERROR`, post the first failure's
    SQLSTATE/message on the ENV; each failed DBC keeps its own diagnostic, so
    the application can call `SQLGetDiagRec` per connection (reference).
  - A warning on one connection and a failure on another is `SQL_ERROR`; the
    failure takes precedence.
- ENV scope over a config-failed environment has no session and no connected
  DBC, so it stays `SQL_SUCCESS` (existing scenario).

**Statement and cursor effect.** The host touches no cursor, statement, result
page, binding, or prepared state on either path. `SQL_CURSOR_COMMIT_BEHAVIOR`
and `SQL_CURSOR_ROLLBACK_BEHAVIOR` stay the host-owned `SQL_CB_PRESERVE`
answers, so the reference leaves cursor behavior driver-defined and this driver
chooses preserve. The sidecar contract requires a transaction-capable sidecar to
preserve open cursor snapshots and prepared statements across commit and
rollback (the static snapshot is not discarded by `end_tran`); the host's
buffered page, fetch position, and prepared text are untouched, matching
`SQL_CB_PRESERVE`.

**Diagnostics.** A successful call clears the resolved handle's diagnostics
(DBC or ENV). `HY092`/`HY012` post on the resolved token's handle as today;
`SQL_INVALID_HANDLE` posts nothing. Forwarded errors post on the DBC that
failed and, for ENV scope, the first one also on the ENV. Transport failures
shut the sidecar down and follow the existing `finish_dbc`/`finish_session`
diagnostic path.

### 5. `SQLDisconnect` and an active transaction: a narrow exception

The notification-only disconnect rule stays for every connection except one
case: a **transaction-capable** connection in manual-commit mode (execution
capability present and the autocommit mirror `Off` or `Unknown`).

- For that connection, `SQLDisconnect` sends `disconnect` on the normal
  connection-scoped request path (`env.request_with_connection`, no `28000`
  refresh retry; a `28000` reply is a non-`25000` failure and follows the
  `01002` teardown rule) under `SQL_ATTR_CONNECTION_TIMEOUT`, so the reply is
  always observed. The deferred notice path cannot observe a reply (its
  failure reporter only sees a write failure), so a deferred disconnect could
  tear down a connection whose transaction the sidecar refused to end. The
  observing path is deliberately blocking: it waits behind another
  connection's in-flight data request on the environment's data slot and can
  return `HYT01` where the notification path would defer and return
  `SQL_SUCCESS`; that cost is accepted because the reply is the only way to
  observe `25000`.
- A reply with `success = false` and `sql_state = "25000"` (the reference's
  SQLSTATE, for an incomplete transaction — one not committed or rolled back
  with `SQLEndTran`) returns `SQL_ERROR` with `25000` on the DBC (and the
  sidecar's message). The connection stays connected with its statements,
  descriptors, and transaction unchanged; the autocommit mirror stays `Off` or
  `Unknown`, so the application can call `SQLEndTran` and retry the disconnect.
  New `SqlState` variants for `25000` and `08007` (the `SQLEndTran` transport
  failure in section 4) are added in Slice 1.
- Any other failure reply keeps the existing rule: tear the connection down
  locally and return `SQL_SUCCESS_WITH_INFO`/`01002` (the sidecar SQLSTATE is
  superseded). A transport failure tears down locally with `01002` and shuts
  the sidecar down if the transport has not already; a missed deadline is
  `SQL_ERROR`/`HYT01` and keeps the connection active for a retry.
- A successful disconnect tears down locally and resets the autocommit mirror
  to `On`.
- For every other connection (autocommit mirror `On`, or sidecar not
  transaction-capable), `SQLDisconnect` keeps the existing notification-only
  path and behavior unchanged. A `25000` reply on that path (a sidecar
  contract violation, since no transaction can be active) remains `01002`.

### 6. `SQL_TXN_CAPABLE`, `SQL_SQL_CONFORMANCE`, and the isolation InfoTypes

- **`SQL_TXN_CAPABLE` (46)** keeps the ADR 0027 mechanism unchanged: bit 19
  gates the forwarded `get_info` request, the reply is validated 0–4, cached
  per connection, and cleared on disconnect; the `SQL_TXN_CAPABLE` ODBCINST
  override stays first. With this ADR, a transaction-capable sidecar (bit 23
  and bit 19) answers a value in 1–4 that matches its backend, so the host
  reports it; an autocommit-only sidecar keeps reporting `SQL_TC_NONE` (or
  withholding bit 19). The host does not cross-validate the InfoType 46 value
  against bit 23; a bit-23-without-bit-19 sidecar therefore reports the
  `SQL_TC_NONE` fallback (section 1).
- **`SQL_SQL_CONFORMANCE` (118)** stays the host-owned
  `SQL_SC_SQL92_ENTRY` constant on every DBC, including an
  allocated-but-never-connected DBC (the Driver Manager probes host-owned
  values before connect, and the reference defines only the four SQL-92
  levels, with no "no conformance" constant). With a transaction-capable
  sidecar the `SQL_TXN_CAPABLE` SQL-92 sentence is satisfied (a SQL-92
  conformant driver never returns `SQL_TC_NONE`) and transaction control is
  forwarded. The SQL-92 Entry requirements for `SQL_TXN_ISOLATION_OPTION` (72)
  and `SQL_DEFAULT_TXN_ISOLATION` (26) remain unmet until Slice 3; with 72 = 0
  the reference's "valid values for *ValuePtr* can be determined by calling
  **SQLGetInfo** with *InfoType* equal to SQL_TXN_ISOLATION_OPTIONS" has no
  discoverable valid value. With an autocommit-only sidecar the pre-existing
  deviation stands (`SQL_SC_SQL92_ENTRY` with `SQL_TC_NONE`); it is recorded
  in the phase-5 spec's conflicts and in the phase-4 H2 note, not hidden by a
  new host-side value.
- **`SQL_DEFAULT_TXN_ISOLATION` (26) and `SQL_TXN_ISOLATION_OPTION` (72)** stay
  connection-required reference defaults (0) in this ADR's implementation
  slice — not host-owned; they require an open connection (`08003` before
  connect). `SQL_ATTR_TXN_ISOLATION` stays sidecar-owned forwarded (ADR 0012
  decision 3). The reference's SQL-92 Entry requirement that
  `SQL_TXN_ISOLATION_OPTION` include `SQL_TXN_SERIALIZABLE` and that
  `SQL_DEFAULT_TXN_ISOLATION` be a supported level when transactions exist is
  a known deviation for a transaction-capable sidecar; it is recorded as a
  follow-up (section 8, Slice 3) because the host has no basis to claim
  isolation levels until the sidecar contract defines them (the mock's fixture
  policy accepts only `SQL_TXN_READ_COMMITTED` today, and a Slice 1 fix would
  still violate the `SQL_TXN_SERIALIZABLE` sentence). The mock's transaction
  mode keeps that isolation policy: it accepts `SQL_TXN_READ_COMMITTED`,
  answers `HYC00` (optional feature not implemented) for the other three
  defined levels, answers `HY024` (invalid attribute value) for an out-of-set
  value, and answers `HY011` when a change is attempted with a transaction
  open. Slice 3 aligns InfoType 72 discovery with the accepted set.
- **Recorded deviations.** (1) For a transaction-capable sidecar the driver
  reports `SQL_SC_SQL92_ENTRY` and `SQL_TXN_CAPABLE` 1–4 while InfoTypes 26/72
  stay 0, so the SQL-92 Entry requirements for 72 and 26 are unmet until Slice
  3 (the `SQL_TXN_CAPABLE` sentence is satisfied; the InfoType 72 sentence is
  not). (2) ENV scope stops on the first per-connection timeout rather than
  attempting every connected connection (section 4). (3) The host does not
  synthesize `25S01`/`25S02`/`25S03`; sidecar-supplied values pass through.

### 7. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar** (`test-harness/src/bin/mock_sidecar/`):
  - Default mode is unchanged: `supports_transactions` is false, the hello
    literal adds the field as false, `SQL_AUTOCOMMIT_OFF` is `HYC00`,
    `SQL_TXN_CAPABLE` defaults to `SQL_TC_NONE` (0), and every existing test
    stays green.
  - New fixture mode `MOCK_SIDECAR_TRANSACTIONS=1`: the hello handler (which
    already stores `host_supports_parameter_arrays` at `mod.rs:3757`) also
    stores `host_supports_transactions = hello_request.supports_transactions`;
    when both the mode and the host bit are set, `HelloResponse` advertises
    `supports_transactions = true` and `supports_txn_capable = true` unless
    `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1` (a contract-violating fixture for the
    host's defensive fallback); InfoType 46 answers
    `MOCK_SIDECAR_TXN_CAPABLE` or, in the mode, the default `SQL_TC_DML` (1).
    With the mode on but the host bit false, the session behaves as default
    (bit 23 false, OFF `HYC00`, InfoType 46 answers 0).
  - Transaction state per connection in the mode: the connection attribute
    store gains an autocommit flag (default ON) and an `in_transaction` flag.
    Setting OFF stores it; setting ON while OFF commits (clears
    `in_transaction`) and stores ON; `get_attribute(SQL_ATTR_AUTOCOMMIT)`
    returns the stored value; a `SQL_ATTR_TXN_ISOLATION` change while
    `in_transaction` is `HY011`; a successful execute/exec-direct while in
    manual-commit mode sets `in_transaction`; `end_tran` commit/rollback clears
    it and answers success (also when no transaction is open); a commit or
    rollback failure fixture leaves it unchanged.
  - `end_tran` dispatch: `request_name` maps `EndTran` to `"end_tran"`; the
    unimplemented-function reply maps it to `SQLEndTran`; the request carries
    no page bounds. The reply is an `OperationResponse`. Failure fixtures reuse
    the mock's existing switches: `MOCK_SIDECAR_SQLSTATE` with optional
    `MOCK_SIDECAR_MESSAGE` (for example `40001`, `HYC00`), and
    `MOCK_SIDECAR_MODE=hang-end-tran` (the existing bounded `hang-<operation>`
    hold, released so the session stays usable, to exercise `HYT01`); shape
    fixtures `MOCK_SIDECAR_END_TRAN_NO_DATA=1` (returns `NO_DATA` to exercise
    the host's `HY000`) and `MOCK_SIDECAR_END_TRAN_UNEXPECTED=1` (returns a
    non-operation reply). Without transaction support active for the session it
    answers `HYC00`; `END_TRAN_OPERATION_UNSPECIFIED`/unknown answers `HY012`;
    unknown/closed connection ids follow the existing `HY000`/`08003`
    convention.
  - `disconnect`: in the mode, an incomplete transaction (not committed or
    rolled back with `end_tran`) with autocommit OFF answers
    `OperationResponse success = false, sql_state = "25000"`; otherwise the
    existing success reply. The connection and its attribute store stay intact
    on `25000`; a successful disconnect keeps the existing behavior.
  - Request reporting and the mock's unit tests cover the new request name and
    reply; the `page bounds` helper skips it (no `max_rows`/`max_bytes`).
- **Server crate** (`crates/flex-odbc-server/`): `build.rs` adds `"end_tran"`
  to `GOVERNED`; `authorization.rs` adds the `EndTran` connection-id arm;
  `tests.rs` adds `supports_transactions` to the exhaustive `HelloResponse`
  and `HelloRequest` literals and a context test for `EndTran`; `service.rs`
  is unchanged.
- **Proto crate** (`crates/flex-odbc-proto/`): the generated `Operation` enum
  gains `EndTran`; `src/lib.rs`'s `operation_governed_partition_is_24_and_11`
  list gains `EndTran`, its asserts become 25 governed / 11 exempt / 36 names,
  and the test is renamed accordingly; the cases table grows 35 → 36 with an
  `EndTran` round-trip; `tests/wire.rs` adds the request/reply round-trip; the
  schema compatibility guard sees only additive fields.
- **Host** (`sdk/src/`): `sidecar.rs` adds `supports_transactions` to
  `SidecarCapabilities`, `From<&HelloResponse>`, and the handshake request;
  `ipc/grpc.rs` updates its exhaustive `HelloRequest`/`HelloResponse` test
  literals; `session.rs` adds the `EndTran` arm to its exhaustive body match;
  `odbc/attributes.rs` adds the tri-state autocommit mirror;
  `odbc/handles/connection.rs` and `odbc/handles/env.rs` gain the wire path,
  the ENV fan-out, and the `restore_connections_on` mirror reset;
  `odbc/ffi/connection.rs` updates `SQLEndTran`, `set_connect_attr` (the
  local `HYC00` gate), and `SQLDisconnect`; `odbc/ffi/cancel.rs` and
  `odbc/ffi/env.rs` update their exhaustive hello literals; `odbc/connect.rs`
  updates the mirror and the capability gate during replay and its exhaustive
  `HelloResponse` literal (`connect.rs:1180`); `odbc/response.rs` gains the
  dedicated `end_tran` reply mapping; `odbc/diag.rs` adds the `25000` and
  `08007` states. `odbc/info.rs` is unchanged.
- **Samples:** all three samples compile against the regenerated bindings
  (C#/Java generate at build time). The Rust sample's `HelloResponse` literal
  (`samples/rust-sample/src/view/response_factory.rs:221`) adds
  `supports_transactions: false`, and its controller's exhaustive
  `match request.body` (`samples/rust-sample/src/controller/mod.rs`) gains an
  `EndTran` arm returning `HYC00`, like `Enumerate`. The C# and Java samples'
  governed-operation maps and connection-id context switches gain `EndTran`
  (`end_tran`) and answer `HYC00` without executing transactions. The Rust and
  C# CSV samples stay autocommit-only (no bit 23, `SQL_AUTOCOMMIT_OFF`
  refused, `SQL_TC_NONE`). The Java H2 sample keeps autocommit-only in Slice 1
  and gains transaction support in Slice 2.
- **Tests:** unit tests for the tri-state mirror, capability copy, the local
  `HYC00` gate, routing, reply mapping (including `HY008`, `08007`, `NO_DATA`),
  ENV fan-out (per-session transport stop, `HY010`), and disconnect `25000`;
  the ABI test `end_tran_through_the_dll` gains transaction-mode sections
  (`MOCK_SIDECAR_TRANSACTIONS=1`: OFF accepted, commit/rollback forwarded,
  OFF→ON commit, ENV fan-out with per-connection failures, `25000` disconnect
  keeps the connection, `HYT01`/`HY008`/`HY000`/`08007` mapping, capability-
  absent fallback unchanged, `SQL_NEED_DATA` `HY010`); `test-harness/tests/
  connection_attributes.rs` adds the transaction-mode attribute tests;
  `test-harness/tests/server_operation_enum.rs` updates its `GOVERNED` copy
  (24 → 25, add `end_tran`), the three `Request.body` field-count asserts
  (35 → 36), the governed/exempt assert (24/11 → 25/11), and the names count
  (35 → 36); `test-harness/src/grpc_conformance.rs` and
  `tools/perf/src/mock/server.rs` update their hello literals;
  cross-implementation runs exercise the mock and any advertising sample.
- **Docs:** `docs/developer/sidecar-guide.md` capability table adds
  `supports_transactions` (request 17, response 23) and the request table adds
  `end_tran = 45` with its contract; `docs/test-specs/phase-5/sql-end-tran.md`
  carries the forwarding contract (updated in Slice 0); the phase-4
  `sql-get-info.md` H2 note is updated; `docs/developer/conformance-matrix.md`
  and the deferred entry closure are updated; the `SQLEndTran`,
  `SQLDisconnect`, and `SQLSetConnectAttr` behavior bullets in
  `.claude/rules/odbc-behavior.md` and the envelope-entry list in
  `.claude/rules/wire-protocol.md` (add `end_tran = 45`; also correct the
  already-missing `get_type_info = 44`) are updated by operator-applied drafts
  if the lane cannot write `.claude/`.

### 8. Staged slices

- **Slice 0 (this task, docs-only):** ADR 0036, its grill notes, and the
  phase-5 `sql-end-tran.md` update. No proto, host, mock, or sample change.
- **Slice 1 (follow-up task `end-tran-forwarding`):** the additive wire change
  (proto, `build.rs`, server crate, proto tests), the host execution bit, the
  local `SQL_AUTOCOMMIT_OFF` gate and tri-state autocommit mirror, the DBC and
  ENV `SQLEndTran` paths (including the `HY010` gate, `HY008`/`08007` mapping,
  and per-session transport stop), the `SQLDisconnect` observing `25000` path,
  the mock transaction fixture mode and fixtures, the sample compile and
  classification updates (Rust controller arm, C#/Java governed maps and
  context arms), the `server_operation_enum` guard and hello-literal updates,
  the unit/ABI/harness/cross-implementation tests, and the documentation
  updates (including the operator-applied `.claude/rules/` drafts). The
  existing autocommit-only behavior stays the fallback.
- **Slice 2 (follow-up task):** the Java H2 sample advertises
  `supports_transactions` (when the host bit is set), maps JDBC
  `setAutoCommit(false)`/`commit`/`rollback` to the attribute and `end_tran`
  paths, reports its `SQL_TXN_CAPABLE` value, answers `25000` on disconnect
  with an active transaction, and answers `HY011` for an isolation change with
  an open transaction.
- **Slice 3 (follow-up task):** transaction-isolation InfoTypes
  `SQL_DEFAULT_TXN_ISOLATION` (26) and `SQL_TXN_ISOLATION_OPTION` (72), making
  them capability-aware or forwarded through `get_info` and reconciling the
  sidecar's `SQL_ATTR_TXN_ISOLATION` policy with the SQL-92 Entry requirement
  (`SQL_TXN_SERIALIZABLE`).
- **Removal (owner decides timing):** when every supported sidecar advertises
  `supports_transactions`, the dual path can drop the capability gate, reserve
  `HelloRequest` field 17 and `HelloResponse` field 23 (never reuse; ADR 0017
  precedent), and keep `end_tran` and the host's autocommit-ON no-op. Until
  then the gate and the no-op fallback stay.

### 9. Compatibility and rollback

| Host \ sidecar | old sidecar (no bit 23) | new sidecar (bit 23, host bit set) |
|---|---|---|
| old host (no request bit 17) | unchanged: no-op, sidecar refuses OFF | sidecar sees no request bit: behaves autocommit-only, reports `SQL_TC_NONE`, refuses OFF; host no-op |
| new host (request bit 17) | bit 23 absent: host refuses OFF locally with `HYC00` (no request), no-op fallback, no `end_tran` | manual-commit `SQLEndTran` forwarded; autocommit-ON no-op; `25000` disconnect honored |

The change is additive and capability-gated in both directions, so the
rollback order is safe either way: reverting the sidecar first leaves the new
host on the no-op fallback; reverting the host first leaves the new sidecar
seeing no request bit and behaving autocommit-only. No existing request,
attribute id, or `PROTOCOL_VERSION` changes.

## Consequences

- **Positive.** `SQLEndTran` commit and rollback cross the wire with an
  additive capability-gated request and no protocol-version bump; the host
  keeps its autocommit-only no-op for every old sidecar and for autocommit
  mode, and refuses `SQL_AUTOCOMMIT_OFF` locally on a connection whose sidecar
  cannot forward commit/rollback; autocommit and isolation ownership stays with
  the sidecar under ADR 0012; the SQL-92 `SQL_TXN_CAPABLE` contradiction is
  resolved for a transaction-capable sidecar; the `SQLDisconnect` `25000` rule
  is honored without changing the notification-only rule for other
  connections; the mock and the Java H2 sample can exercise the path.
- **Negative.** The host grows a tri-state mirror that must stay synchronized
  with a sidecar-owned attribute, and the ENV fan-out is sequential across
  connections (one request per eligible connection, serialized by the
  environment channel); the observing `SQLDisconnect` path for a manual-commit
  connection is blocking and can wait behind another connection's request or
  return `HYT01` where the notification path returns `SQL_SUCCESS`; the mock
  gains transaction state and fixtures; the ABI and harness tests gain a
  transaction-mode configuration; the `SQLDisconnect` rule gains a
  capability-gated exception.
- **Risks.** A sidecar that violates the hello contract can leave the
  reporting and execution bits inconsistent (bit 23 without bit 19: execution
  works but `SQL_TXN_CAPABLE` falls back to `SQL_TC_NONE`; bit 19 without bit
  23: `SQL_TXN_CAPABLE` reports 1–4 while `SQLEndTran` no-ops and `OFF` is
  refused locally), or can return success for OFF without implementing it; the
  host trusts hello bits like every other capability, and the mock and
  cross-implementation tests pin the contract. After an outcome-unknown failure
  (timeout, cancel, transport, malformed reply) the mirror is `Unknown` and
  routing is conservative (`end_tran` forwarded, observing disconnect). The ENV
  fan-out's stop on a per-connection timeout leaves later connections
  untouched; a transport failure stops only the failed session's remaining
  connections and other sessions continue. `SQL_DEFAULT_TXN_ISOLATION` and
  `SQL_TXN_ISOLATION_OPTION` remain 0 for a transaction-capable sidecar until
  Slice 3. The cursor preserve contract depends on each sidecar keeping
  snapshots across commit/rollback.
- **Recorded deviations.** (1) InfoTypes 26/72 stay 0 for a transaction-capable
  sidecar while it reports `SQL_SC_SQL92_ENTRY` and `SQL_TXN_CAPABLE` 1–4
  (SQL-92 Entry requires 72 to include `SQL_TXN_SERIALIZABLE` and 26 to name a
  supported level); Slice 3 closes it. (2) ENV scope stops on the first
  per-connection timeout rather than attempting every connected connection
  (reference: "the driver will attempt to commit or roll back transactions
  ... on all connections that are in a connected state on that environment").
  (3) The host does not synthesize `25S01`/`25S02`/`25S03` (no global
  transaction or two-phase commit); sidecar-supplied values pass through.

## Alternatives considered

- **Unconditional `end_tran` with no capability bit.** Rejected: an old
  sidecar would receive an unknown request and answer `HY000`/`HYC00`, and an
  old host paired with a new sidecar would accept autocommit OFF and then
  silently never send commit; ADR 0019/0007 require additive,
  capability-gated evolution.
- **Reusing `supports_txn_capable` (19) as the execution gate.** Rejected:
  ADR 0027 defined it as a reporting capability; a sidecar may report
  `SQL_TXN_CAPABLE` without forwarding commit/rollback, and conflating the two
  would make the reporting gate a second independent gate for execution. A
  separate execution bit (23), keyed to the host's request bit (17), keeps
  reporting unchanged.
- **Host-side transaction emulation or storing autocommit in the host.**
  Rejected: the host has no connection to the data source and cannot execute
  commit/rollback; moving `SQL_ATTR_AUTOCOMMIT` from forwarded to host-owned
  would amend ADR 0012 decision 3 and duplicate the sidecar's state. The host
  mirror is read-only routing state, never read-back.
- **Reusing `set_attribute`/`get_attribute` or a connection attribute for
  commit/rollback.** Rejected: `SQLEndTran` is an operation, not an attribute
  value; overloading an attribute id would be ambiguous with
  `SQL_ATTR_AUTOCOMMIT` and would not fit the raw id/value model.
- **Putting `EndTranRequest` in `proto/driver.proto`.** Rejected: `driver.proto`
  holds the envelope; domain messages live in the flat domain files
  (`connection.proto`), as with `SetPosRequest` in `statement.proto`.
- **A third `SQL_COMMIT_AND_ROLLBACK` operation.** Rejected: no ODBC constant
  exists; the reference accepts only `SQL_COMMIT` and `SQL_ROLLBACK` and
  defines `HY012` for any other value.
- **Global two-phase commit / synthesizing `25S01`–`25S03` across the ENV
  fan-out.** Rejected: the reference says the Driver Manager does not simulate
  a global transaction or use two-phase commit; the host fans out sequentially
  and reports the first failure, leaving each connection's own diagnostic. A
  sidecar-supplied `25S01`/`25S02`/`25S03` still passes through.
- **Forwarding `SQL_AUTOCOMMIT_OFF` raw to every sidecar.** Rejected: a
  sidecar that accepted OFF without advertising execution capability (a
  contract violation or an old sidecar) would leave the application in
  manual-commit mode on a connection whose `SQLEndTran` is a no-op; the local
  `HYC00` gate keeps manual commit unreachable without execution capability.
- **Keeping the notification-only `SQLDisconnect` and special-casing a `25000`
  failure in the deferred notice reporter.** Rejected: a deferred notice never
  observes a reply, so the connection could be torn down while its transaction
  is active; the observing request path is the only reliable way to honor
  `25000`, at the cost of blocking on the data slot.
- **Returning `SQL_SUCCESS` from ENV scope when a connection warns.** Rejected:
  ODBC returns `SQL_SUCCESS_WITH_INFO` when a call warns and no error occurs;
  the first warning is posted on the ENV and each stays on its DBC.
- **Treating a `25000` disconnect reply as `01002`.** Rejected: the reference
  explicitly returns `25000` and keeps the connection open with the transaction
  active; the notification-only rule stays for every other failure and for
  non-transaction-capable connections.
- **Always sending `end_tran` even in autocommit mode.** Rejected: the
  reference says the DM does not call the driver in autocommit mode; a request
  would also reach old sidecars. The mirror keeps the autocommit-mode no-op.
- **Using `SQL_ATTR_QUERY_TIMEOUT` for `end_tran`.** Rejected: the reference's
  `HYT01` row names the connection timeout; `SQL_ATTR_CONNECTION_TIMEOUT`
  matches the other connection-scoped requests.
- **Making `SQL_SQL_CONFORMANCE` return 0 without a transaction-capable
  sidecar.** Rejected: the reference defines no "no conformance" constant, the
  value is host-owned and available before connect, and changing it would
  alter Driver Manager classification; the residual deviation is recorded.

## Follow-ups

- The `end-tran-forwarding` task (Slice 1) implements the wire change, host
  paths, mock mode, tests, and docs.
- The Java H2 sample transaction support (Slice 2).
- Transaction-isolation InfoTypes 26/72 (Slice 3).
- Phase-4 `sql-get-info.md` H2 note, `docs/developer/sidecar-guide.md`,
  `docs/developer/conformance-matrix.md`, and the deferred-entry closure (lane
  2's close task).
- The `.claude/rules/odbc-behavior.md` `SQLEndTran`, `SQLDisconnect`, and
  `SQLSetConnectAttr` bullet updates and the `.claude/rules/wire-protocol.md`
  envelope-entry update (`end_tran = 45`; also correct the already-missing
  `get_type_info = 44`) as operator-applied drafts if the lane cannot write
  `.claude/`.
- The dual-path removal when every supported sidecar advertises
  `supports_transactions` (owner decides the timing).
