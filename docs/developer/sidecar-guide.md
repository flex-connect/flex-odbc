# 1. Scope and reader

This guide is for the engineer who writes a sidecar for flex-odbc: the server
that owns the database client, the connection and statement state, and the
result data, while `flex_odbc.dll` owns the ODBC C ABI. It describes the
current gRPC-over-TLS transport only. The host is always the gRPC client and
the sidecar is always the gRPC server.

The normative sources are:

- the protocol schema, `proto/service.proto` and the domain files beside it:
  https://github.com/flex-connect/flex-odbc/blob/main/proto/service.proto
- the Rust server SDK, `crates/flex-odbc-server`:
  https://github.com/flex-connect/flex-odbc/blob/main/crates/flex-odbc-server/src/lib.rs
- the operator guide, `docs/developer/grpc-deployment.md`:
  https://github.com/flex-connect/flex-odbc/blob/main/docs/developer/grpc-deployment.md
- ADR 0002 (cancellation and concurrency), ADR 0004 (typed values), ADR 0007
  (gRPC transport), ADR 0008 (transport authentication), and ADR 0009
  (data-source authentication):
  https://github.com/flex-connect/flex-odbc/tree/main/docs/adr

Read this guide for the contract and the invariants. Read the `.proto` files
for field-level detail; do not duplicate their schemas by hand. Read the
deployment guide for operator-facing configuration, TLS provisioning, and
failure SQLSTATEs.

# 2. What the host owns and what the sidecar owns

| Concern | Host (`flex_odbc.dll`) | Sidecar |
|---|---|---|
| ODBC surface | Exports the C ABI, validates handles, arguments, and function sequence | None |
| Handles | Opaque environment, connection, statement, and descriptor tokens | Receives numeric connection and statement ids on the wire |
| Diagnostics | Per-handle diagnostic records, return codes, ANSI/wide text | Supplies `sql_state` and `error_message` for its failures |
| ODBC attributes | Stores and validates stmt/connect/env attributes | Receives `set_env_attr` and the execution-time values it implies |
| Configuration | Reads the `ODBCINST.INI` driver key, resolves DSNs and connection strings | Receives the final connection string plus optional auth material |
| Data-source auth | Infers the credential family, carries bare credential values, runs OAuth2 and PKCE | Validates received material and applies the API-key name/placement; a UID-only or anonymous connect may still read `UID` from the redacted string |
| Transport auth | TLS client, optional client certificate, bearer token metadata | TLS listener, optional mutual TLS, bearer token check |
| Authorization | Never authorizes; forwards the sidecar's denial SQLSTATE | Decides each governed request (ADR 0007 §4a), denies with `42000`, audits to stderr |
| Data transport | One channel per environment, request ids, deadlines, paging policy, cancel scheduling | gRPC service, one application session per channel |
| Result conversion | Converts typed cells to the application's C targets | Produces typed cells that match each column's SQL type family |
| Database work | None | Connections, cursors, query execution, catalog semantics, SQLSTATEs |

The boundary is deliberate: the sidecar never sees an ODBC handle, a C data
buffer, or a descriptor. It sees protocol messages and returns protocol
messages.

The trust boundaries are also separate. The host validates the OAuth2/OIDC
provider HTTPS connection against the Windows system trust store only; it
accepts no external PEM trust-root key (`OAuth2CaFile`/`OAuth2CaCert` are
rejected with `IM001`). TLS between the sidecar and the data source is owned by
the sidecar and its backend, not by the SDK.

# 3. One-session-per-environment lifecycle

The host opens exactly one TLS channel per ODBC environment at
`SQLAllocHandle(SQL_HANDLE_ENV)`. The channel is opened lazily at environment
allocation, not at `SQLConnect`. Who starts the sidecar process depends on the
deployment mode (ADR 0021):

- **Operator-started (the default).** The host is a pure gRPC client. The
  operator, a service manager, or the test harness starts the sidecar first and
  keeps it running for the session; `TransportEndpoint` names it.
  `SidecarCommand` is a retired pipe-era name and is ignored.
- **Host-launched (opt-in).** `SidecarLaunchExecutable` names a sidecar
  executable and `SidecarLaunchArgs` its optional arguments (section 10). The
  host starts the process
  at the first environment allocation that needs it, choosing a free loopback
  port and dialing `https://127.0.0.1:<port>`. One launched process serves
  every environment and connection of that driver key in the host process;
  each environment still keeps its own channel and `hello`/`alloc_env` session.
  The host stops the process after `SidecarIdleTimeoutMs` with no connected
  connection and no request in flight under any sharing environment: a
  connected session holds it, `SQLFreeHandle(SQL_HANDLE_ENV)` does not stop it,
  and the next sidecar-backed call relaunches it on a new port.

The wire below is identical in both modes; a launched sidecar speaks the same
protocol, though the host authenticates it with a per-child certificate pin,
delivers its material over stdin, and captures, redacts, and mirrors its stderr
for launch diagnostics (section 10).

```text
SQLAllocHandle(ENV)
  host -> sidecar   hello       (request_id 0)
  sidecar -> host   HelloResponse
  host -> sidecar   alloc_env   (request_id 1)
  sidecar -> host   OperationResponse
SQLDisconnect
  host -> sidecar   disconnect
SQLFreeHandle(DBC)
  host -> sidecar   disconnect (only if still connected)
  host -> sidecar   free_connect
SQLFreeHandle(ENV)
  host -> sidecar   free_env
  host closes the channel
```

The `hello` and `alloc_env` handshake uses a fixed 30-second host deadline.
Requests sent after the handshake are numbered monotonically from 2. In launch
mode the host first spawns the child on the chosen port and dials it; the
process is already running in the operator-started mode.

- `SQLDisconnect` sends `disconnect` and keeps the channel and sidecar session
  open, so a later `SQLConnect` on the same environment reuses it.
- `SQLFreeHandle(DBC)` sends a best-effort `disconnect` when the connection is
  still open, then `free_connect`. A live statement or explicit descriptor
  handle makes the free `HY010` and sends nothing.
- `SQLFreeHandle(ENV)` sends `free_env` and closes the channel. The reply and
  any transport error are ignored because the environment is going away.
  Freeing a parent with live children is `HY010` and sends nothing.

The teardown notices are notification-only. The host does not wait for the
data round-trip slot: a notice sent while the slot is busy is deferred and
written when the slot frees. The sidecar must release the server-side cursor
on `free_stmt` and the server-side connection and its statements on
`disconnect`/`free_connect`; a notice the sidecar never receives leaves that
state until the session ends. A failed notice (transport, timeout, or a
failure reply) is recorded as `08S01` on the environment, and the host still
frees its local handle. `SQLDisconnect` posts `01002` with
`SQL_SUCCESS_WITH_INFO` after the local teardown when the notice fails; a
`SQL_ATTR_CONNECTION_TIMEOUT` expiry stays `HYT01` and leaves the connection
active. On a connection whose autocommit mirror is `Off` or `Unknown`
(ADR 0036), `SQLDisconnect` instead sends `disconnect` on the
connection-scoped request path to observe `25000` (§5, §6).

The server side creates one application session per accepted channel, lazily
on the first authorized call after TLS and authentication (not on TCP accept).
There is no pooling and no session reuse across channels. `max_connections`
(default 64, `0` unlimited) caps live authenticated sessions; a call over the
cap is refused with `ResourceExhausted` before the session factory runs. The
session ends exactly once, on whichever event arrives first:

- the reply to a routed `free_env` (the handler marks the reply to close);
- the channel closing for any reason;
- the idle policy closing a quiet channel;
- the connected-session hard cap closing a connected session;
- server shutdown.

The Rust server SDK (`SessionHandler::close`), the C# server
(`ISessionHandler.Close`), and the Java server (`SessionHandler.close`) all
run that cleanup exactly once. Load per-channel state in the session factory,
not in process-global mutable state, so a closed channel releases it.

The idle close defaults to 300 seconds without activity and never fires while
a call is in flight. Setting the idle timeout to zero disables it. A connected
session is also closed after `connected_idle_timeout` (default 3600 seconds,
`0` disables it) without activity; any call resets the timer, and the cap
never fires while a call is in flight. The Rust server SDK's `ServerConfig`
carries both timeouts.

The host applies a matching policy from its side. Outside launch mode,
`TransportIdleTimeoutMs` is a driver-key `REG_SZ` decimal millisecond count read
once at `SQLAllocHandle(SQL_HANDLE_ENV)`: absent or empty is 300000, `0`
disables the host close, and an unusable value leaves the environment
present-but-unusable so a connect entrypoint reports `IM001`. With no request in
flight and no connected connection, the host closes the channel without sending
`free_env`; the next sidecar-backed call reopens it, reruns `hello`/`alloc_env`,
and re-allocates each disconnected connection, so environment and connection
handles stay valid. Launch mode does not read `TransportIdleTimeoutMs`; the
child's `SidecarIdleTimeoutMs` stop governs the process, and the next
sidecar-backed call relaunches it on a new port with fresh material. A channel
closed by the server or lost to a transport failure is not reopened: later
calls fail fast and the application must allocate a new environment (ADR 0007
§5).

# 4. The gRPC transport and the v1 envelope

`proto/service.proto` defines one unary RPC:

```text
service Sidecar {
  rpc Call(Request) returns (Response);
}
```

Every operation, including cancellation, is one unary call. HTTP/2 frames the
messages, so there is no length prefix and no stdin/stdout protocol. The
envelope is protocol version 1:

```text
Request  { protocol_version = 1; request_id; oneof body }
Response { protocol_version = 1; request_id; oneof body }
```

Rules every sidecar must honor:

- Echo `request_id` exactly. The host validates the echoed id and the reply's
  `protocol_version`. A mismatch, or a reply with no body, is an envelope-level
  protocol failure: the host reports `08S01` and shuts the session down.
- Set `protocol_version` to 1. The host rejects another version with `08S01`.
  The Rust server SDK rejects a request whose `protocol_version` is not 1 with
  `FailedPrecondition("unsupported protocol_version")` before dispatch, and
  accepts at most one `hello` per channel: a repeated or concurrent `hello`
  returns `FailedPrecondition` and never reaches the handler.
- Send exactly one reply per call. The generated service enforces one
  response. A well-formed envelope that carries an unrelated `oneof` body is a
  reply-shape error (`HY000`), not a transport failure.
- The maximum encoded message size is 64 MiB in both directions. The Rust
  server SDK and both native samples configure the limit; the host checks a
  request size before sending it.
- TLS is mandatory. There is no plaintext mode. If a `TransportTokenFile` is
  configured, the host sends `authorization: Bearer <token>` metadata on every
  call, including the out-of-band cancel. A token must be a legal gRPC
  metadata value.
- Log to stderr only. `stdout` carries no protocol traffic; keeping logs off
  it preserves the existing deployment guidance and keeps the process usable
  under a supervisor. In launch mode the host captures, drains, redacts, and
  mirrors that stderr; stdout stays inherited. The host's own opt-in call trace
  (`TraceFile`/`TraceMaxBytes` in the driver key; see
  [odbc-support.md](odbc-support.md#diagnostics-and-tracing)) is separate from
  the sidecar's stderr logs and records only the ODBC boundary, never wire
  frames or sidecar internals.
- Do not put secrets in `error_message`. The host never logs a token, key
  bytes, or PEM contents, and a sidecar should follow the same rule.

The Rust server SDK applies resource bounds to the tonic `Server::builder()`:
`max_concurrent_streams` (default 16), `concurrency_limit_per_connection`
(default 8), `http2_keepalive_interval` (default 30 s), and
`http2_keepalive_timeout` (default 10 s), and sets TCP keepalive on each
accepted socket (`tcp_keepalive`, default 60 s). A zero value disables
`max_concurrent_streams`, `concurrency_limit_per_connection`,
`http2_keepalive_interval`, or `tcp_keepalive`. A zero
`http2_keepalive_timeout` leaves tonic's 20-second default, which takes effect
only while `http2_keepalive_interval` is enabled. The TLS configuration and
`ServerConfig` are built once and shared across connections.

The client imposes an internal one-second connect timeout so an unreachable
endpoint fails fast. That internal bound is not an ODBC session deadline.

Every channel in the process is driven by one multi-thread Tokio runtime with
four worker threads, named `flex-odbc-grpc`. Closing a channel (`SQLFreeHandle`
on the environment, or an idle close) ends that channel's dispatch task and
drops the channel so the peer observes the connection close; the runtime itself
is process-lifetime and is never shut down. The client applies HTTP/2 keepalive
on every endpoint (a 30-second ping interval, a 10-second ping timeout, pings
while idle) and a 60-second TCP keepalive, so a half-open peer is detected
instead of leaving a call waiting. The module is pinned in the process before
the first runtime thread starts, so a thread that outlives an unloaded DLL
cannot execute unmapped code.

# 5. Capability negotiation and authentication material

The host sends `HelloRequest` with `min_version` and `max_version` set to 1 and
with every capability flag set to `true` because it can send each form.
`HelloResponse.version` must be 1; another version is an establish-time
transport failure and leaves a host-only environment whose connect reports
`08001`.

| Field | Meaning |
|---|---|
| `supports_cancel` | The sidecar can answer `CancelRequest` and interrupt or acknowledge a call |
| `supports_auth_material` | The sidecar understands `ConnectRequest.auth`; structured authentication is mandatory, so a sidecar without this bit is `IM001` before `auth_config` or `connect` for Basic (`UID`/`PWD`), bearer, API key, OAuth2, integrated, and certificate (a UID-only or anonymous connect carries no secret and still works) |
| `supports_auth_config` | The sidecar understands the `auth_config` request |
| `supports_static_cursor` | The sidecar can retain a bounded snapshot and serve position-addressed pages |
| `supports_auth_refresh` | The sidecar understands the `refresh_auth` request |
| `supports_output_parameters` | The sidecar returns `OutputParameter` records |
| `supports_integrated_auth` | The sidecar can run the integrated (SSPI) exchange |
| `supports_certificate_auth` | The sidecar can load a client certificate from a store thumbprint or file and use it for the data-source TLS handshake; meaningful only with `supports_auth_material` |
| `supports_bookmarks` | The sidecar sets `Row.bookmark` and resolves `FetchRequest.bookmark`; meaningful only with `supports_static_cursor` |
| `supports_enumeration` | The sidecar answers the setup-only `EnumerateRequest` (field 15); `EnumerateResponse.supported` decides each scope |
| `supports_get_info_advertisement` | The sidecar populates `HelloResponse.get_info_values` (field 21) with environment-scoped `SQLGetInfo` capability values; the host reads the list only when the request bit and the response bit are true |
| `supports_type_info` | The sidecar answers `GetTypeInfoRequest` (field 44) with its own type catalog; absent or false keeps the host-local 18-row fallback |
| `supports_txn_capable` | The sidecar answers `get_info` InfoType 46 (`SQL_TXN_CAPABLE`) with the connection's true value; this is the reporting and transaction gate (ADR 0027, ADR 0036). A value of `SQL_TC_NONE` (0), or a withheld bit, keeps the host on the autocommit-only path; values 1–4 enable manual commit and `end_tran` forwarding |
| `supports_transactions` | Retained for wire compatibility only (ADR 0036): the host sets `HelloRequest.supports_transactions` (field 17) unconditionally and the sidecar sets `HelloResponse.supports_transactions` (field 23) when it honors `end_tran`, `SQL_AUTOCOMMIT_OFF`, and the `25000` disconnect contract. The host gate is the sidecar's `SQL_TXN_CAPABLE` value, not this response bit |
| `supports_user_name` | The sidecar answers `get_info` InfoType 47 (`SQL_USER_NAME`) with the connection's database user as a text value (ADR 0037); advertise only when it does, and answer every connected InfoType 47 with `success = true` and `text` (never `HYC00`); absent or false keeps the host's empty-string fallback with no request |
| `supports_parameter_arrays` | The sidecar executes `Parameter.values` and returns `OperationResponse.parameter_rows` (field 22); the host sets `HelloRequest.supports_parameter_arrays` (field 16) unconditionally and sends `values` only when the response bit is true |
| `supports_bulk_operations` | The sidecar serves `BulkRequest` (field 46) and returns `OperationResponse.bulk_rows` (field 14) (ADR 0040); the host sets `HelloRequest.supports_bulk_operations` (field 18) unconditionally and sends `bulk` only when the response bit (25) and `supports_static_cursor` are both true; bulk writes also need `supports_set_pos`; by-bookmark operations also need `supports_bookmarks` |

Advertise a capability only when the behavior is implemented. A false bit is
always safe; a true bit that is not honored produces a host-side failure or a
degraded cursor.

**Bulk operations and multirow `SQLSetPos` (ADR 0040).** The host sets
`HelloRequest.supports_bulk_operations = 18` unconditionally. A sidecar that
implements `BulkRequest` and returns `OperationResponse.bulk_rows` sets
`HelloResponse.supports_bulk_operations = 25`. Effective bulk read requires
`supports_static_cursor` and the response bit; effective bulk write additionally
requires `supports_set_pos`; the by-bookmark operations additionally require
`supports_bookmarks`. Without the effective capability the host rejects the
call with `HYC00` before any request. The host reads
`SQL_ATTR_ROW_OPERATION_PTR` at call time for multirow `SQLSetPos`
(`REFRESH_ROWS`/`UPDATE_ROWS`/`DELETE_ROWS`) and filters ignored rows before
building the request; the sidecar never sees the pointer. The host builds the
request incrementally and stops with `HY000` before adding the row whose
encoded size would exceed `MAX_MESSAGE_SIZE`; it checks the final
`Request::encoded_len()` and never marks the transport dead for a host-built
oversize request. The sidecar bounds the encoded reply by `MAX_MESSAGE_SIZE`
and returns a whole-request `HY000` with empty `bulk_rows` when exceeded. It
processes rows in order without retaining beyond the snapshot. Inserted rows
carry bookmark `row_count + k`, are bookmark-addressable but not in fetch
order, and `Page.row_count` and `FetchRequest.bookmark` (`1..=row_count`) are
unchanged; tombstones apply to inserted rows. A later execute sees the base
table (inserted rows visible, deleted rows gone). The mock's test hooks are
`MOCK_SIDECAR_BULK_FAIL_ROW`, `MOCK_SIDECAR_BULK_FAIL_SQLSTATE`,
`MOCK_SIDECAR_BULK_WARN_ROW`, `MOCK_SIDECAR_BULK_WARN_SQLSTATE`,
`MOCK_SIDECAR_BULK_WHOLE_FAIL`, `MOCK_SIDECAR_BULK_NO_SET_POS`, and
`MOCK_SIDECAR_BULK_REPLY_LIMIT`.

**Parameter arrays (ADR 0029).** The host sets
`HelloRequest.supports_parameter_arrays = 16` unconditionally. A sidecar that
executes a `Parameter.values` list and returns `OperationResponse.parameter_rows`
sets `HelloResponse.supports_parameter_arrays = 22`. The host sends `values`
only when the response bit is true; without it,
`SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE)` above one is `HYC00` at set time and a
descriptor-set `SQL_DESC_ARRAY_SIZE` above one with a bound parameter is `HYC00`
at execute, before any request. A sidecar that receives `values` without the
host's request bit rejects with `HY000`. The six `SQL_ATTR_PARAM*` attributes
are host-owned and never cross the wire; the mock and the Java sample keep them
in the forwarded `HYC00` group for an old host.

**Transactions (ADR 0036).** The host sets `HelloRequest.supports_transactions =
17` unconditionally and keeps `HelloResponse.supports_transactions` (bit 23)
for wire compatibility only. The transaction gate is the sidecar's
`SQL_TXN_CAPABLE` answer: advertise `HelloResponse.supports_txn_capable` (bit
19) and answer `get_info` InfoType 46 with a numeric value 0–4 per connection.
`SQL_TC_NONE` (0), or a withheld bit, keeps the autocommit-only host gate;
values 1–4 enable manual commit and `end_tran` forwarding. The sidecar contract
for 1–4 is to accept and store `SQL_AUTOCOMMIT_OFF`, execute `end_tran`
commit/rollback, and answer `25000` on `disconnect` with an incomplete
transaction while keeping the connection and attribute store.

- `SQLSetConnectAttr(SQL_ATTR_AUTOCOMMIT)` validates 0/1 (`HY024` otherwise).
  Before connect it records the attribute with no frame and returns
  `SQL_SUCCESS`; connect queries `SQL_TXN_CAPABLE` only when a pre-connect 102
  was recorded, then `SQL_TC_NONE` drops it (mirror `On`, no 102 frame, no
  warning), while 1–4 replays it after `GetInfo`. Connected on `SQL_TC_NONE`
  (or withheld bit 19), `SQL_AUTOCOMMIT_OFF` answers
  `SQL_SUCCESS_WITH_INFO`/`01S02` and keeps `On` with no 102 frame; `ON`
  succeeds locally. With 1–4 the raw value is forwarded and the host keeps a
  tri-state mirror (`On`/`Off`/`Unknown`, default `On`) that follows a
  successful forwarded set or connect replay, stays unchanged on a rejection,
  and becomes `Unknown` on a timeout, cancel, transport failure, or malformed
  reply. The mirror is never read for `SQLGetConnectAttr`; it resets to `On` on
  a successful disconnect, a failed connect, release/free, and
  `restore_connections_on`. A `SQL_TXN_CAPABLE` query failure fails connect
  after tearing down the binding (a transport failure also marks the mirror
  `Unknown`).
- `SQLGetConnectAttr(SQL_ATTR_AUTOCOMMIT)` answers `On` locally before connect
  and when the sidecar reports `SQL_TC_NONE` (or withheld bit 19), with no
  frame; with 1–4 it forwards `get_attribute`. A query failure posts its
  diagnostics.
- `SQLEndTran(SQL_HANDLE_DBC, dbc, SQL_COMMIT|SQL_ROLLBACK)` is a local
  `SQL_SUCCESS` with no request when the mirror is `On`, the sidecar reports
  `SQL_TC_NONE`, or the sidecar session is host-only. With manual commit and
  capability 1–4 it sends `EndTranRequest { connection_id, operation }`
  (`Request.end_tran = 45`). The reply maps `SUCCESS` to `SQL_SUCCESS`,
  `SUCCESS_WITH_INFO` to a warning (default `01000`), a failure or
  `success = false` to `SQL_ERROR` with the sidecar SQLSTATE (empty becomes
  `HY000`), `NO_DATA`/unexpected/malformed to `HY000`, a connection-timeout
  expiry to `HYT01`, a cancel to `HY008`, and a transport failure to `08007`
  with the sidecar shut down. `SQL_NEED_DATA` on the connection is `HY010`
  before any request.
- `SQLEndTran(SQL_HANDLE_ENV, env, ...)` snapshots the live connections in
  ascending handle order and forwards to each eligible one sequentially; a
  connection freed, disconnected, mirror-`On`, or reporting `SQL_TC_NONE` is
  skipped. Each eligible connection's `SQL_TXN_CAPABLE` is queried; a query
  failure is posted and recorded as a failure while the fan-out continues. A
  per-connection failure, malformed reply, cancel, or `HY010` continues the
  fan-out; a timeout stops it (recorded deviation); a transport failure marks
  only that session's remaining connections `08007` without a request. The ENV
  returns `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO` (first warning), or
  `SQL_ERROR` (first failure), and each failed DBC keeps its own diagnostic.
- `SQLDisconnect` on a connection whose mirror is `Off` or `Unknown` sends
  `disconnect` on the connection-scoped request path (no `28000` refresh retry)
  under `SQL_ATTR_CONNECTION_TIMEOUT` to observe `25000`: a `25000` failure
  reply keeps the connection, its statements and descriptors, the open
  transaction, and the mirror intact and posts the sidecar's message on the
  DBC; any other failure reply tears down with `01002`; a transport failure
  tears down with `01002` and shuts the sidecar down; a timeout is `HYT01` and
  keeps the connection active. Other connections keep the notification-only
  path, where `25000` is `01002`.

`HelloResponse.unimplemented_functions` is an additive, non-boolean field: the
list of ODBC functions this sidecar does not implement. A starter sample
declares its gaps there; the mock and the Java sample declare nothing and run
strict. The list does not change which requests the host sends—the host calls
every function it supports, and the sidecar answers a declared gap with
`HYC00` (never `IM001`, which is the Driver Manager's "function not supported"
classification). The harness reads the list for skip attribution only (§11).
A version-1 sidecar that predates the field simply omits it.

**`SQLGetInfo` capability advertisement (ADR 0028).** The host sets
`HelloRequest.supports_get_info_advertisement = 15` unconditionally. A sidecar
that implements the advertisement sets
`HelloResponse.supports_get_info_advertisement = 20` and populates
`repeated GetInfoValue get_info_values = 21` only when the request bit is true;
set the response bit even with an empty list ("I advertise, with no overrides;
use the host defaults"). The host reads `get_info_values` only when the
response bit is true; a false or absent bit ignores the list in full, even if
non-empty. Each `GetInfoValue { info_type, oneof value { text = 2;
number = 3 } }` carries a numeric ODBC InfoType id (aliases share an id) and
one typed value; the oneof arm is required (`text: ""` and `number: 0` are
valid). Only the 61 advertisable capability InfoTypes (the host-owned
capability defaults, excluding `SQL_MAX_IDENTIFIER_LEN`, `SQL_MAX_STATEMENT_LEN`,
`SQL_SQL_CONFORMANCE`, and `SQL_ODBC_INTERFACE_CONFORMANCE`) are accepted. The
host validates the list once when the channel is installed: the variant must
match the InfoType's format (`text` for character and Y/N, `number` for the
numeric widths), a Y/N value is exactly `"Y"` or `"N"`, text is at most 128
UTF-8 bytes, a number fits the C width, the four `SQL_MAX_*_NAME_LEN` ids are
at most 128, and a duplicated id is malformed. A malformed or non-advertisable
entry is ignored for that id (malformed-as-absent, no diagnostic), and the host
falls back to its built-in default. Per-call precedence is the per-driver
ODBCINST `SqlGetInfo.<InfoTypeName>` override, then the hello advertisement,
then the host built-in default, then the connector-side override.
`SQL_TXN_CAPABLE` (46) and other non-advertisable ids are unchanged and an
entry for one is ignored. The advertisement is environment configuration
installed with the channel and kept across an idle close; a reopen replaces it,
and a failed establish or reopen leaves the previous map. A sidecar that
predates the fields omits them and the host uses its built-in defaults.

**`SQLGetTypeInfo` capability (ADR 0026).** The host sets
`HelloRequest.supports_type_info = 13` unconditionally. A sidecar that serves
its own type catalog sets `HelloResponse.supports_type_info = 18`; absent or
false keeps the host-local 18-row fallback with no request sent. When true,
`SQLGetTypeInfo`/`SQLGetTypeInfoW` send `GetTypeInfoRequest { connection_id,
statement_id, data_type, max_rows, max_bytes }` (`Request.get_type_info = 44`)
with `data_type` forwarded unchanged and the catalog page defaults. The reply
is the existing `OperationResponse` with `Result` and the first bounded `Page`;
later pages use `fetch` keyed by `(connection_id, statement_id)`. The backend
owns the 19 reference columns (optional columns may follow column 19), the
`DATA_TYPE` filtering and ordering, and the effective ODBC version family:
under ODBC 3.x it reports datetime codes 91/92/93, under ODBC 2.x 9/10/11 and
the 2.x approximate-numeric `COLUMN_SIZE` (24/53). `SQL_ALL_TYPES` returns the
published types, a valid ODBC type the backend does not publish returns the 19
columns with zero rows, and an invalid value is a failed reply with `HY004`.
The host does not sort, filter, or remap the rows. A successful reply clears
prepared state; a backend rejection leaves the statement unchanged, while a
malformed reply, timeout, cancel, transport failure, or unexpected reply clears
the local prepared/result state. With `supports_static_cursor` and
`supports_bookmarks`, the cursor sets 1-based `Row.bookmark` and honors
`start_row`/`bookmark`/`bookmark_offset`.

The data-source authentication exchange (ADR 0009) is gated by the same
handshake:

1. After `alloc_connect` and before `connect`, the host sends `auth_config`
   only when both `supports_auth_material` and `supports_auth_config` are true.
   The request carries the connection id and the redacted connection string:
   `OAuth2ClientSecret`, `OAuth2RefreshToken`, `OAuth2AccessToken`,
   `CertificatePassword`, `PWD`, `ApiKey`, and `AccessToken` are always
   removed (structured authentication is mandatory; ADR 0009 decision 9). A
   sidecar must never log it.
2. `AuthConfigResponse` reports the accepted `methods`, the `required` family,
   and optional OAuth2 provider metadata. An empty `methods` list means the
   sidecar has no auth configuration; for non-OAuth2 families the host then
   uses its own inference. If OAuth2 is selected, an empty `methods` list or a
   reply without an `OAuth2Provider` message is `IM001`.
3. An explicit family the application selected is never switched. The
   `required` field is consulted only when the application supplied no family
   key; `ANONYMOUS` and `OAUTH2` with provider metadata are satisfiable, and a
   required family with no credential source is `IM001`. The OAuth2 family
   requires both `supports_auth_material` and `supports_auth_config`; a
   material-only sidecar is `IM001` for any OAuth2 family, even with a literal
   `OAuth2AccessToken`.
4. The host sends `ConnectRequest.auth` only when `supports_auth_material` is
   true. When `auth` is present it is authoritative: the sidecar uses it and
   does not parse credential keys from `connection_string`. Structured
   authentication is mandatory: a sidecar without `supports_auth_material` is
   `IM001` before `auth_config` or `connect` for Basic (`UID`/`PWD`), bearer,
   API key, OAuth2, integrated, and certificate; a UID-only or anonymous
   connect carries no secret and may still send the redacted string (the
   sidecar may read `UID` from it). `IntegratedAuth` also requires
   `supports_integrated_auth` and `CertificateAuth` also requires
   `supports_certificate_auth`; a missing bit is `IM001`.

`AuthMaterial` carries exactly one family: anonymous, basic, UID-only, bearer,
API key, OAuth2, integrated, or certificate. The host validates the material
before sending it. A material with no kind, an empty required field, or a
non-`Bearer` OAuth2 token type is `HY000`. A host configuration defect, such as
a missing credential value, `PWD` without `UID`, or a removed credential key,
is `IM001`. A sidecar that rejects otherwise well-formed credentials answers
`28000`. A malformed `auth_config` reply is `HY000`; an authentication
transport failure is `08001` while establishing and `08S01` after a session
exists.

**Certificate material.** `CertificateAuth` carries exactly one source:
`StoreCertificate { store, thumbprint }` or `FileCertificate {
certificate_file, key_file, password }`. The thumbprint is a SHA-1 value of 40
hex digits with ASCII spaces removed; `store` is `CURRENT_USER` (or
`UNSPECIFIED`, treated the same) or `LOCAL_MACHINE`, and the sidecar resolves
it in the `My` store. `certificate_file` and `key_file` are absolute paths on
the sidecar host; `password` is the only secret on the wire and is never
logged. The private key never crosses the wire. The host validates grammar only
and never opens the store or file. The sidecar loads the material and performs
the data-source TLS client handshake: an unloadable or ambiguous store entry,
an unreadable or malformed file, a wrong or missing passphrase, a
certificate/key mismatch, or an insecure DACL is `IM001`; a handshake rejection
is `08001`; a rejected principal after the handshake is `28000`. A malformed
`CertificateAuth` (both or neither source, an unexpected arm, or a relative
path) is `HY000`.

The host carries **bare values**; the sidecar owns how they are applied. The
wire material is `ApiKeyAuth { name, value }`, `BearerAuth { token }`, and
`OAuth2Auth { access_token, ... }`. `ApiKeyAuth.name` is optional: when it is
empty the sidecar uses its configured default name. The sidecar chooses
whether the key is a header or a query parameter; there is no location field.
A sidecar that accepts API keys should document its default name and placement.
The removed `ApiKeyFile`/`ApiKeyEnv`/`ApiKeyLocation`,
`BearerToken`/`BearerTokenFile`/`BearerTokenEnv`, and OAuth2
access/refresh File/Env keys never reach the wire: the host rejects them with
`IM001` before `auth_config` or `connect`.

**OAuth2 provider metadata.** The sidecar is the admin-configured source of
truth for OAuth2 provider and client configuration (owner decision 2026-12-17).
`AuthConfigResponse.oauth2` (`OAuth2Provider`) carries the provider metadata
the host uses; there is no connection-string/DSN override. Setting any
sidecar-owned key (`OAuth2Preset`, `OAuth2Flow`, `OAuth2ClientId`,
`OAuth2ClientAuth`, `OAuth2DiscoveryUrl`, `OAuth2Issuer`,
`OAuth2AuthorizationEndpoint`, `OAuth2TokenEndpoint`,
`OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`, `OAuth2RedirectUri`,
`OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`) is `IM001` by presence,
before inference, `auth_config`, or `connect`. Secrets (`OAuth2ClientSecret`,
literal `OAuth2AccessToken`/`OAuth2RefreshToken`) and `OAuth2Proxy` stay
host-side.

| Field | Meaning |
|---|---|
| `issuer` | OIDC issuer; the host derives `<issuer>/.well-known/openid-configuration` |
| `authorization_endpoint` | authorization-code endpoint |
| `token_endpoint` | token endpoint |
| `default_scope` | full space-delimited scope string; there is no repeated-scopes field |
| `default_client_id` | public client id, never a secret |
| `flows` | accepted OAuth2 flows; every entry must be a known concrete flow (`AUTHORIZATION_CODE`, `CLIENT_CREDENTIALS`, `DEVICE_CODE`), and a non-empty list must contain the effective default flow |
| `discovery_url` | exact OIDC discovery document URL; wins over `issuer` |
| `device_authorization_endpoint` | RFC 8628 device authorization endpoint |
| `token_response_fields` | optional token-response JSON key names (`access_token`, `token_type`, `expires_in`, `refresh_token`, `scope`, each defaulting to the RFC 6749 name) and `expiry_mode` (`relative_seconds` default or `absolute_unix_seconds`) |
| `default_flow` | `OAuth2Flow`; `UNSPECIFIED` defaults to `AUTHORIZATION_CODE`; `OAUTH2_FLOW_DEVICE_CODE = 3` is the device flow |
| `client_auth` | `OAuth2ClientAuth`; `UNSPECIFIED` defaults to `BASIC`; `POST` sends the client credentials in the form body |
| `redirect_uri` | loopback-only for authorization code; empty defaults to `http://127.0.0.1:<ephemeral>/callback`; ignored (not validated) for client_credentials and device_code |
| `http_timeout_ms` | HTTP request timeout; 0 defaults to 30000 |
| `interactive_timeout_ms` | interactive consent/device wait timeout; 0 defaults to 300000 |

Fields 7-14 and the `OAUTH2_FLOW_DEVICE_CODE`/`OAuth2ClientAuth` enum additions
are optional, wire-compatible additions; the host reads them only when the
sidecar advertises `supports_auth_config`, so there is no version bump. The
host validates every provided provider value fail-closed as `IM001`: unknown
`default_flow`/`client_auth` enum values, a default flow not in a non-empty
`flows` list, an unknown or `UNSPECIFIED` `flows` entry, a non-https
`discovery_url` or endpoint, an invalid `redirect_uri` for authorization code,
a missing per-flow setting (client id, secret, or required endpoint/discovery),
and `device_code` with `OAuth2ClientSecret`. A malformed reply enum in
`methods` or `required` is `HY000`. A literal `OAuth2AccessToken` skips
discovery and acquisition but every provided provider value is still validated;
the `device_code` client-secret prohibition still applies.

Discovery uses the provider `discovery_url` when set, else the provider
`issuer`; no discovery runs when the provider endpoints already satisfy the
selected flow. The host fetches a `discovery_url` exactly as supplied, and an
issuer-derived URL otherwise.

`token_response_fields` adapts the host-driven path to an IdP whose token
response renames a standard field or returns an absolute expiry. The map names
JSON keys only: the values still come from the IdP response, and the sidecar
never supplies an access token, refresh token, client secret, or scope value.
A non-empty name is 1 to 128 UTF-8 bytes and contains no control character;
the effective names are distinct, none is `error`, and no effective name may
reuse another slot's reserved RFC 6749 default name (for example
`access_token="refresh_token"` is `IM001`). An invalid name, a reserved
cross-name, or an unknown expiry mode is `IM001` before any token request. A
missing `expires_in` keeps an unknown expiry (`expires_at = 0`) and a missing
`refresh_token` keeps the fresh/interactive fallback.

A sidecar never supplies a client secret, refresh token, or access token. A
non-https `discovery_url` or provider endpoint is `IM001`; a malformed
document, a missing endpoint, or a non-https endpoint in the fetched document
is `HY000`; a network or TLS failure is `08001`; an issuer mismatch is `IM001`.
The host redacts `OAuth2AccessToken`, `OAuth2RefreshToken`, and
`OAuth2ClientSecret` in diagnostics, trace, `Debug`, recorded HTTP bodies, and
the `SQLDriverConnect` output string (`***`).

## Enumeration (ADR 0019)

Database and schema enumeration is an optional setup aid, not an ODBC function
and not on the connect path. The host sends `EnumerateRequest
{ connection_id, scope, max_items }` only when the sidecar advertised
`supports_enumeration`, and only from the setup engine's explicit probe: opening
a dialog, rendering, saving, testing, and connecting send none.

- The probe reuses an open connection and runs on the normal, serialized data
  path. `max_items` bounds the reply (`0` means the host default, 1,024); there
  is no paging, and the 64 MiB envelope cap still applies.
- `EnumerateResponse { supported, success, sql_state, error_message, names,
  truncated }` answers one scope. `supported = false` is a normal per-scope
  refusal (a backend may offer databases but not schemas), not an error;
  `success = false` with a SQLSTATE is a failed attempt.
- `names` are unique and in case-insensitive ascending order; `truncated`
  reports that more names exist beyond `max_items`. The host de-duplicates and
  preserves the sidecar's order.
- A sidecar that never advertises the bit never receives a probe, and a failure
  leaves the dialog, the current values, and the last-good list unchanged. The
  SQLSTATE is informational for the dialog and never becomes a `ConfigDSN`,
  `SQLDriverConnect`, or installer outcome.

The Rust and C# CSV starters omit the bit (their fixture has no databases or
schemas); the Java H2 starter advertises it and answers `SCHEMAS` with the H2
schemas, refusing `DATABASES`.

# 5a. Server-side authorization decision point

Authentication and authorization are separate. The transport authenticates the
channel (TLS mutual auth, bearer token, or both) before dispatch; the server
SDK then offers one authorization decision point before the application session
sees a governed request (ADR 0007 §4a). The host never authorizes, and the wire
protocol does not change.

**Identity.** The policy receives `method` (`bearer_token`, `mutual_tls`, or
both) and the listener's configured `principal` (`--principal`, default
`sidecar`). This is the listener's authenticated client population: a bearer
token is shared and a client CA admits every certificate it signed. Run one
listener per principal when callers need separate decisions; per-certificate
subject identity is not part of v1.

**Context.** The policy receives the operation name (the `driver.proto` entry
name), `connection_id` and `statement_id` when the request carries them, and
for `connect` only the redacted connection string as the data-source context
(ADR 0009 decision 9 removes the secret segments before the wire). It is
passed to the in-process policy, never logged, and its `Debug` renders
`Some("<redacted>")`.

**Governed and exempt.** The policy governs `connect`, `prepare`, `execute`,
`exec_direct`, `fetch`, `get_info`, every catalog request, `describe_param`,
`set_attribute`, `get_attribute`, `refresh_auth`, `set_pos`, `bulk`,
`more_results`, `enumerate`, `get_type_info`, and `end_tran`. Lifecycle, teardown, and control entries are always dispatched
so a deny cannot strand a session: `hello`, `alloc_env`, `free_env`,
`alloc_connect`, `set_env_attr`, `disconnect`, `free_connect`, `free_stmt`,
`free_cursor`, `auth_config`, and `cancel`. With a policy configured, a
request with no body is rejected with gRPC `InvalidArgument`.

**Denial.** A deny answers the request's ordinary reply shape with
`success = false`, `sql_state = "42000"`, and the fixed message `Request denied
by the server authorization policy` (`RefreshAuthResponse` for `refresh_auth`,
without a `status` field). The policy's reason is audit-only and never crosses
the wire. `42000` is the ODBC access-violation state; `28000` stays reserved for
credential rejection because the host treats it as an OAuth2 access-token
rejection. The host forwards `42000` unchanged, so there is no proto field,
capability bit, or host change.

**Audit.** With a policy configured, the server SDK writes one stderr line per
decision (allow and deny) with the language prefix, in this field order:

```text
<prefix> authorization decision=<allow|deny> principal=<name> method=<method> operation=<name> connection_id=<id|-> statement_id=<id|-> reason=<text|->
```

It never contains the bearer token, `authorization` metadata, PEM or key bytes,
the connection string, or any credential. Principal and reason are sanitized
(control characters replaced, length bounded). Without a policy there is no
per-call audit line and every governed request is allowed, preserving the
pre-authorization behavior. Remote audit-log shipping is operator-owned.

The policy is synchronous and in-process, and must be cheap and non-blocking;
an external decision service is out of scope. The SDKs ship no policy language,
role model, or configuration file.

# 5b. SQL text on the wire: normalized ANSI or raw opt-out

By default the host normalizes SQL text before the wire (ADR 0022). Every
SQL-bearing host entrypoint applies the connection's dialect profile before it
builds the request, so `ExecDirectRequest.query` and `PrepareRequest.query`
carry the host-normalized text, and `SQLNativeSql`/`SQLNativeSqlW` return the
same text host-locally with no round trip. The target is strict
ANSI/non-ODBC; text the normalizer does not recognize passes through unchanged.

A sidecar that owns dialect handling can opt out with
`HelloResponse.supports_raw_sql = 17` (proto3 default false = normalized; no
`HelloRequest` mirror and no `PROTOCOL_VERSION` bump). When the bit is true the
host forwards the application's raw SQL text and the profile's rewrites and
translator are skipped, but the strict encoding validation still runs: invalid
`CP_ACP` bytes in an ANSI entrypoint and a lone surrogate in a wide wire
entrypoint are still `SQL_ERROR`/`22018` with no request. `SQLNativeSql`/
`SQLNativeSqlW` return the raw text in that mode; `SQLNativeSqlW` still
preserves lone surrogates.

The protocol version stays 1. `HelloResponse` field 12 formerly carried
`supports_normalized_sql`; it is removed and reserved, so a sidecar must neither
read nor advertise it.

## Dialect profiles and `SqlDialect`

The `SqlDialect` key selects the connection's input profile. The driver key
`SqlDialect` (absent, empty, or whitespace-only = `tsql`) is validated at
configuration load; a connection-string or DSN `SqlDialect` value (ASCII
case-insensitive key, explicit wins over the DSN) overrides it per connection.
Values are `tsql`, `postgres`, and `ansi` (trimmed, ASCII case-insensitive).
An unknown non-empty value at either place is `SQL_ERROR`/`IM001` with no
`connect` request.

| Profile | Rewrites | Translator | Bracketed identifiers |
|---|---|---|---|
| `tsql` (default) | T-SQL rewrites plus the shared ODBC escape rewrite below | none | preserved (`[...]`) |
| `ansi` | shared ODBC escape rewrite plus ANSI scalar mappings below; no T-SQL rewrites | none | not preserved (ordinary text) |
| `postgres` | none (stage 1 pass-through) | none | not preserved |

`tsql` applies the T-SQL rewrites (`TOP`, bracket identifiers, `COUNT_BIG`)
plus the ODBC escape rewrite. `ansi` applies only the shared ODBC escape
rewrite: ODBC escapes and Appendix E scalar functions map to their ANSI forms,
`{call}`, `{? = call}`, `{escape}`, `{guid}`, unknown functions, and malformed
escapes pass through unchanged, and there are no T-SQL rewrites (`[col]`,
`TOP`, and `COUNT_BIG` stay literal). `postgres` stays stage-1 pass-through in
this task (empty rewrite list, brackets not preserved); the PostgreSQL rewrites
are a later stage. Under a profile that does not preserve bracketed
identifiers, `[` is ordinary text, so `SQLNumParams` counts a `?` after it as a
marker.

`SQLNumParams` uses the same preserved-construct rules as the connection's
profile: literals, double-quoted identifiers, comments, and — only when the
profile preserves bracketed identifiers and the `bracket_starts_identifier`
predicate holds — bracketed identifiers are skipped. Under `tsql`,
`select [?] from t` reports 0; under `ansi`/`postgres`, brackets are ordinary
text, so `select [?] from t`, `select ARRAY[?] from t`, `select [a]]?]`, and
`select [abc ?` each report one marker. Markers inside string literals, quoted
identifiers, and comments are not counted, while markers inside ODBC escapes
are counted (the counter is escape-unaware): `select {fn UCASE(?)} from t`,
`select {fn CONVERT(?, SQL_INTEGER)} from t`, and `select {call myproc(?)}`
each report 1, and `select {? = call myproc(?)}` reports 2. The count matches
`SQLPrepare`'s prepared parameter count.

## What the host normalizes

Every SQL-bearing host entrypoint applies the connection's profile before
building a request: `SQLExecDirect`/`SQLExecDirectW`,
`SQLPrepare`/`SQLPrepareW`, `SQLNativeSql`/`SQLNativeSqlW`, and any future path
that forwards SQL text.

The `tsql` normalizer is conservative, not a translator or validator:

- It rewrites only the constructs in the tables below. Anything it does not
  recognize passes through unchanged, byte for byte; it never rejects or
  short-circuits a statement because the text does not parse.
- It is idempotent: normalized ANSI in produces identical text out.
- String literals, double-quoted and bracketed identifiers, and `--` / `/* */`
  comments are preserved lexically, and `?` parameter markers stay in place and
  in order.
- It does no type analysis and no semantic rewriting. Where a rewrite would
  need type information, the text is left alone.
- Bracket-identifier escaping is decoded and re-encoded, not copied: `]]`
  inside `[...]` denotes a literal `]`, written as `""` inside the ANSI
  double-quoted identifier, and an embedded `"` in an already double-quoted
  identifier is doubled.
- The ANSI entrypoints decode `CP_ACP` once with `MB_ERR_INVALID_CHARS`. An
  invalid byte sequence is `SQL_ERROR`/`22018` with no request (a host
  decision; the reference is silent on statement-text encoding).
  `SQLExecDirect` and `SQLPrepare` normalize the decoded `String` and send it
  directly; `SQLNativeSql` re-encodes `CP_ACP` for its output buffer.
- The wide wire entrypoints (`SQLExecDirectW`, `SQLPrepareW`) normalize the
  UTF-16 code-unit sequence and convert with `String::from_utf16`; a lone
  surrogate is `SQL_ERROR`/`22018` with no request. `SQLNativeSqlW` stays
  host-local and preserves lone surrogates; it never round-trips through a
  Rust `String`.
- Recursive rewrites are capped at `MAX_ESCAPE_DEPTH` (64). The outermost 64
  nested rewrites apply; the 65th and deeper pass through verbatim (the whole
  original span, no inner normalization). One O(n) brace/paren match table
  makes `escape_span` and `find_matching_paren` O(1); `map_escape` does not
  rescan the escape content; an unterminated `COUNT_BIG(` passes through
  unchanged without scanning past the `(`.

Rewrites:

| Input | Output | Notes |
|---|---|---|
| `SELECT TOP n ...`, `SELECT TOP (n) ...` | `... FETCH FIRST n ROWS ONLY` | Only a plain `TOP` whose operand is an integer literal in the outermost `SELECT`. Appended to that query; the host never invents an `ORDER BY`. Disqualified by a top-level `OFFSET`, `FETCH`, `LIMIT`, or a second top-level `TOP` (conservative case-insensitive word match), in addition to `;`, set operators, `OPTION`, `FOR`, and a trailing line comment. |
| `[identifier]` | `"identifier"` | ANSI delimited identifier; see the escaping rules above. A `[` starts a bracketed identifier only when the immediately preceding code unit is start-of-input, whitespace, or one of `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript and passes through unchanged. |
| `COUNT_BIG(<arg>)` | `CAST(COUNT(<arg>) AS BIGINT)` | T-SQL-only aggregate; `COUNT_BIG` returns `bigint`, so the cast preserves the value and type. Name matched case-insensitively with optional whitespace before `(`; `<arg>` is trimmed and normalized recursively. A schema-qualified name, an `OVER (...)` window, an empty argument list, or an unterminated argument passes through unchanged; comments count as whitespace in the qualification and `OVER` checks, but not before `(`. An unterminated `COUNT_BIG(` passes through unchanged without scanning past the `(`. |
| `{ fn CONVERT(expr, sql_type) }` | `CAST(expr AS <ANSI type>)` | Explicit type map below. |
| `{ fn name(args) }` (any other function) | `name(args)` | Braces and the `fn` keyword dropped; name and arguments unchanged. |
| `{ d 'yyyy-mm-dd' }` | `DATE 'yyyy-mm-dd'` | |
| `{ t 'hh:mm:ss[.f...]' }` | `TIME 'hh:mm:ss[.f...]'` | |
| `{ ts 'yyyy-mm-dd hh:mm:ss[.f...]' }` | `TIMESTAMP 'yyyy-mm-dd hh:mm:ss[.f...]'` | |
| `{ oj <joined-table> }` | `<joined-table>` | Braces unwrapped; the join syntax is already ANSI. |
| `{ interval '...' <qualifier> }` | `INTERVAL '...' <qualifier>` | The braced form is the ODBC interval escape; the unbraced interval literal is ANSI. |
| `catalog.schema.table` | Unchanged | Already ANSI. |

Recursive rewrites (`COUNT_BIG`, `{interval}`, `{oj}`, generic `{fn}`, and
`{fn CONVERT}`) are capped at `MAX_ESCAPE_DEPTH` (64). The outermost 64 nested
rewrites apply; the 65th and deeper pass through verbatim (the whole original
span, no inner normalization). The normalizer builds one O(n) brace/paren match
table per statement, so `escape_span` and `find_matching_paren` are O(1) and
`map_escape` does not rescan the escape content.

`{fn CONVERT}` uses this type map, matched case-insensitively:

| ODBC `sql_type` | ANSI target type |
|---|---|
| `SQL_CHAR` / `SQL_VARCHAR` / `SQL_LONGVARCHAR` | `CHAR` / `VARCHAR` / `CLOB` |
| `SQL_WCHAR` / `SQL_WVARCHAR` / `SQL_WLONGVARCHAR` | `NCHAR` / `NVARCHAR` / `NCLOB` |
| `SQL_DECIMAL` / `SQL_NUMERIC` | `DECIMAL` / `NUMERIC` |
| `SQL_SMALLINT` / `SQL_INTEGER` / `SQL_BIGINT` | `SMALLINT` / `INTEGER` / `BIGINT` |
| `SQL_REAL` / `SQL_FLOAT` / `SQL_DOUBLE` | `REAL` / `DOUBLE PRECISION` / `DOUBLE PRECISION` |
| `SQL_BIT` | `BOOLEAN` |
| `SQL_BINARY` / `SQL_VARBINARY` / `SQL_LONGVARBINARY` | `BINARY` / `VARBINARY` / `BLOB` |
| `SQL_DATE` / `SQL_TIME` / `SQL_TIMESTAMP` | `DATE` / `TIME` / `TIMESTAMP` |

A `sql_type` outside this map leaves the whole `{fn CONVERT(...)}` text
unchanged.

Passed through unchanged and owned by the sidecar: `{call ...}`,
`{escape 'c'}`, and `{guid '...'}`. Translating `{call}` needs the database's
procedure-call syntax, and translating `{escape}` means rewriting the
associated `LIKE` predicate into an `ESCAPE` clause; the conservative
normalizer does neither. `{guid '...'}` is supported only when the data source
supports the GUID type.

Forwarded unchanged: `+` for string concatenation (it is also numeric addition
and needs types); vendor functions other than the mapped `COUNT_BIG`,
`NVARCHAR` literals, and `OPTION (...)` clauses; and any construct the
normalizer does not recognize. This includes the
T-SQL-only constructs a former interim rule rejected: a statement-initial `SET`
with a T-SQL session directive, a standalone `GO` line, an unquoted `#`/`##`
temp-table identifier, a `0x` binary literal, the bare `uniqueidentifier` type,
a `TOP` clause other than the mapped plain outermost `SELECT TOP n` /
`TOP (n)`, and `ISNULL(...)` / `GETDATE()` calls. The sidecar owns executing or
rejecting them.

A sidecar that cannot execute a construct that passed through answers `HYC00`
(unsupported) or `HY000` with a diagnostic. Normalized mode is not a promise
that the text is valid ANSI; the host is not a validator.

### ANSI/ODBC profile (`SqlDialect=ansi`)

The `ansi` profile uses the shared ODBC escape rewrite with brackets as
ordinary text and no T-SQL rewrites. `[col]`, `[a]]b]`, `ARRAY[1,2]`, `TOP n`,
and `COUNT_BIG(...)` stay literal, while an escape inside brackets rewrites
(`SELECT [{fn UCASE(x)}] FROM [t]` becomes `SELECT [UPPER(x)] FROM [t]`).

Escape rewrites:

| Escape | ANSI form |
|---|---|
| `{d 'yyyy-mm-dd'}` | `DATE 'yyyy-mm-dd'` |
| `{t 'hh:mm:ss'}` | `TIME 'hh:mm:ss'` |
| `{ts 'yyyy-mm-dd hh:mm:ss[.f...]'}` | `TIMESTAMP 'yyyy-mm-dd hh:mm:ss[.f...]'` |
| `{oj outer-join}` | `outer-join` with nested escapes normalized |
| `{interval 'value' qualifier}` | `INTERVAL 'value' qualifier` with the body normalized |
| `{fn scalar-function}` | ANSI scalar form per the tables below |

A signed interval (`{interval -'1' DAY}`) is malformed and passes through.

ANSI scalar function renames (ASCII case-insensitive; emitted in canonical
uppercase, whitespace between the name and `(` dropped, argument text preserved
except nested escapes normalized):

| ODBC name | ANSI form |
|---|---|
| `LCASE(expr)` | `LOWER(expr)` |
| `UCASE(expr)` | `UPPER(expr)` |
| `LOG(expr)` | `LN(expr)` |
| `CURDATE()` | `CURRENT_DATE` |
| `CURTIME()` | `CURRENT_TIME` |
| `NOW()` | `CURRENT_TIMESTAMP` |
| `IFNULL(a, b)` | `COALESCE(a, b)` |

Niladic rule: for `CURRENT_DATE`, `CURRENT_TIME`, `CURRENT_TIMESTAMP`, and
`USER`, an empty or whitespace-only argument list emits the bare keyword
(`{fn CURDATE()}` -> `CURRENT_DATE`, `{fn USER( )}` -> `USER`); a non-empty
argument list is preserved (`{fn CURRENT_TIME(3)}` -> `CURRENT_TIME(3)`,
`{fn CURRENT_TIMESTAMP(6)}` -> `CURRENT_TIMESTAMP(6)`).

Identity ANSI names (braces and `fn` removed, canonical uppercase, arguments
preserved with nested escapes normalized): `BIT_LENGTH`, `CHAR_LENGTH`,
`CHARACTER_LENGTH`, `OCTET_LENGTH`, `POSITION`, `SUBSTRING`, `ABS`, `ACOS`,
`ASIN`, `ATAN`, `ATAN2`, `CEILING`, `COS`, `COT`, `DEGREES`, `EXP`, `FLOOR`,
`LOG10`, `MOD`, `PI`, `POWER`, `RADIANS`, `ROUND`, `SIGN`, `SIN`, `SQRT`,
`TAN`, `CURRENT_DATE`, `CURRENT_TIME`, `CURRENT_TIMESTAMP`, `EXTRACT`, `USER`,
and `CAST`.

`{fn CONVERT(value, sql_type)}` maps to `CAST(value AS <ANSI type>)` using the
same 21-entry map as the T-SQL profile above (type matched case-insensitively;
both arguments trimmed; `value` normalized recursively). `SQL_TINYINT`,
`SQL_GUID`, `SQL_INTERVAL_*`, unknown types, wrong arity, and empty arguments
leave the whole escape unchanged.

Recognized Appendix E functions with no same-shape ANSI equivalent pass through
unchanged (whole span, original name case and whitespace, nested escapes not
normalized): `ASCII`, `CHAR`, `CONCAT`, `DIFFERENCE`, `INSERT`, `LEFT`,
`LENGTH`, `LOCATE`, `LTRIM`, `REPEAT`, `REPLACE`, `RIGHT`, `RTRIM`, `SOUNDEX`,
`SPACE`, `RAND`, `TRUNCATE`, `DAYNAME`, `DAYOFMONTH`, `DAYOFWEEK`, `DAYOFYEAR`,
`HOUR`, `MINUTE`, `MONTH`, `MONTHNAME`, `QUARTER`, `SECOND`, `TIMESTAMPADD`,
`TIMESTAMPDIFF`, `WEEK`, `YEAR`, and `DATABASE`. Per-function rationale:

| Function | Pass-through rationale |
| --- | --- |
| `ASCII(expr)` | No ANSI/ODBC scalar name of the same shape; driver-defined Appendix E string function. |
| `CHAR(code)` | No ANSI/ODBC scalar name of the same shape. |
| `CONCAT(a, b)` | ANSI SQL uses the `||` operator, not a same-shape function. |
| `DIFFERENCE(a, b)` | Soundex-specific; no ANSI SQL equivalent. |
| `INSERT(s, start, len, t)` | ANSI has `OVERLAY`, different name and argument semantics. |
| `LEFT(s, n)` | No ANSI/ODBC same-shape scalar name; driver-defined. |
| `LENGTH(s)` | ANSI uses `CHAR_LENGTH`/`OCTET_LENGTH`; no ANSI `LENGTH` scalar. |
| `LOCATE(a, b, start)` | ANSI uses `POSITION`, with different argument order and optional start. |
| `LTRIM(s)` | ANSI SQL `TRIM(LEADING FROM s)` has a different shape. |
| `REPEAT(s, n)` | No ANSI SQL same-shape function; driver-defined. |
| `REPLACE(a, b, c)` | No ANSI/ODBC same-shape scalar name; driver-defined. |
| `RIGHT(s, n)` | No ANSI/ODBC same-shape scalar name; driver-defined. |
| `RTRIM(s)` | ANSI SQL `TRIM(TRAILING FROM s)` has a different shape. |
| `SOUNDEX(s)` | Soundex-specific; no ANSI SQL equivalent. |
| `SPACE(n)` | No ANSI SQL same-shape function; driver-defined. |
| `RAND([n])` | Random-value semantics are driver-defined; no ANSI SQL equivalent. |
| `TRUNCATE(x, n)` | No ANSI SQL same-shape scalar name; driver-defined. |
| `DAYNAME(d)` | Locale-specific name; no ANSI SQL equivalent. |
| `DAYOFMONTH(d)` | ANSI uses `EXTRACT(DAY FROM d)`; different shape. |
| `DAYOFWEEK(d)` | No ANSI SQL equivalent; driver-defined week start. |
| `DAYOFYEAR(d)` | No ANSI SQL equivalent. |
| `HOUR(t)` | ANSI uses `EXTRACT(HOUR FROM t)`; different shape. |
| `MINUTE(t)` | ANSI uses `EXTRACT(MINUTE FROM t)`; different shape. |
| `MONTH(d)` | ANSI uses `EXTRACT(MONTH FROM d)`; different shape. |
| `MONTHNAME(d)` | Locale-specific name; no ANSI SQL equivalent. |
| `QUARTER(d)` | No ANSI SQL equivalent. |
| `SECOND(t)` | ANSI uses `EXTRACT(SECOND FROM t)`; different shape. |
| `TIMESTAMPADD(i, n, ts)` | ODBC interval extension; no ANSI SQL same-shape function. |
| `TIMESTAMPDIFF(i, a, b)` | ODBC interval extension; no ANSI SQL same-shape function. |
| `WEEK(d)` | Driver-defined week rules; no ANSI SQL equivalent. |
| `YEAR(d)` | ANSI uses `EXTRACT(YEAR FROM d)`; different shape. |
| `DATABASE()` | Driver-defined system function; no ANSI SQL equivalent. |

`{call ...}`,
`{? = call ...}`, `{escape 'c'}`, `{guid '...'}`, unknown escapes
(`{foo ...}`), and malformed escapes (unterminated `{...}`, missing or
malformed arguments, trailing text before `}`, empty or non-word function
names, unterminated string literals) also pass through unchanged, including
nested escapes in the span. An unknown function inside a known outer function
leaves the inner span verbatim: `{fn UCASE({fn GETDATE()})}` ->
`UPPER({fn GETDATE()})`.

Nested escapes and scalar functions recurse under the same
`MAX_ESCAPE_DEPTH` (64) cap; the 65th and deeper nested escape is emitted
verbatim. Raw mode (`supports_raw_sql`) skips the profile entirely and returns
the input unchanged (with strict encoding validation still enforced).

## Exact-text consumers must be rekeyed

A sidecar that matches query text exactly—a query catalog, a dispatched case, a
golden fixture—must key on the normalized text the host puts on the wire, not
on the application's original T-SQL, and no lookup falls back to the raw text.
The consumers rekeyed together are the mock's `REPLAY_CASES` and `GOLDEN_CASES`,
the DirectQuery case fragments (the mock's embedded `direct-query-cases.json`),
all three sample catalogs, and this guide. The capture itself is unchanged.

# 6. The request and response contract for every operation

The `oneof body` field selects the operation. An absent body is a protocol
error. Every operation below is sent by the current host.

| Operation | Request message | Reply message | Owner and notes |
|---|---|---|---|
| `hello` | `HelloRequest` | `HelloResponse` | Environment; request id 0, fixed 30 s deadline; `supports_get_info_advertisement` gates `HelloResponse.get_info_values` (§5) |
| `alloc_env` | `AllocEnvRequest` | `OperationResponse` | Environment; request id 1, fixed 30 s deadline |
| `free_env` | `FreeEnvRequest` | `OperationResponse` | Environment; the reply closes the session |
| `set_env_attr` | `SetEnvAttrRequest` | `OperationResponse` | Environment; `SQL_ATTR_ODBC_VERSION` |
| `alloc_connect` | `AllocConnectRequest` | `OperationResponse` | Environment; reply sets nonzero `connection_id` |
| `auth_config` | `AuthConfigRequest` | `AuthConfigResponse` | Connection; after alloc, before connect |
| `refresh_auth` | `RefreshAuthRequest` | `RefreshAuthResponse` | Connection; mid-session refresh (request id 37, response id 15), sent only when both peers advertised `supports_auth_refresh` |
| `connect` | `ConnectRequest` | `OperationResponse` | Connection; optional authoritative `auth` |
| `disconnect` | `DisconnectRequest` | `OperationResponse` | Connection; the session stays open |
| `free_connect` | `FreeConnectRequest` | `OperationResponse` | Connection; release the connection object |
| `end_tran` | `EndTranRequest` | `OperationResponse` | Connection; `connection_id` and `operation` (`END_TRAN_OPERATION_COMMIT`/`ROLLBACK`); sent only when the sidecar's `SQL_TXN_CAPABLE` is 1–4 and the host autocommit mirror is not `On` (ADR 0036) |
| `get_info` | `GetInfoRequest` | `GetInfoResponse` | Connection; text or numeric `oneof` value; InfoType 46 (`SQL_TXN_CAPABLE`) is sent only when the sidecar advertised `supports_txn_capable` (§5), and InfoType 47 (`SQL_USER_NAME`) only when it advertised `supports_user_name` (§5) |
| `prepare` | `PrepareRequest` | `OperationResponse` | Statement; result metadata, no rows |
| `execute` | `ExecuteRequest` | `OperationResponse` | Statement; result and first bounded page |
| `exec_direct` | `ExecDirectRequest` | `OperationResponse` | Statement; result and first bounded page |
| `fetch` | `FetchRequest` | `OperationResponse` | Statement; next page, or an absolute page |
| `free_cursor` | `FreeCursorRequest` | `OperationResponse` | Statement; release the cursor, active-statement slot, pending page, and static snapshot but keep the prepared text and attributes; idempotent |
| `free_stmt` | `FreeStmtRequest` | `OperationResponse` | Statement; notification-only, release the server-side cursor and statement state |
| `describe_param` | `DescribeParamRequest` | `DescribeParamResponse` | Statement; one 1-based parameter |
| `get_tables` | `GetTablesRequest` | `OperationResponse` | Statement; catalog result and first page |
| `get_columns` | `GetColumnsRequest` | `OperationResponse` | Statement; catalog result and first page |
| `get_primary_keys` | `GetPrimaryKeysRequest` | `OperationResponse` | Statement; `table` is required |
| `get_foreign_keys` | `GetForeignKeysRequest` | `OperationResponse` | Statement; at least one table is set |
| `get_statistics` | `GetStatisticsRequest` | `OperationResponse` | Statement; `table` is required |
| `get_procedures` | `GetProceduresRequest` | `OperationResponse` | Statement; catalog result and first page |
| `get_procedure_columns` | `GetProcedureColumnsRequest` | `OperationResponse` | Statement; catalog result and first page |
| `get_table_privileges` | `GetTablePrivilegesRequest` | `OperationResponse` | Statement; catalog result and first page |
| `get_column_privileges` | `GetColumnPrivilegesRequest` | `OperationResponse` | Statement; catalog result and first page |
| `get_special_columns` | `GetSpecialColumnsRequest` | `OperationResponse` | Statement; identifier, scope, nullability |
| `get_type_info` | `GetTypeInfoRequest` | `OperationResponse` | Statement; sent only when the sidecar advertised `supports_type_info`; type catalog and first page |
| `set_pos` | `SetPosRequest` | `OperationResponse` | Statement; sent only when the sidecar advertised `supports_set_pos`; `SQL_POSITION` never crosses the wire |
| `bulk` | `BulkRequest` | `OperationResponse` | Statement; sent only when the sidecar advertised `supports_bulk_operations` (field 25) with `supports_static_cursor`; writes additionally need `supports_set_pos` (ADR 0040). Carries `operation` (`BULK_OPERATION_ADD`/`UPDATE_BY_BOOKMARK`/`DELETE_BY_BOOKMARK`/`FETCH_BY_BOOKMARK`/`REFRESH_ROWS`/`UPDATE_ROWS`/`DELETE_ROWS`) and `rows` (`BulkRow { bookmark, row_number, values }`); the reply carries per-row `bulk_rows` |
| `enumerate` | `EnumerateRequest` | `EnumerateResponse` | Connection; setup-only probe, sent only when the sidecar advertised `supports_enumeration` (§5) |
| `cancel` | `CancelRequest` | `CancelResponse` | Targets an in-flight `request_id`; no handle |

The handshake and the notification-only lifecycle frames (`hello`,
`free_stmt`, `disconnect`, `free_connect`, `free_env`) are not data requests.
The server admits them while a data call is in flight; its handler mutex
serializes them after that call returns. A data request sent while an abandoned
handler still runs is `HY010` until the handler really returns.

Field-level definitions:

- envelope and control messages:
  https://github.com/flex-connect/flex-odbc/blob/main/proto/driver.proto
- environment:
  https://github.com/flex-connect/flex-odbc/blob/main/proto/env.proto
- connection, `get_info`, and the catalog request filters:
  https://github.com/flex-connect/flex-odbc/blob/main/proto/connection.proto
  and
  https://github.com/flex-connect/flex-odbc/blob/main/proto/statement.proto
- result metadata:
  https://github.com/flex-connect/flex-odbc/blob/main/proto/result.proto
- pages and rows:
  https://github.com/flex-connect/flex-odbc/blob/main/proto/page.proto
  and
  https://github.com/flex-connect/flex-odbc/blob/main/proto/row.proto
- data-source authentication:
  https://github.com/flex-connect/flex-odbc/blob/main/proto/auth.proto

`HelloRequest`/`HelloResponse` carry the version negotiation (`min_version`/
`max_version` and `version`), the capability bits in §5, the
`unimplemented_functions` list, and the `supports_get_info_advertisement` /
`get_info_values` pair described in §5.

Presence carries meaning in the catalog requests. A proto3 `optional` filter
field that is unset is the application's null pointer (unconstrained); a set
field is the application's text, including a valid zero-length string for a
name with no characters. The backend owns the literal-versus-pattern
semantics, and each message in `statement.proto` states which is which. For
example, `CatalogName` is a search pattern only for `SQLTables` (under
`SQL_OV_ODBC3`; literal under `SQL_OV_ODBC2`, which the host forwards through
`set_env_attr`) and a literal value for every other catalog function;
`SQLTables` and `SQLColumns` treat schema and table (and column) filters as
search patterns; `SQLPrimaryKeys`, `SQLForeignKeys`, `SQLStatistics`, and
`SQLSpecialColumns` treat every name as a literal; and the procedure and
privilege requests mix literal and pattern fields as their comments describe.

`SQL_ATTR_METADATA_ID` (10014) is forwarded raw at statement and connection
scope like every other attribute (ADR 0012). The sidecar owns its policy:
store `SQL_FALSE` (0) or `SQL_TRUE` (1), reject any other value with `HY024`,
and keep the connection value across connect/disconnect until `free_connect`;
a statement get reports the effective value (`statement setting ?? connection
setting ?? SQL_FALSE`) and a connection get reports the stored connection
value. Every catalog request resolves that effective value: under `SQL_FALSE`
the per-request literal and pattern rules above apply, while under `SQL_TRUE`
every identifier argument follows identifier matching (nondelimited text drops
trailing spaces and folds case-insensitively; a `"`-delimited string matches
literally between the delimiters, case-sensitively; `%`/`_` are literal; an
empty identifier denotes an absent catalog or schema), a null identifier is
`HY009` (including `CatalogName`), `TableType` stays a value list, and the
`SQL_ALL_CATALOGS`/schema enumeration special cases apply only under
`SQL_FALSE`. Required table names are `HY009` under both modes, and under
`SQL_TRUE` `SQLForeignKeys` requires all six names (no single-null table mode
selector).

`ExecuteRequest` and `ExecDirectRequest` carry `repeated Parameter`. Each
`Parameter` has a 1-based `number`, the application's `sql_type`, and a typed
`Cell` whose variant must belong to that SQL type family. The host snapshots
the APD at execution and omits unbound numbers. A sidecar that counts markers
may reject a count mismatch with `07002`. `max_rows` is the page size; the host
sends the effective rowset size (at least `PAGE_SIZE`, 500), and `0` asks the
sidecar for its default. `max_bytes` is the page's encoded-size budget (4 MiB
from the host, `0` = no limit). Every page-carrying request (execute,
exec_direct, fetch, more_results, the catalog requests, and `get_type_info`)
carries both. When
the sidecar advertised `supports_static_cursor`, execute requests may also
carry `static_cursor` and a nonzero `row_limit` (from `SQL_ATTR_MAX_ROWS`).

**Parameter arrays (ADR 0029).** When the statement's parameter-set size is
above one, at least one parameter is bound, and the sidecar advertised
`supports_parameter_arrays`, each `Parameter` in
`ExecuteRequest.parameters`/`ExecDirectRequest.parameters` carries
`repeated Cell values = 5` instead of `value = 3`: one cell per proceeded set in
ascending original set order (sets the application marked `SQL_PARAM_IGNORE` or
a row-status ignore value are omitted host-side and mapped back from the dense
reply). A request carries either `value` or `values` for a parameter number,
never both; an empty `values` list is forbidden. The sidecar checks the number
of parameter numbers (records with `value` or `values`) against the `?` marker
count before executing any set; a mismatch is `07002` with no `parameter_rows`
(the count is per parameter number, not per set). The sidecar rejects with
`HY000` before executing any set when a `Parameter` carries both `value` and
`values`, `values` is present without the host's request bit, `values` lists
have differing lengths across parameter numbers, `values` is present on an
output-only parameter, a `values` list is empty, or the request's total
parameter bytes exceed the message bound (the host rejects the last before
enqueue). The sidecar executes the sets in ascending order and stops at the
first error set by default; a backend that can continue may do so. The reply's
`OperationResponse.parameter_rows` carries one `ParameterRowResult` per executed
set, dense, in the order the sets were sent; the top-level `OperationResponse`
carries the overall outcome and the first set's
`result`/`page`/`affected_rows`/`output_parameters`. Per-set result sets and row
counts ride the existing batch queue (`more_results`): one queued item per set
after the first (a result set, a row count, or an error), capped at 65,535 sets;
a larger request is `HY000`. The sidecar caps each
`ParameterRowResult.diagnostics` at 16 records and checks the encoded reply size
before executing each set; it stops before the set whose record would exceed
`MAX_MESSAGE_SIZE`, returning a partial array with the top-level `HY000` and the
sets processed so far. The mock's test hooks are
`MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS` (withholds the response bit),
`MOCK_SIDECAR_PARAMETER_ARRAY_MALFORMED_REPLY` (`non-array`, `row-zero`,
`row-out-of-range`, `row-duplicate`, `status-invalid`, `list-too-long`,
`short-success`), and `MOCK_SIDECAR_PARAMETER_ARRAY_REPLY_LIMIT=<n>` (reports
the first n sets and returns the top-level `HY000` partial array).

# 7. Result, Page, Cell, and the type families

A result set is split into metadata and bounded pages so the host can pull
rows without resending descriptors.

- `OperationResponse.result` is a `Result` whose `columns` carry `name`,
  `type_code` (an ODBC SQL type), `column_size`, `decimal_digits`, `nullable`,
  and an optional `nullability`. `nullability` is the raw ODBC value
  (`SQL_NO_NULLS` 0, `SQL_NULLABLE` 1, or `SQL_NULLABLE_UNKNOWN` 2): when it is
  absent the host derives 0/1 from `nullable`, and a present value outside the
  three is a malformed reply. A sidecar that sets it keeps `nullable` true only
  for `SQL_NULLABLE`, so a host that predates the field never reports a
  nullable column as not nullable. Send the result once, with the prepare,
  execute, or catalog reply.
- `Column.detail` is an optional `ColumnDetail` carrying per-column descriptor
  detail as proto3 `optional` fields: `type_name`, `local_type_name`,
  `base_catalog_name`, `base_schema_name`, `base_table_name`,
  `base_column_name`, `updatable`, `searchable`, `case_sensitive`,
  `auto_unique_value`, `fixed_prec_scale`, `unsigned`, and `num_prec_radix`.
  The field is additive with no `PROTOCOL_VERSION` bump: an old sidecar omits
  `detail` and an old host ignores field 7. An absent `detail` or an absent
  field uses the host fallback; a present empty string is a value, not
  absence. A supplied value is stored verbatim (no cross-validation against
  `type_code`). `base_table_name` supplies both `SQL_DESC_TABLE_NAME` and
  `SQL_DESC_BASE_TABLE_NAME`; `local_type_name` falls back to the supplied
  `type_name`, then `type_name(type_code)`. The host fallbacks when a field is
  absent are:

  | Descriptor field | Fallback |
  |---|---|
  | `SQL_DESC_TYPE_NAME` | `type_name(type_code)`: `char`, `varchar`, `nchar`, `nvarchar`, `numeric`, `decimal`, `int`, `smallint`, `tinyint`, `bigint`, `float`, `real`, `double`, `bit`, `date`, `time`, `datetime` (timestamps), `binary`, `varbinary`; otherwise `""` (including `SQL_GUID`) |
  | `SQL_DESC_LOCAL_TYPE_NAME` | supplied `local_type_name`, else supplied `type_name`, else `type_name(type_code)` |
  | `SQL_DESC_CATALOG_NAME`, `SQL_DESC_SCHEMA_NAME`, `SQL_DESC_TABLE_NAME`, `SQL_DESC_BASE_TABLE_NAME`, `SQL_DESC_BASE_COLUMN_NAME` | `""` |
  | `SQL_DESC_UPDATABLE` | `2` (`SQL_ATTR_READWRITE_UNKNOWN`) |
  | `SQL_DESC_SEARCHABLE` | `3` for the character family, else `2` |
  | `SQL_DESC_CASE_SENSITIVE`, `SQL_DESC_AUTO_UNIQUE_VALUE`, `SQL_DESC_FIXED_PREC_SCALE` | `0` |
  | `SQL_DESC_UNSIGNED` | `0` for exact or approximate numeric, else `1` (including `SQL_BIT`) |
  | `SQL_DESC_NUM_PREC_RADIX` | `2` for approximate numeric, `10` for exact numeric or `SQL_BIT`, else `0` |

  Malformed present values are `updatable` outside `{0,1,2}`, `searchable`
  outside `{0,1,2,3}`, and `num_prec_radix` outside `{0,2,10}` (including
  negative); strings and booleans have no malformed case. A malformed detail
  value in any column rejects the whole result through the materialize gate:
  the operation returns `SQL_ERROR`/`HY000` ("The sidecar returned an invalid
  column detail"), no result or cursor is installed, and no partial fallback is
  applied. `SQLDescribeCol`/`W` and `SQLGetDescRec`/`W` do not expose detail
  fields; `SQLColAttribute`/`W` and `SQLGetDescField`/`W` do. The mock
  sidecar's default replies omit `detail`.
- `OperationResponse.page` is a `Page` with `rows`, `has_more`, `first_row`,
  and `row_count`. `first_row` is the 1-based row number of `rows[0]` and
  `row_count` is the total snapshot size. A forward-only cursor ignores both;
  catalog replies always report them because catalog requests carry no
  cursor-type flag. A static snapshot uses them with the request's `start_row`.
- `Page.rows` holds `Row` messages with one `Cell` per result column. The cell
  count must match the column count; the host rejects a short row with
  `HY000`. `Row.bookmark` is the row's 1-based absolute position in a static
  snapshot when the sidecar advertises `supports_bookmarks`; it is 0 for a
  forward-only or catalog row.
- `Cell.null` is explicit. A NULL cell carries no value. A non-NULL cell
  carries exactly one typed `Value`.

The host drives paging. It sends `max_rows` and `max_bytes` and requests the
next page only when the current page reports `has_more`. `max_rows` is
`clamp(max(SQL_ATTR_ROW_ARRAY_SIZE, PAGE_SIZE), 1, 10_000)` (`PAGE_SIZE` is
500) and `max_bytes` is the host's 4 MiB page budget; `max_bytes = 0` means no
byte limit. A sidecar stops at whichever bound comes first: the row count or
the encoded `Page` length (the `prost` `encoded_len` of the `Page` message).
It always includes at least one row when the result has one, so a row larger
than `max_bytes` alone becomes a one-row page, and it sets `has_more` when rows
remain. A sidecar may return fewer rows than `max_rows` before the end, but an
incorrect `has_more` either truncates the result or causes an unnecessary
call. A page that ignores `max_bytes` and exceeds the 64 MiB transport bound is
a per-request `SQL_ERROR`/`HY000`; the session survives.

When the sidecar advertised `supports_bookmarks`, the host may send
`FetchRequest.bookmark` (a 1-based snapshot row) and `bookmark_offset`
(signed). The sidecar positions at `bookmark + bookmark_offset` and answers
with the page starting there: a target before the first row is an empty page
with `first_row = 0`, and a target past the last row is an empty page with
`first_row` past `row_count`. A bookmark outside the snapshot is an
`OperationResponse` error `HY111`. A sidecar that does not advertise bookmarks
never receives these fields.

A non-NULL `Value` variant must belong to the SQL type family of the column's
`type_code`:

| SQL type family | `Value` variant | Rule |
|---|---|---|
| `TINYINT`, `SMALLINT`, `INTEGER`, `BIGINT` | `integer` | Must fit the named type's range (`TINYINT` accepts `-128..=255`, the union of the reference's signed `-128..=127` and unsigned `0..=255` ranges) |
| `NUMERIC`, `DECIMAL` | `decimal_value` | `scale` must equal the column's `decimal_digits`, in `0..=38`; see the wide-decimal rule below |
| `REAL`, `FLOAT`, `DOUBLE` | `double_value` | Must be finite |
| `BIT` | `bit` | Boolean |
| `CHAR`, `VARCHAR`, `LONGVARCHAR`, `WCHAR`, `WVARCHAR`, `WLONGVARCHAR` | `text` | UTF-8 |
| `TYPE_DATE` | `date` | Valid calendar fields (`year`, `month`, `day`) |
| `TYPE_TIME` | `time` | Clock fields: `hour <= 23`, `minute <= 59`, `second <= 59`, `nanosecond <= 999_999_999` |
| `TYPE_TIMESTAMP` | `timestamp` | Valid calendar fields, no time zone |
| `BINARY`, `VARBINARY`, `LONGVARBINARY` | `binary` | Raw bytes |

A mismatch, an out-of-range integer, a decimal scale that disagrees with
`decimal_digits`, a non-finite double, an invalid date, time, or timestamp
field, or a missing value on a non-NULL cell is a protocol error: the host
reports `HY000` when it converts the cell. An unknown or out-of-range
`type_code` is handled the same way. The host's `SQLGetData` and binding
conversions then proceed from the validated typed value.

`DecimalValue.unscaled` is an `int64`, so a DECIMAL(38) value wider than that
travels in `DecimalValue.unscaled_be` (field 3): the value as minimal
two's-complement big-endian bytes. The host prefers `unscaled_be` when present,
accepts redundant leading `0x00`/`0xFF` bytes as long as the value fits
`i128`, and reports `HY000` for a value outside `i128`. A sidecar emits
`unscaled_be` for a parameter or a cell only when it advertised
`HelloResponse.supports_wide_decimal = 16`; a host that did not advertise it
never receives field 3 and a sidecar without the capability receives only
`unscaled`. The host never truncates: a 38-digit parameter sent to a sidecar
without the capability is `SQL_ERROR`/`22003`.

# 8. OperationResponse and SQLSTATE ownership

`OperationResponse` is the common reply for most operations. Its fields are:

- `success`: the boolean outcome, used directly when `status` is
  `UNSPECIFIED`;
- `sql_state` and `error_message`: the diagnostic for a failure or a warning;
- `status`: an explicit `OperationStatus`;
- `result` and `page`: the row metadata and the next bounded page;
- `connection_id`: set by `alloc_connect`, and it must be nonzero;
- `affected_rows`: the row count for a searched DML, absent otherwise;
- `affected_rows_unavailable`: set for a searched DML whose count the backend
  cannot report; the host then caches `-1` for `SQLRowCount`;
- `diagnostics`: an optional `repeated Diagnostic` of full records;
- `bulk_rows`: an optional `repeated BulkRowResult` on a bulk reply (ADR 0040),
  one record per row in request order: `{ success, sql_state, error_message,
  diagnostics, row, bookmark }`. `row` carries the refreshed cells for
  `FETCH_BY_BOOKMARK`/`REFRESH_ROWS`; `bookmark` carries the assigned bookmark
  for `ADD`. A whole-request failure is top-level `ERROR` with empty
  `bulk_rows`; a partial failure is top-level `SUCCESS_WITH_INFO` with the
  failed records carrying `success = false`, `sql_state`, `error_message`, and
  optional `diagnostics`. The host retains at most `MAX_RECORDS` (16)
  diagnostic records and maps the records to row status, rows fetched, and
  row-numbered diagnostics;
- `parameter_rows`: an optional `repeated ParameterRowResult` on a
  parameter-array execute reply (ADR 0029), one record per executed set in the
  order the sets were sent: `{ row_number, success, sql_state, error_message,
  status, output_parameters, diagnostics }`. `row_number` is the 1-based set
  number in the request's value list; the host maps it to the application's set
  number. The top-level `OperationResponse` carries the overall outcome and the
  first set's `result`/`page`/`affected_rows`/`output_parameters`; per-set row
  counts ride the batch queue (`more_results`), not `ParameterRowResult`. All
  sets succeed: `success = true`, `status = SUCCESS` (or `SUCCESS_WITH_INFO` if
  any set warned). Some sets fail and processing continues: `success = true`,
  `status = SUCCESS_WITH_INFO`, with the failed sets' records carrying
  `success = false`, `status = ERROR`, and their
  `sql_state`/`error_message`/`diagnostics`. Processing stops on an error:
  `success = false`, `status = ERROR`, with the stopping error at the top level
  and `parameter_rows` carrying the sets processed so far including the error
  set. A non-empty short `parameter_rows` list on a top-level error is a valid
  partial array; an empty `parameter_rows` with a top-level `07002`/`HY000` is a
  pre-execution error (no set executed). The host treats a reply as malformed
  (`HY000`, statement state unchanged) when `parameter_rows` is present on a
  non-array execute, a `row_number` is 0 or out of range, a `row_number` is
  duplicated, a `status` is outside the defined set, the list is longer than the
  number of sets sent, or the top-level reply claims success while the list is
  shorter than the number of sets sent. The host writes the status array
  (`SQL_PARAM_SUCCESS`/`SUCCESS_WITH_INFO`/`ERROR`/`UNUSED`/`DIAG_UNAVAILABLE`)
  and the processed count from `parameter_rows` and the operation array, posts
  per-row diagnostics with `SQL_DIAG_ROW_NUMBER` set to the original set number,
  and writes each set's `output_parameters` back into that set's bound buffers.

A `Diagnostic` is `{ sql_state, native_error, message, row_number,
column_number, class_origin }`. When `diagnostics` is non-empty it replaces the
single `sql_state`/`error_message` record and is posted oldest first; the host
retains at most 16 records, evicting the oldest, and answers
`SQLGetDiagField(SQL_DIAG_NATIVE)` from `native_error`,
`SQL_DIAG_ROW_NUMBER`/`SQL_DIAG_COLUMN_NUMBER` from the record (or -1 when 0),
and `SQL_DIAG_CLASS_ORIGIN` from `class_origin` (or derived per ADR 0035 from
the SQLSTATE class: `ODBC 3.0` for class `IM` only, and `ISO 9075` for every
other class, including class `HY`/`HYTxx` and the
`01S`/`07S`/`08S`/`21S`/`25S`/`42S` subclasses). The same field exists on `AttributeResponse`,
`CancelResponse`, `DescribeParamResponse`, `GetInfoResponse`,
`AuthConfigResponse`, and `RefreshAuthResponse`; the legacy
`sql_state`/`error_message` stay the fallback. An error reply keeps
`SQL_ERROR` even when its records are warning-class.

The host resolves the outcome from `status`, falling back to `success` only
when `status` is `OPERATION_STATUS_UNSPECIFIED`:

| `status` | ODBC return | Diagnostic record |
|---|---|---|
| `SUCCESS` | `SQL_SUCCESS` | None |
| `SUCCESS_WITH_INFO` | `SQL_SUCCESS_WITH_INFO` | `sql_state` (default `01000`) and message |
| `NO_DATA` | `SQL_NO_DATA` | None |
| `ERROR` | `SQL_ERROR` | `sql_state` (default `HY000`) and message |
| `UNSPECIFIED` | From `success` | An error record when `success` is false |

When a sidecar sets a non-`UNSPECIFIED` status it must keep `success`
consistent: true for `SUCCESS` and `SUCCESS_WITH_INFO`, false for `NO_DATA`
and `ERROR`. A sidecar may omit `status`, but setting it avoids ambiguity.

SQLSTATE ownership is split:

- The sidecar owns the SQLSTATEs for failures and warnings it detects in the
  data source: invalid SQL, a missing object, an authentication rejection
  (`28000`), a parameter-count mismatch (`07002`), an unsupported operation
  (`HYC00`), or a data-source-specific condition. The host forwards the value
  and message.
- The host owns argument and sequence validation before a call: for example
  `08002` for an already-open connection, `08003` for a closed one, `24000`
  for an open cursor, `HY009`/`HY090` for invalid pointers and lengths,
  `HY010` for a function-sequence error, `07009` for a bad column or
  parameter number, `HYC00` for an unsupported feature, and `IM001` for an
  unusable configuration.
- The host owns transport failures: `08001` while establishing and `08S01`
  after a session exists. A closed channel, an authentication rejection, or a
  malformed envelope takes one of these and is not a sidecar SQLSTATE.
- The host maps a missed attribute deadline to `HYT00` or `HYT01` (see
  section 9), not to `08001`/`08S01`.
- The host maps an envelope-level protocol failure, such as a mismatched
  `request_id`, the wrong `protocol_version`, or a reply with no body, to
  `08S01` and shuts the session down.
- The host maps a well-formed reply of the wrong shape, a cell that violates
  its type family, or a missing `describe_param` or `get_info` payload to
  `HY000`. An absent `Result` on `prepare` or `execute` means no columns; on a
  sidecar-backed catalog call it is malformed and maps to `SQL_ERROR`/`HY000`.
  A missing `Page` with a present `Result` is a valid empty first page. An
  `alloc_connect` reply whose `connection_id` is 0 is `08001`.

`affected_rows` is optional. Send it for a searched `UPDATE`, `INSERT`, or
`DELETE` so `SQLRowCount` reports the count; the host rejects a value that
does not fit `SQLLEN` as `HY000`. Do not send it for a `SELECT`. A searched DML
whose count the backend cannot report sets `affected_rows_unavailable`; the
host then caches `-1` (`UNKNOWN_ROW_COUNT`) instead of the page fallback.

# 9. Deadlines, timeout attributes, and cancellation

Each request carries the deadline of the ODBC attribute that governs it. A
value of zero means no deadline. On expiry the host cancels the in-flight RPC
and keeps the session; the request is lost, and later calls proceed. The
timeout is not a transport failure.

| Deadline | Governs | SQLSTATE on expiry | Handle |
|---|---|---|---|
| `SQL_ATTR_LOGIN_TIMEOUT` | `connect`, `auth_config` | `HYT00` | DBC |
| `SQL_ATTR_QUERY_TIMEOUT` | `prepare`, `execute`, `exec_direct`, `fetch` | `HYT00` | Statement |
| `SQL_ATTR_CONNECTION_TIMEOUT` | catalog calls, `get_info`, `describe_param` | `HYT01` | Calling handle |
| Fixed 30-second constant | `hello`, `alloc_env`; environment lifecycle requests | `08001` | Environment |

The fixed constant applies because no DBC attribute exists before a connection
is allocated. A missed `hello` or `alloc_env` deadline leaves a host-only
environment whose connect entrypoints report the stored `08001`; a transport
failure on `set_env_attr` or `alloc_connect` also reports `08001`.

A zero attribute means "no ODBC deadline", not "wait forever": the host also
applies a transport-liveness backstop, `TransportMaxCallMs` (absent, empty, or
`0` is 300000 ms; a positive value overrides it). The operation computes one
absolute instant at entry — its ODBC deadline, or now plus the backstop — and
uses it for the slot wait, the reopen wait, the response wait, the refresh and
retry stages, and the cancel acknowledgement. Expiry maps to the operation's
existing timeout SQLSTATE (`HYT00`, `HYT01`, or `08001` on the establish path)
and the diagnostic names the configured backstop period. The backstop is a
transport setting, not an ODBC attribute, so it does not change what `0` means
to the application. Keepalive detects a dead peer; the backstop bounds a peer
that stays connected but never answers.

The Rust server SDK also bounds each call with `call_timeout` (default 300
seconds, `0` disables it), the only source of the server's per-call deadline.
The server does not parse the incoming `grpc-timeout` metadata value; tonic's
`GrpcTimeout` layer keeps enforcing that header unchanged. On expiry of
`call_timeout` the server trips the call's `CancelToken` and answers with the
normal envelope error reply carrying `HYT00` (not a gRPC `DeadlineExceeded`
status); the data slot stays busy until the handler returns, so a second data
call gets `HY010` until then. A zero `call_timeout` leaves the call unbounded.

`SQLDisconnect` tears the connection down locally and treats the `disconnect`
notice as notification-only: a transport or sidecar failure posts `01002` with
`SQL_SUCCESS_WITH_INFO` (the disconnect still succeeded locally), while a
connection-timeout expiry posts `HYT01` and leaves the connection active. On a
connection whose autocommit mirror is `Off` or `Unknown` (ADR 0036) the host
instead sends `disconnect` on the connection-scoped request
path to observe `25000`: a `25000` failure reply keeps the connection, its
statements and descriptors, the open transaction, and the mirror intact and
posts the sidecar's message on the DBC; any other failure reply tears down with
`01002`; a transport failure tears down with `01002` and shuts the sidecar
down; a timeout is `HYT01` and keeps the connection active.
Teardown notifications (`Connection::release`, `notify_free_stmt`) record a
failed notice as `08S01` on the environment and still free the local handle.
`SQLFreeHandle(ENV)` drops a `free_env` error and succeeds.

Cancellation is capability-negotiated, not a protocol version bump:

- The host sends `CancelRequest` only when `HelloResponse.supports_cancel` is
  true and an operation is in flight on the targeted connection or statement.
- At most one cancel call is outstanding. A concurrent cancel is an advisory
  success and writes no call.
- The cancel is a separate unary call; the target's call is still running.
  `CancelResponse` reports `target_request_id`, `accepted`, `success`,
  `sql_state`, and `error_message`.
- A connection-targeted `SQLCancelHandle(SQL_HANDLE_DBC, ...)` sends the call.
  A statement-targeted `SQLCancel` or `SQLCancelHandle(SQL_HANDLE_STMT, ...)`
  sends it when the target matches the in-flight statement request; the
  original call then reports `HY008` if the cancel won. With no matching
  in-flight operation the cancel is a no-op success, and with no advertised
  support it reports `HYC00`.
- The Rust server SDK, the C# server, and the Java server intercept a cancel
  before the application handler, signal the in-flight call, and answer it
  with `HY008` ("operation cancelled"). A handler need not implement cancel
  when it uses one of those server surfaces. A custom server must do the same.
- A sidecar that advertises `supports_cancel` should answer promptly even if
  it cannot interrupt the underlying work, so the client is not left waiting.
- A missed cancel acknowledgement is a transport failure (`08001`), and the
  host shuts the session down.

# 10. Configuration and registration

The host reads configuration only from the registered `ODBCINST.INI` driver
key, resolved under `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` in the 64-bit
view. There is no `driver.properties` and no `FLEX_ODBC_CONFIG`; the process
current directory is never searched. A value may be `REG_SZ` or
`REG_EXPAND_SZ`; the host expands `%VAR%` references in an expandable value.
A deployment test may set `FLEX_ODBC_ODBCINST_ROOT` to a path relative to
`HKCU`.

Required in the operator-started mode:

```text
TransportEndpoint = https://sidecar.example.internal:443
ProtocolType      = protobuf
```

`TransportEndpoint` must be `https://host[:port]` with no userinfo, path,
query, or fragment. `ProtocolType` is case-insensitive. Outside launch mode
every endpoint requires at least one client credential: a client certificate
and key pair, a token file, or both, for loopback and remote alike. Server
trust comes from the Windows system trust store outside launch mode; the
sidecar's certificate must chain to a CA the machine store trusts (ADR 0008
decision 2). Launch mode trusts a per-child pin instead and reads no material
value.

In launch mode (ADR 0021) the host owns the address, so no endpoint is
configured:

```text
ProtocolType            = protobuf
SidecarLaunchExecutable = C:\Program Files\flex-odbc\flex-odbc-mock-sidecar.exe
SidecarLaunchArgs       = --flag value
```

- `SidecarLaunchExecutable` is an absolute path to an existing file. Present
  and non-empty enables launch mode; it is process lifecycle, not a transport,
  and is not an alias for the retired `SidecarCommand` or `SidecarLaunch`.
- `SidecarLaunchArgs` is optional and passed verbatim: no shell, no `%VAR%`
  expansion, and no split by the host. It carries no material path and must not
  set `--bind`/`-bind` or contain `{port}`; the host owns the bind address and
  the per-spawn port.
- The host owns the material: at each spawn it mints a random bearer token and
  an ephemeral self-signed server certificate (SAN `127.0.0.1`) with its key,
  appends `--bind 127.0.0.1:<port>` and the bare `--launch-material-stdin` flag
  to the configured args, writes the three-block payload to the child's stdin,
  and closes it. No secret is written to disk, argv, or the environment, and
  the buffers are zeroized. The host pins that child's certificate and presents
  the minted token; it presents no client certificate and never falls back to
  the system store.
- In launch mode `TransportEndpoint` is optional and unread: the host chooses a
  free loopback port at each spawn and dials `https://127.0.0.1:<port>`. The
  other transport keys, including `TransportTlsCert`, `TransportTlsKey`,
  `TransportTlsServerName`, `TransportTokenFile`, and `TransportIdleTimeoutMs`,
  are unread too; a present value is ignored even when malformed. Launch mode
  reads only `ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`,
  `SidecarLaunchTimeoutMs`, and `SidecarIdleTimeoutMs`.
- A launch-only key is *present* configuration, so a missing `ProtocolType` or
  other unusable launch value is `IM001` at the connect entrypoints, never
  `IM002`.
- The host captures the child's stderr through a pipe (stdout stays inherited).
  A reader thread drains it for the child's whole lifetime, redacts exact
  contiguous token bytes and literal PEM blocks before anything is stored or
  mirrored, keeps a bounded redacted tail (newest 4096 bytes, at most 20
  lines), and mirrors it through its own duplicated host-stderr handle. Each
  failed attempt emits one `flex-odbc: launched sidecar failed:` line; an early
  exit or pin-mismatch exhaustion carries the exit code and bounded tail in the
  failure message, while a readiness-deadline expiry keeps the `Timeout` message
  and puts the tail only on the diagnostic line. Finishing a capture uses one
  shared 2 s drain budget and detaches a still-blocked thread at the bound.

A sidecar may accept a bare `--launch-material-stdin` instead of the three
material file flags. With it, the server reads its certificate chain PEM (leaf
first), unencrypted private-key PEM (PKCS#8, PKCS#1, or SEC1), and bearer token
from its inherited stdin before it binds. The payload is exactly three blocks,
each a 4-byte little-endian length followed by that many bytes, capped at
1 MiB. The token is ASCII-trimmed and must then be non-empty printable ASCII,
and the key must match the leaf certificate. The flag cannot be combined with
`--tls-cert`, `--tls-key`, `--token-file`, or `--client-ca`; a malformed or
mismatched payload is a stderr startup error that opens no listener and
contains no secret. The host appends this flag itself in launch mode and writes
the payload; a sample or sidecar started by the harness still gets the file
flags. A sidecar built before #739 rejects the host-appended
`--launch-material-stdin` at argument parsing with a non-zero exit: the Java
and Rust samples print `--launch-material-stdin requires a value`, and the C#
sample prints `unknown flag: --launch-material-stdin`. The host does not
special-case the message; it captures and surfaces it like any other early
exit. Rebuild the sidecar to fix it.

```text
TransportIdleTimeoutMs  = 300000
TransportMaxCallMs      = 300000
SidecarLaunchTimeoutMs  = 10000
SidecarIdleTimeoutMs    = 300000
TransportTlsCert        = client.pem          # not read in launch mode
TransportTlsKey         = client-key.pem      # not read in launch mode
TransportTlsServerName  = sidecar.example.internal  # not read in launch mode
TransportTokenFile      = sidecar.token       # not read in launch mode
```

`TransportIdleTimeoutMs` is the host's idle close, in decimal milliseconds;
absent or empty is 300000 and `0` disables it. It is not read in launch mode,
where `SidecarIdleTimeoutMs` bounds the child instead. A negative, non-numeric,
or overflowing value is present-but-unusable configuration (`IM001` at a
connect entrypoint).

`TransportMaxCallMs` is the transport-liveness backstop for one call, in
decimal milliseconds; absent, empty, or `0` is 300000 (five minutes) and a
positive value overrides it. It is read in launch mode and operator-started
mode alike, and `0` does not disable it. A non-numeric or overflowing value is
present-but-unusable configuration.

`SidecarLaunchTimeoutMs` is the readiness deadline for a spawned child, in
decimal milliseconds; absent or empty is 10000 and `0` disables the deadline.
`SidecarIdleTimeoutMs` is the idle-stop grace in decimal milliseconds; absent
or empty is 300000 and `0` disables the idle stop. It is read only in launch
mode; without `SidecarLaunchExecutable` it has no effect. A negative or
non-numeric value
for either timeout is present-but-unusable configuration.

There is no `TransportTlsCa` value; a stale one is ignored. Outside launch
mode, a private or enterprise root is distributed to the machine store by OS
policy, not named in the driver key. Launch mode reads no root: the host pins
the certificate it minted for that child (ADR 0008 decision 12).

Paths are absolute or relative to the DLL directory; there is no `~`
expansion, and environment variables are expanded only when the registry
value is `REG_EXPAND_SZ`. The token is the first line of the file with
ASCII whitespace trimmed. Outside launch mode, material is read once at
`SQLAllocHandle(SQL_HANDLE_ENV)`; an idle reopen reuses the retained plan, so
there is no reload or rotation, and a changed certificate or token requires a
new environment. Launch mode mints fresh material at each spawn, so a relaunch
after an idle stop picks up a new token and certificate.

The values `TransportType`, `SidecarCommand`, and `IpcTimeoutMs` are ignored.
The `SidecarLaunch*` values are not aliases for the retired `SidecarCommand`
(a full command line): a stale `SidecarCommand` stays unknown and cannot start
a process. Outside launch mode, a driver key carrying `transport.token` or
`transport.token.env` is ignored; `TransportTokenFile` is the only token
source. An empty value counts as absent.

A minimal registration for an operator-started local sidecar:

```powershell
$key = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc'
$dll = (Resolve-Path 'target\release\flex_odbc.dll').Path
New-Item -Path $key -Force | Out-Null
New-ItemProperty -Path $key -Name Driver -Value $dll `
  -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name ProtocolType -Value 'protobuf' `
  -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name TransportEndpoint `
  -Value 'https://127.0.0.1:8443' -PropertyType String -Force | Out-Null
# Server trust comes from the Windows system store; no TransportTlsCa value.
New-ItemProperty -Path $key -Name TransportTokenFile -Value 'sidecar.token' `
  -PropertyType String -Force | Out-Null
```

Launch mode is registered with the same script:

```powershell
.\scripts\build-sdk.ps1 -Register `
  -SidecarLaunchExecutable "$PWD\target\debug\rust-sidecar.exe"
```

`-Register -SidecarLaunchExecutable` writes only `ProtocolType`,
`SidecarLaunchExecutable`, `SidecarLaunchArgs` (when non-empty),
`SidecarLaunchTimeoutMs`, and `SidecarIdleTimeoutMs`. It mints no certificate,
key, or token file, imports nothing into `Cert:\CurrentUser\Root`, and expands
no `{cert}`, `{key}`, or `{token}`; it removes a stale `TransportEndpoint` and
the retired `SidecarLaunch`. It rejects `-TransportEndpoint`, `-Port`, and
`-TokenFile` in launch mode, and `-NoTrustStore` has no effect there.

`scripts\build-sdk.ps1 -Register` without launch values takes the endpoint and
credential without `-TlsCa`; the driver reads no `TransportTlsCa` value (server
trust is the Windows system store). The full key
reference, endpoint
grammar, TLS provisioning, and
the configuration and transport failure SQLSTATE table are in
https://github.com/flex-connect/flex-odbc/blob/main/docs/developer/grpc-deployment.md.

# 11. Testing a sidecar

`flex-odbc-test-harness` drives the host through its ODBC lifecycle against a
sidecar. It can link the SDK library or load a built DLL, and it starts each
sidecar command once as a gRPC server.

For an implementer without a Rust toolchain, the developer bundle
(`flex-odbc-<version>-dev-x64.zip`) ships the prebuilt harness, the mock
sidecar, `flex_odbc_debug.dll` (the `test-trust-roots` host build),
`flex_odbc_setup_debug.dll` with `config/setup-schema.json`,
`flex_odbc_dm_proxy.dll`, `proto/`, `test-data/`, this guide,
`docs/developer/dm-proxy.md`, and Java/C#/Rust sample sources as reference
source. No Rust crates or workspace manifest are shipped, and project/build
files are not included. Extract it and run from the extracted directory:

```text
flex-odbc-test-harness.exe --dll flex_odbc_debug.dll --sidecar "<command>"
```

`test-data/` resolves beside the executable, so no `FLEX_ODBC_TEST_DATA` is
needed. Use the bundled `flex_odbc_debug.dll` for `--dll` + `--sidecar` runs:
the release `flex_odbc.dll` fails with `test trust seam absent` because the
harness injects the minted CA through the `test-trust-roots` seam. The release
`flex_odbc.dll` is for Driver Manager (`--dm`) runs and real ODBC
applications; it is not bundled.

Direct ODBC tests without an MSI install load the bundled
`flex_odbc_debug.dll` and use host-launched mode (`SidecarLaunchExecutable` /
`SidecarLaunchArgs`) with an isolated HKCU driver key via
`FLEX_ODBC_ODBCINST_ROOT`; no MSI install or HKLM write is needed.

Sidecar-specific `SQLGetTypeInfo` rows can differ from the host's 18-row
fallback (19 columns; capability-gated by `supports_type_info`, ADR 0026).
Implementers should capture `SQLGetTypeInfo`, `SQLDescribeCol`,
`SQLColAttribute`, and `SQLGetData` with an ODBC-level test rather than
assuming the harness's type-info expectations.

```text
flex-odbc-test-harness [--library | --dll <path>] [--replay] [--queries]
                       [--parameters] [--sidecar <command>]...
```

- `--library` drives the SDK library linked into the harness.
- `--dll <path>` loads a built `flex_odbc.dll`. Without either flag, the
  harness loads the newest built DLL under `target` (release or debug,
  including build-script output), falling back to `--library`.
- `--sidecar <command>` is a bare gRPC server command line and is repeatable.
  The harness appends its own `--tls-cert`, `--tls-key`, `--bind
  127.0.0.1:0`, and `--token-file` flags, waits for the server's
  `grpc listening on <addr>` stderr line, and then points the driver key at
  that endpoint. There is no `--grpc` flag in the harness or the samples; a
  command that expects one is rejected as an unknown flag.
- A sample may also accept a bare `--launch-material-stdin`, which reads the
  three-block payload from the child's stdin instead of the material files.
  The harness appends the file flags, so the two cannot be combined; use the
  stdin flag only with a supervisor that writes the payload itself. The host
  appends it in launch mode (ADR 0021 decision 9). An older sample that predates
  #739 rejects the flag (the Java and Rust samples print
  `--launch-material-stdin requires a value`; the C# sample prints
  `unknown flag: --launch-material-stdin`); in launch mode that rejection is
  captured and surfaced in the diagnostic.
- If no `--sidecar` is given, the harness reads newline-separated commands from
  `FLEX_ODBC_CONFORMANCE_SIDECARS`; with neither, it runs an in-process TLS
  CSV server.
- `--replay` runs the captured function-baseline scenarios. `--queries` runs
  the execute, fetch, and `SQLGetData` tier and compares the rows with
  `test-data/expected/query-baselines.json`. `--parameters` binds each
  `test-data/expected/parameter-baselines.json` case's values with
  `SQLBindParameter`, executes, fetches, and compares the rows with the same
  rules. The three combine.
- `--dm` runs an opt-in tier through the Windows Driver Manager against an
  already-registered driver and DSN. It cannot be combined with `--library`,
  `--dll`, `--sidecar`, `--replay`, `--queries`, or `--parameters`.
- `--allow-unsupported` is legal only for a starter sample (ADR 0015). A
  starter advertises its gaps in `HelloResponse.unimplemented_functions`
  (§5); the harness skips a scenario only when the function is declared and
  the call the baseline expects to succeed returns `HYC00` or `IM001`. It
  never turns a wrong value, SQLSTATE, return code, or message into a skip, and
  it never attributes a host-generated `HYC00` to a backend: an undeclared
  function's `HYC00` fails even with the flag. A stale declaration must be
  exercised and must actually fail once, so a function that starts working
  cannot silently stay on the skip list. The flag also prints a coverage table
  (function → implemented / not implemented), which is the implementer's to-do
  list. Query cases for a starter are selected with `--case <name>` rather than
  skipped by SQLSTATE. The mock and the Java sample declare no unimplemented
  functions and reject the flag; they run strict.

The harness sets `FLEX_ODBC_SAMPLE_DATA` to `test-data/` for every sidecar it
starts. The CSV samples load their fixtures lazily, once per accepted channel;
a load failure rejects that channel and the server keeps serving.

A representative run against the Rust sample:

```powershell
cargo build --release -p flex-odbc
cargo build -p flex-odbc-rust-sample
cargo build -p flex-odbc-test-harness
target\debug\flex-odbc-test-harness.exe --dll target\release\flex_odbc.dll `
  --queries --case customer_types --case longvarchar_20kb --sidecar "target\debug\rust-sidecar.exe"
```

`--replay`, `--queries`, and `--parameters` are the golden suite. It runs
against the mock in `test-harness/tests` and unchanged against the Java sample.
The reduced Rust and C# starters declare their gaps (ADR 0015) and run the
lifecycle plus `--queries --case customer_types --case longvarchar_20kb`; they
take no part in the function-replay wave. The full request matrix (every protocol-v1 body,
connect/disconnect, statement lifecycle, fetch, catalog/`get_info`/
`describe_param`, auth, cancel, the 64 MiB bound, and the bounded idle close) is
exercised in the Java sample's test suite and in the C# server suite, which
routes every body while the CSV starter answers the catalog, execute,
`SQLSetPos`, and forwarded-attribute requests with `HYC00`
(`dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo` and
`mvn -B -f samples\java-sample\pom.xml verify`), and through this tier in
`scripts/test.ps1` and the `csharp-sample`/`java-sample` CI jobs. The contract
is `docs/test-specs/phase-7/grpc-cross-language-host-tiers.md`.

Sample enumeration adoption is covered by each sample's own suite and by
`configured_sample_sidecars_answer_enumeration_consistently` in
`test-harness/tests/setup_schema_enumeration.rs`: when
`FLEX_ODBC_CONFORMANCE_SIDECARS` is set, it runs the host's setup probe against
every configured command and requires an unsupported or well-formed per-scope
answer from each, so the probe is exercised against each real implementation,
not only the mock.

The SDK conformance fixture is `flex-odbc-mock-sidecar.exe`, built by
`cargo build -p flex-odbc-test-harness`. It is the mock, not a starting point.
Its behavior is driven by `MOCK_SIDECAR_*` environment variables:

- `MOCK_SIDECAR_MODE` selects a fault or shape: `ok`, `exec-fail`,
  `fetch-batches`, `wrong-request-id`, `no-response-body`, `hang`,
  `hang-<operation>`, `slow`, `cancel-hang`, the `auth-*` modes, and the
  catalog-specific failures. The binary's module comment is the full list.
- `MOCK_SIDECAR_TXN_CAPABLE=<0-4>` sets the `SQL_TXN_CAPABLE` answer
  (default `0`, `SQL_TC_NONE`); `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1` withholds
  `HelloResponse.supports_txn_capable` (default advertised);
  `MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE` (with optional `_FAIL_MESSAGE`)
  returns a failure and `MOCK_SIDECAR_TXN_CAPABLE_MALFORMED=<text|missing|out-of-range>`
  returns a malformed success reply.
- `MOCK_SIDECAR_TRANSACTIONS=1` enables transaction mode (ADR 0036) when the
  host also advertised `HelloRequest.supports_transactions`: the hello reply
  sets `supports_transactions`, `SQL_TXN_CAPABLE` defaults to 1
  (`SQL_TC_DML`), `SQL_AUTOCOMMIT_OFF` is accepted and stored, a successful
  execute/exec-direct in manual-commit mode opens a transaction, `end_tran`
  commit/rollback clears it, and `disconnect` with an incomplete transaction
  answers `25000` while keeping the connection and its attribute store.
  `MOCK_SIDECAR_MODE=end-tran-fail` with `MOCK_SIDECAR_SQLSTATE`/`MESSAGE`
  rejects `end_tran`; `MOCK_SIDECAR_END_TRAN_NO_DATA=1` answers `NO_DATA`;
  `MOCK_SIDECAR_END_TRAN_UNEXPECTED=1` answers a non-operation reply;
  `hang-end-tran` and `cancel-end-tran` use the generic hold modes.
- `MOCK_SIDECAR_SQLSTATE` and `MOCK_SIDECAR_MESSAGE` override the failure
  record for connect, execute, exec-direct, prepare, and `end-tran-fail`.
- `MOCK_SIDECAR_REPORT=<file>` appends one line per received request, the
  connection strings, and the prepare and free-statement traffic.
- `MOCK_SIDECAR_PIDFILE=<file>` writes the process id at startup.

Use the mock to learn which host paths exist; use the samples as the shape for
a real server. The harness library API is documented in
https://github.com/flex-connect/flex-odbc/blob/main/test-harness/README.md.

# 12. A tour of the Rust, C#, and Java samples

All three samples share one layering:

```text
entry point -> server -> router -> backend -> model
                              |           |
                              +-> view ---+-> data
```

- `model` is the protobuf-free domain: fixture entities, result metadata,
  typed row values, cursor and page policy, and normalized-query dispatch.
- `data` loads and validates the CSV fixtures from `FLEX_ODBC_SAMPLE_DATA`.
- `view` projects the model onto `Result`, `Page`, `Row`, and `Cell` and builds
  response envelopes.
- `backend` is the implementer surface. It owns connection and cursor state
  and returns `OperationResponse`, `GetInfoResponse`, or
  `DescribeParamResponse`.
- `router` routes each envelope to a capability backend. The Rust sample uses
  the `flex-odbc-server` `Router`; the C# and Java samples keep their own
  `RequestRouter` (stage 2 is unchanged).
- `server` owns the TLS listener, per-channel session, authentication, cancel
  interception, the message bound, and the idle close.

The Rust sample is the reference implementation:

- `samples/rust-sample/src/backend/mod.rs` builds a `Router` from one
  `Shared<CsvBackend>` with `RouterBuilder` and the sample's `Capabilities`;
  `CsvBackend` implements `EnvironmentBackend`, `ConnectionBackend`,
  `StatementBackend`, `CatalogBackend`, `AttributeBackend`, `InfoBackend`,
  `AuthRefreshBackend`, `AuthConfigBackend`, and `TypeInfoBackend` (it does not
  implement `SetPosBackend`, `EnumerationBackend`, or `EndTranBackend`).
- `samples/rust-sample/src/grpc.rs` implements `SessionFactory` with
  `type Session = Router` (or uses `RouterSessionFactory`) on top of the
  `flex-odbc-server` SDK; `src/view/` builds responses. `RequestRouter` and the
  old `Backend` trait are gone.

The `flex-odbc-server` surface is `ServerConfig` (bind address, `TlsIdentity`,
optional `AuthToken`, idle timeout, `connected_idle_timeout`, `call_timeout`,
`max_connections`, `max_concurrent_streams`,
`concurrency_limit_per_connection`, and the TCP/HTTP2 keepalive settings),
`TlsIdentity` (certificate chain, unencrypted key, optional client CA),
`AuthToken`, `SessionFactory`, `SessionHandler`, `Router`, `RouterBuilder`,
`Capabilities`, `Shared<B>`, `RouterError`, `RouterSessionFactory`, the
capability traits, `SessionReply`, the cloneable `CancelToken`, `bind`,
`BoundServer`, and `serve_blocking`.
`SessionHandler::call(request, token)` is the single required method:
`Router` implements it by matching every `request::Body` variant exhaustively
and delegating to the registered capability trait on the backend; the Router
owns envelope decisions (protocol version, absent-body, `HYC00` shapes, hello
derivation, direct cancel refusal, attribute scope validation) and calls
`free_env` on `close`. `RouterBuilder::build` returns
`Result<Router, RouterError>` and `MissingCapability` names the first absent
required slot. A handler that scans rows clones the token into its work and
checks `CancelToken::is_cancelled` between rows so a statement cancel stops it.
`SessionReply.close` marks the reply to a `free_env`; the SDK then runs
`SessionHandler::close` exactly once.

The C# sample uses Kestrel and ASP.NET Core gRPC; `Backend/ISidecarBackend.cs`
is the implementer surface and `Server/Grpc*.cs` is the server. It is the
reduced CSV starter (ADR 0015): it keeps the full `Backend` surface but answers
only the `customer_types` and `longvarchar_20kb` queries, and it declares the catalog, attribute,
execute, and `set_pos` gaps rather than implementing them (`HYC00`), with the
retained `prepare`/`describe_param` marker probe. The Java
sample uses Netty; `backend/SidecarBackend.java` is the implementer surface and
`server/Grpc*.java` is the server. Both keep the same model/data/view/backend/
controller/server split as before; the capability-trait migration for C# and
Java is stage 2 and is unchanged in this stage.

Enumeration adoption follows the same split: the Java sample advertises
`supports_enumeration` and serves `SCHEMAS` from H2's database metadata, while
both CSV starters omit the bit and refuse an unexpected probe with `HYC00`
(§5, ADR 0019).

The Rust SDK capability surface, grouped by trait and in the order the host
uses it:

- `EnvironmentBackend`: `alloc_env`, `free_env`, `set_env_attr`
- `ConnectionBackend`: `alloc_connect`, `connect`, `disconnect`,
  `free_connect`, `connected_count`
- `StatementBackend`: `prepare`, `execute`, `exec_direct`, `fetch`,
  `free_cursor`, `free_stmt`, `describe_param`, `more_results`
- `CatalogBackend`: `get_tables`, `get_columns`, `get_primary_keys`,
  `get_foreign_keys`, `get_statistics`, `get_procedures`,
  `get_procedure_columns`, `get_table_privileges`,
  `get_column_privileges`, `get_special_columns`
- `AttributeBackend`: `set_statement_attribute`, `get_statement_attribute`,
  `set_connection_attribute`, `get_connection_attribute`
- `InfoBackend`: `get_info`
- `SetPosBackend`: `set_pos` (capability-gated)
- `AuthRefreshBackend`: `refresh_auth`
- `EnumerationBackend`: `enumerate` (capability-gated)
- `AuthConfigBackend`: `auth_config`
- `TypeInfoBackend`: `get_type_info` (capability-gated)
- `EndTranBackend`: `end_tran` (capability-gated)

`EnvironmentBackend`, `ConnectionBackend`, and `StatementBackend` are required
`RouterBuilder` slots; the other nine are optional. An absent optional backend
clears its hello capability bit and answers `HYC00` for its operations unless
otherwise noted (enumeration answers the default `EnumerateResponse`). Scanning
methods take `&CancelToken`.

To add a backend:

1. Implement the capability traits in your language. Return an explicit
   `OperationStatus` with a consistent `success` and a useful `sql_state` and
   `error_message` for each failure. In Rust, implement the traits on your
   backend, share it as `Shared<B>` across the slots, and fill `RouterBuilder`
   slots; register only the optional capabilities you support so the hello
   advertisement is truthful.
2. Own one connection map and one statement map per session. `alloc_connect`
   must return a unique nonzero `connection_id`; statement ids are chosen by
   the host and passed back on every statement request. Implement
   `connected_count` for the idle policy.
3. Load per-channel state in the session factory's `create`, and release it in
   `close` exactly once. In Rust return the `Router` from the `SessionFactory`
   (or wrap a constructor in `RouterSessionFactory`); `Router::close` calls
   `EnvironmentBackend::free_env`, which must be idempotent. Do not share a
   connection or cursor across channels.
4. Keep the existing model, data, and view layers; replace only the backend
   capability implementations and the server's session wiring.
5. Add the new server command to the harness with `--sidecar`, then run
   `--queries` and `--replay`. A backend that returns valid typed cells and
   correct paging passes the same golden suite as the samples.

The implementer-facing guide for the server SDK itself is
https://github.com/flex-connect/flex-odbc/blob/main/crates/flex-odbc-server/src/lib.rs;
the SDK's `bind`, `BoundServer`, and `serve_blocking` functions are the entry
points for a Rust server.

# 13. Implementer checklist

- Echo `protocol_version = 1` and the exact `request_id`; send one reply per
  call and a matching `oneof` body.
- Advertise only implemented capabilities. A false capability is safe; a false
  `supports_auth_material` makes Basic (`UID`/`PWD`), bearer, API-key, OAuth2,
  integrated, and certificate families `IM001` (a UID-only or anonymous
  connect carries no secret and still works). OAuth2 also requires
  `supports_auth_config` and an `OAuth2Provider` message in the `auth_config`
  reply; a material-only sidecar is `IM001` for OAuth2 even with a literal
  `OAuth2AccessToken`.
- Accept the normalized ANSI subset in §5b and key any exact-text lookup on the
  normalized text; never fall back to the raw application text. There is no
  capability bit to advertise or gate on.
- A starter declares `unimplemented_functions` and answers a declared gap with
  `HYC00`; the mock and the Java sample declare nothing and run strict (§5,
  §11).
- Set `status` on every operation response and keep `success` consistent.
  Use `SUCCESS_WITH_INFO` for a warning and `NO_DATA` for a zero-row DML.
- Return typed cells only for the column's SQL type family. Check integer
  ranges, decimal scale, finiteness, and timestamp calendar fields before
  sending.
- Return bounded pages, no larger than `max_rows`, and set `has_more` exactly.
  Do not require the host to ask for more than it needs.
- Keep SQLSTATEs for data-source failures; let the host own argument,
  sequence, timeout, and transport SQLSTATEs. Never return `08001` or `08S01`
  for a data-source condition.
- Log to stderr only and never log the connection string, auth material,
  token, key bytes, or PEM contents. In launch mode the host captures, drains,
  and mirrors stderr; its redactor covers exact contiguous token bytes and
  literal PEM blocks, so a sidecar that echoes or transforms the material can
  still leak a transformed copy.
- Clean up a session exactly once: on the `free_env` reply, channel close,
  idle close, or shutdown. Make `close` idempotent.
- Answer a cancel promptly if you advertise `supports_cancel`. Do not block a
  cancel behind the operation it targets; use the server SDK's intercept or
  an equivalent out-of-band path.
- Honor the configured TLS listener and bearer token. There is no anonymous or
  plaintext mode; require a client CA or a token. Read every certificate in the
  `--tls-cert` PEM (leaf first) and present its intermediates so the client
  needs only the root in its trust store; the Rust SDK, C#, and Java samples
  all do this. A server may instead accept a bare `--launch-material-stdin`
  and read the same certificate chain, private key, and token from its
  inherited stdin before binding; the payload framing, the 1 MiB cap, the
  token legality, and the leaf key match are in section 10. A launch-mode host
  presents the minted token and no client certificate, so a launched child
  must accept that token; a server that also requires a client CA rejects it.
- Decide each governed request after authentication through the server SDK's
  authorization hook (section 5a). Deny with `42000` in the ordinary reply
  shape, keep lifecycle, teardown, and cancel exempt, and audit the decision
  without a token, credential, or connection string. The host never authorizes.
- Register the server's `TransportEndpoint` and `ProtocolType=protobuf` in the
  driver key, with the client identity or token the host will present. The
  server certificate must chain to the Windows system store.
- Run the harness with `--replay --queries`, then the lifecycle, before
  calling the sidecar done.
