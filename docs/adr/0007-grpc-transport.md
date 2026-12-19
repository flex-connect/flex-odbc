# ADR 0007: gRPC/remote transport — selection, framing contract, and session fate

- **Status:** Accepted (gRPC-only). The design prerequisites, the unary service
  definition, the blocking transport client, session composition, TLS/token
  client authentication, the Rust, C#, and Java server SDKs, and end-to-end
  conformance are landed. Decisions 6 and 7 make gRPC the only transport and
  derive request deadlines from the ODBC attributes; the ordered slices in
  `docs/test-specs/phase-7/grpc-only-transport.md` landed through the slice-4
  pipe flip, so the pipe, its configuration, the process supervisor, and the
  `grpc` feature are removed and tonic is always built. The slice-5
  current-facing documentation pass remains. Deployment automation remains
  queued and not implemented. The deployment and operator guide is
  [docs/grpc-deployment.md](../grpc-deployment.md). ADR 0008 fixes the
  authentication material and its configuration shape (decision 4 below).
- **Date:** 2026-12-07
- **Deciders:** project owner (delegated to the task architect for queue task
  `7-grpc-adr`)
- **Related:** ADR 0008 (gRPC authentication material and configuration
  shape), ADR 0001 (sidecar per environment), ADR 0002 §2, §6, and §7
  (deadlines, pull/unary fetch, pipe-only transport),
  `docs/architecture/design-review.md` findings G1–G5,
  `docs/architecture/code-map.md` §1.5–§1.8, `docs/roadmap.md` D12,
  queue tasks `7-transport-seam`, `7-transport-deadline`,
  `7-session-supervisor`, `7-process-supervisor`, `7-transport-config`, and
  `7-frame-conformance-vector`
- **Amends:** ADR 0002 §2 (timeout fate) and §7 (transport selection). Decision
  6 supersedes §7: gRPC is the only transport and the pipe is removed. Decision
  7 supersedes §2's `IpcTimeoutMs` rule: deadlines come from the ODBC timeout
  attributes.
- **Wire impact:** none. The gRPC service reuses `proto/*.proto` and
  `PROTOCOL_VERSION = 1`; the envelope does not change.

## Context

ADR 0002 §7 states that a socket or gRPC transport is not an `ipc.mode`
switch: it changes the trust boundary and needs its own ADR and security
model. This is that ADR. It records the decisions the code seam now makes
possible and defers the implementation.

The message-level seam has landed:

- `sdk/src/ipc/mod.rs` defines `SessionTransport`. `into_split` yields a
  `SessionSender`, a `SessionReceiver`, and a `SessionAbort`; `ipc::frame` is
  the pipe's private codec, so the 4-byte length prefix never crosses the seam.
- `sdk/src/session.rs` owns dispatch that is transport-agnostic: pending
  response waiters by `request_id`, the one data round-trip slot, the one
  cancel slot, the in-flight record, `supports_cancel`, and the deadline.
- `sdk/src/supervisor.rs` owns process supervision for the pipe only:
  `spawn`, the per-environment Job Object, child reaping, the writer and
  reader threads, and the `SessionAbort` that kills the child.
- `sdk/src/sidecar.rs` composes `Session` with `ProcessSupervisor`; the public
  surface is `Sidecar::spawn`, `set_supports_cancel`, `request`, `cancel`,
  `shutdown`, `Drop`.

The configuration surface did not fit a remote transport when this ADR was
written. In `sdk/src/config.rs`, `implementation.cmd`, `protocol.type`, and
`ipc.mode` were required keys; in `sdk/src/odbc/ffi/env.rs::alloc_env`,
`ipc.mode` had to be `pipe` and `implementation.cmd` was always parsed as a
`CommandSpec` and spawned at `SQLAllocHandle(ENV)`. A remote deployment has no
executable and no process to spawn, so environment allocation failed before a
transport could be chosen. This was design-review finding G4;
`7-transport-config` (#176) landed Decision 1.

The transport contract was also unrecorded when this ADR was written. The
host's seam is message-level, but each sidecar implementation owned its own
copy of the length-prefix codec, and nothing stated whether the framed stream
was the protocol contract or a pipe detail. This was finding G5.

The timeout policy is a pipe property presented as a protocol rule. ADR 0002
§2's pipe rule is that a missed request deadline kills and reaps the sidecar.
That works because a blocking pipe read cannot be interrupted any other way. A
remote transport has a native deadline and a cancellable call, and no child to
kill. This is finding G2.

## Decisions

### 1. The selector is a separate `transport.type`; `ipc.mode` is removed

`TransportType` selects the transport, and a pipe configuration is fully
specified by `SidecarCommand` and `ProtocolType` (ADR 0002 §7, roadmap D12).
A remote transport is selected by the same value. All values are read from the
resolved `ODBCINST.INI` driver key as strings: `REG_SZ`, or `REG_EXPAND_SZ`
whose `%VAR%` references are expanded on read. An empty value counts as
absent:

```text
TransportType      = pipe        # default when absent
TransportType      = grpc

# pipe only
SidecarCommand     = <full command line>
ProtocolType       = protobuf

# grpc only
TransportEndpoint  = https://host:port
ProtocolType       = protobuf
```

- `TransportType` is absent-means-`pipe`, so a driver key that omits it
  selects pipe.
- `ProtocolType` stays required and `protobuf` for both transports. The
  serializer is the same; only the message channel differs.
- `SidecarCommand` becomes conditional, not optional: it is required for
  `TransportType=pipe` and must be absent for `TransportType=grpc`. A remote
  configuration that also names a command is rejected rather than silently
  launching a local process, so an operator cannot confuse a local and a
  remote deployment.
- `ipc.mode` is not a configuration key. It was required for
  `TransportType=pipe` when this decision landed and was removed afterwards;
  unknown registry values are ignored. `IpcTimeoutMs` applies to both: it is
  the per-request deadline in either transport.
- Configuration comes only from the driver key (decision 1a). The
  `driver.properties` files and the `FLEX_ODBC_CONFIG` override no longer
  exist.

### 1a. The ODBCINST.INI driver key is the only configuration source

The resolved driver key is the sole production configuration source. There is
no `driver.properties`, no `FLEX_ODBC_CONFIG`, and no property-file parser.
Every former property key is a string value (`REG_SZ`, or `REG_EXPAND_SZ`
with `%VAR%` references expanded) under that key:

| Registry value | Former property key |
|---|---|
| `SidecarCommand` | `implementation.cmd` |
| `ProtocolType` | `protocol.type` |
| `TransportType` | `transport.type` |
| `TransportEndpoint` | `transport.endpoint` |
| `TransportTlsCa` | `transport.tls.ca` |
| `TransportTlsCert` | `transport.tls.cert` |
| `TransportTlsKey` | `transport.tls.key` |
| `TransportTlsServerName` | `transport.tls.server_name` |
| `TransportTokenFile` | `transport.token.file` |
| `IpcTimeoutMs` | `ipc.timeout.ms` |
| `SetupSchema` | `setup.schema` |
| `SetupProvider` | `setup.provider` |

- The four pre-existing registry values (`SidecarCommand`, `ProtocolType`,
  `SetupSchema`, `SetupProvider`) keep their names.
- The base is `HKLM\SOFTWARE\ODBC\ODBCINST.INI` in the 64-bit view. A
  test/deployment override, `FLEX_ODBC_ODBCINST_ROOT`, names a registry path
  relative to `HKCU` and is used only by the test tiers; production never sets
  it. It mirrors `FLEX_ODBC_ODBCINI_ROOT` and needs no elevation.
- Relative `SidecarCommand` programs and TLS/token material paths resolve
  against the DLL directory, since no property file supplies a directory.
  The process CWD is never used.
- Secret material stays in files: `TransportTokenFile` and the TLS values are
  paths. A literal token or an environment-variable token name is not a
  registry value (ADR 0008 decision 3).

The shape of the new keys is decided here. Parsing, validation, and the
`implementation.cmd`/spawn conditionality landed in `7-transport-config`
(#176): a `grpc` configuration now validates and allocates a host-only
environment that stores `IM001` and never spawns a process.

Rejected alternative: `ipc.mode=grpc`. It contradicts ADR 0002 §7 and D12 and
conflates two different things, the channel type and the pipe's read/write
mode. A selector that names the transport is clearer, and the pipe-only
`ipc.mode` key was later removed entirely.

Rejected alternative: a URL accepted in `implementation.cmd`. It keeps a
mandatory executable-shaped key, makes the deployment kind implicit in the
value, and gives the host no explicit point at which to require authentication
material.

### 2. The message is the protocol contract; the frame prefix is pipe-only

There are two layers, and the ADR fixes which one is normative:

- **Protocol contract:** the `Request` / `Response` protobuf envelope at
  `PROTOCOL_VERSION = 1`, one envelope per operation. This is what a sidecar
  must implement in any language.
- **Pipe framing:** the 4-byte little-endian length prefix and the 64 MiB
  bound in `sdk/src/ipc/frame.rs`. This is a property of the pipe transport
  and is already private to it (the seam is message-level after
  `7-transport-seam`).

A gRPC transport maps one `Request` to one unary RPC and returns one
`Response`:

```proto
// Defined in proto/service.proto.
service Sidecar {
  rpc Call(Request) returns (Response);
}
```

Every operation, including the out-of-band cancel, is one `Request` /
`Response` envelope and one unary `Call`; a cancel is a second, concurrent
`Call` carrying the `cancel` body. Whether the server implements that by
cancelling the data RPC is an implementation detail, not a protocol change.

- HTTP/2 supplies message framing, so the 4-byte prefix is not carried over
  gRPC. The host must not wrap the pipe frame in an opaque `bytes` field:
  double framing duplicates the codec, pays a length prefix plus a gRPC
  length, and hides message boundaries from the transport that already has
  them.
- The service imports the same `proto/*.proto` messages; there is no second
  envelope and no second schema. `PROTOCOL_VERSION` stays 1.
- The transport enforces the existing bound (64 MiB) as its maximum message
  size, so a hostile or broken peer still cannot force an arbitrary
  allocation.
- The RPCs stay unary. Fetch remains host-driven and pull/unary (ADR 0002
  §6); gRPC server streaming and background row push are not adopted.
- A sidecar SDK for gRPC receives a decoded `Request` and returns a decoded
  `Response`. The pipe framing codec is not part of that surface, which is
  the point of G5: a new transport must not fork the codec.

The shared frame conformance vector is landed and describes only the pipe
codec: the same length, endianness, empty-frame, 64 MiB oversize, and
truncated-frame cases in the host and all three samples. It does not become
the gRPC conformance contract; the gRPC contract is the envelope and its
dispatch semantics.

### 3. Session fate on timeout: cancel the request, keep the session

For a transport with native deadlines and cancellation, a missed
`ipc.timeout.ms` deadline cancels the in-flight RPC and reports the existing
transport-failure SQLSTATE: `08001` when the timed-out request was
establishing the environment or a connection, `08S01` when it interrupted an
operation on an established connection (ADR 0002 §2, unchanged).

It does not kill the session:

- ADR 0002 §2's kill-and-reap rule exists because the pipe cannot interrupt a
  synchronous `read_exact`. `SessionAbort` was introduced by
  `7-transport-deadline` exactly so the seam can express "unblock `recv`"
  without prescribing a process kill.
- The gRPC `SessionAbort` cancels the in-flight call (and any cancel call)
  through its deadline or cancellation token. That unblocks `recv`, which is
  the seam's contract, and leaves the channel and the environment's other
  protocol state intact.
- The session is marked dead only on an unrecoverable transport failure: the
  channel closed, authentication or authorization failed, the protocol
  version is unsupported, or the reply is malformed. Later calls then fail
  fast without blocking, exactly as a dead pipe sidecar does today.
- The seam contract is what bounds this: `SessionAbort` MUST unblock an
  in-progress `recv`, and the gRPC implementation enqueues an `Aborted`
  sentinel before returning, so `recv` returns synchronously and no
  grace-period watchdog is needed (ADR 0008 §6).

This is a deliberate, recorded difference from the pipe: a timeout loses the
request, not the session. The `Session` dispatch state machine carries over
unchanged, but the gRPC composition must not call the pipe's
`abort_session` policy (which sets `dead` and clears every waiter) on a
per-request timeout. Splitting per-request abort from session death is part of
the gRPC implementation; the landed `SessionTransport` / `SessionAbort` seam
is what makes it expressible without forking the dispatcher.

Cancel keeps its existing protocol semantics: capability-negotiated by
`HelloResponse.supports_cancel`, `HYC00` when the sidecar does not advertise
it, `HY008` on the original call when the cancel wins, and no cancel frame to
a sidecar that did not advertise support. A transport may implement the cancel
as a second unary RPC or as RPC cancellation, but the observable ODBC
behavior and the `CancelRequest`/`CancelResponse` contract do not change.

### 4. Trust boundary and security model

stdin/stdout is private to the parent-child relationship. A network endpoint
is not. The security model is part of the transport, not an optional layer:

- **The host is always the client.** The driver never listens. The sidecar
  owns the listener and its configuration. The host connects to
  `TransportEndpoint` at `SQLAllocHandle(ENV)`.
- **No anonymous mode.** Every call is authenticated before it is dispatched:
  TLS completes before the first request (with mutual TLS when a client
  certificate is configured), and a bearer token, when configured, accompanies
  every call and is validated before dispatch.
  A `hello` or `alloc_env` request is never processed on an unauthenticated
  channel. A failed authentication is a transport failure: the environment is
  returned without a session and records the failure for the connect
  entrypoints, as an unusable configuration does today.
- **Local (same-host) endpoints.** A loopback listener is reachable by any
  local process, including other users unless the platform restricts it.
  Local deployments use mTLS, or a per-spawn bearer token delivered to the
  sidecar privately (an inherited handle or a restricted-ACL channel), not a
  token passed only through the general environment block: an environment
  value is readable by same-user processes.
- **Remote endpoints.** TLS 1.2 or later (1.3 preferred) with a server
  certificate the host validates against its configured trust roots, and
  mutual TLS so the sidecar authenticates the host. Plaintext and
  unauthenticated TLS are not accepted modes. Certificate provisioning and
  rotation are deployment concerns; the ADR requires the capabilities, not a
  provisioning UI.
- **Authorization.** The sidecar authorizes who may submit SQL and use its
  stored DSN, UID, and PWD. The sidecar holds credentials and returns row
  data, so encryption in transit, replay protection, and credential storage
  are all in the threat model.
- **Bounded input.** The 64 MiB message bound, request deadlines, and
  malformed-response handling apply to a remote peer exactly as they do to a
  pipe. Authentication failures and malformed messages count as transport
  failures; they never reach the ODBC layer as data.
- **Logging.** Sidecars log to stderr, never to the protocol channel. A gRPC
  server does not write protocol bytes to stdout.

Explicitly out of this ADR: certificate management UI, token provisioning
mechanics for a particular deployment, a policy language, and remote
audit-log shipping. ADR 0008 fixes the client-side property keys,
material shapes, endpoint scheme rules, auth-failure SQLSTATEs, and the
abort/recv guarantee for the model above.

### 4a. Server-side authorization decision point

Authentication answers "may this channel call the sidecar"; authorization
answers "may this authenticated caller make this request". The host never
authorizes: it authenticates to the sidecar and forwards the ODBC request. The
server SDKs expose one decision point in the dispatch path, after transport
authentication and before the application session sees the request.

- **Identity.** The decision point receives the authenticated identity the
  listener established: `method` (`bearer_token`, `mutual_tls`, or both) and
  the listener's configured `principal` (CLI `--principal`, default
  `sidecar`). A bearer token is a shared secret and a client CA admits any
  certificate it signed, so v1 identifies the listener's authenticated client
  population, not an individual caller. Deployments that need per-caller
  identity run one listener per principal. Per-certificate subject identity is
  not adopted in v1.
- **Request context.** The decision point receives the generated `Operation`
  enum (one variant per `Request.body` oneof entry, with the frozen
  `driver.proto` entry name available through `as_str`), the connection and
  statement ids when the request carries them, and, for `connect` only, the
  redacted connection string (ADR 0009 decision 4: secret segments are removed
  before the wire). The text is the data-source context; it is passed to the
  in-process policy, never logged, and its `Debug` renders `Some("<redacted>")`
  so a policy that logs the context cannot print it. Later calls carry ids
  because the data source was decided at `connect`.
- **Governed and exempt requests.** The decision point governs `connect`,
  `prepare`, `execute`, `exec_direct`, `fetch`, `get_info`, the catalog
  requests, `describe_param`, `set_attribute`, `get_attribute`,
  `refresh_auth`, `set_pos`, `more_results`, and `enumerate`. Session
  lifecycle, teardown, and control entries are always dispatched so a deny can
  never strand a session: `hello`, `alloc_env`, `free_env`, `alloc_connect`,
  `set_env_attr`, `disconnect`, `free_connect`, `free_stmt`, `free_cursor`,
  `auth_config`, and `cancel`. The classification is generated from the
  `Request.body` oneof and exhaustive — every `Request` body variant is governed
  or exempt, with no catch-all — and a request with no body, or an unclassified
  body, is rejected with gRPC `InvalidArgument` when a policy is configured
  (without a policy it dispatches as before). The C# and Java dispatchers are
  exhaustive over the same oneof.
- **Denial.** A deny synthesizes the request's ordinary reply shape
  (`OperationResponse` for `connect`, `prepare`, `execute`, `exec_direct`,
  `fetch`, the catalog requests, `set_pos`, and `more_results`;
  `GetInfoResponse`, `DescribeParamResponse`, `AttributeResponse`,
  `RefreshAuthResponse` for `refresh_auth`, and `EnumerateResponse` with
  `supported = true` and no items for `enumerate`) with
  `success = false`, `status = ERROR` where the message has one,
  `sql_state = "42000"`, and a fixed message
  (`Request denied by the server authorization policy`). The policy's reason is
  audit-only and never crosses the wire. `42000` is the ODBC "syntax error or
  access violation" state. `28000` is not used: it is the credential and
  authorization-specification rejection, and the host treats it as an OAuth2
  access-token rejection (cache eviction and refresh), so a policy denial must
  not reuse it. The denial adds no proto field, no capability bit, and no host
  change; the host forwards `42000` like any sidecar SQLSTATE.
- **Audit.** With a policy configured, the server SDK writes one stderr line
  per decision (allow and deny):
  `<prefix> authorization decision=<allow|deny> principal=<name>
  method=<method> operation=<name> connection_id=<id|-> statement_id=<id|->
  reason=<text|->`, where `<prefix>` is `flex-odbc-server`, `csharp-sidecar`,
  or `java-sidecar`. It never contains the bearer token, the `authorization`
  metadata value, PEM or key bytes, the connection string, or any credential
  value. Principal and reason are sanitized (control characters replaced,
  length bounded) and the reason is operator-supplied. Without a policy there
  is no per-call audit line and every governed request is allowed, preserving
  the pre-authorization behavior.
- **Policy contract.** A policy is synchronous, in-process, and must be cheap
  and non-blocking; an external policy decision service is out of scope. The
  SDK ships no allow-list language, role model, or configuration file.

**Amendment (2026-12-18).** The request context carries the generated
`Operation` enum rather than a string operation name; the classification is
generated from the proto oneof and exhaustive, and the C# and Java dispatchers
are exhaustive over the same oneof.

Remote audit-log shipping remains operator-owned and outside this repository.

### 5. One environment, one session, one channel

The ODBC ownership model does not change. An environment owns exactly one
sidecar session today (`Environment.sidecar`, an `Arc<Sidecar>`), all
connections share it, and one data request is outstanding at a time.

For gRPC:

- `SQLAllocHandle(ENV)` opens one channel to `TransportEndpoint` and runs the
  existing `hello` → `alloc_env` handshake on it. The channel plus the
  server-side `alloc_env` scope is the environment's session. Connections
  under that environment share the channel exactly as they share the pipe
  today.
- Channels are not pooled or shared across ODBC environments. Sharing would
  cross the lifetime boundary (`free_env` must release exactly one session)
  and would share credentials between DSNs that may use different UID/PWD.
- `SQLDisconnect` leaves the session up (unchanged). `SQLFreeHandle(ENV)`
  sends `free_env` when the channel is open, then closes it. There is no Job
  Object or child to reap; closing the channel and dropping the client is the
  equivalent.
- The host closes an idle channel and transparently re-establishes it. When no
  request is in flight (data, cancel, or auth refresh) and no connection under
  the environment is connected, the environment's idle thread closes the
  channel after `TransportIdleTimeoutMs`. The value is a `REG_SZ` (or
  `REG_EXPAND_SZ`) decimal millisecond count read once at
  `SQLAllocHandle(ENV)`: absent or empty is
  300000 (300 s, matching the server SDKs' default), `0` disables the close,
  and an unusable value is the existing present-but-unusable configuration
  (`IM001` at a connect entrypoint). An idle close sends no `free_env`; the
  server session ends with the channel.
- The next sidecar-backed call reopens the channel, reruns `hello` →
  `alloc_env` with the retained plan, and re-allocates the server-side
  connection for every disconnected DBC before the caller's frame is built.
  Environment and connection handles stay valid across the cycle. A request
  body that embeds a connection id is built after the channel is acquired, so
  it carries the id the reopened session assigned, never one from the closed
  session. One channel and one data slot per environment are unchanged, and
  the close cannot run while a request is in flight or a connection is
  connected.
- A channel closed by the server, or lost to a transport failure, is not
  reopened; later calls fail fast and a new environment is how the application
  re-establishes a session. ODBC reconnect semantics are otherwise unchanged.
- Per-environment serialization stays (ADR 0002 §1). HTTP/2 can multiplex, but
  relaxing the one-data-request slot changes the in-flight and cancel model
  and is a separate decision; it is out of scope here.
- The server may serve many environments on one listener. Session identity is
  the server-side `alloc_env` scope, not the listening port; the channel is
  the client-side boundary.
- `HelloRequest` / `HelloResponse` version negotiation and
  `supports_cancel` carry over unchanged. The transport must not assume cancel
  support because it happens to have cancellation primitives.

### 6. gRPC is the only transport

The pipe transport is removed. Every registered driver key names a TLS
endpoint and a protocol:

```text
TransportEndpoint  = https://host:port   # required
ProtocolType       = protobuf            # required, case-insensitive
TransportTlsCa / TransportTlsCert / TransportTlsKey / TransportTlsServerName
TransportTokenFile                       # optional authentication material
```

- `TransportType`, `SidecarCommand`, and `IpcTimeoutMs` are not configuration
  keys. A stale value is unknown and ignored.
- A missing or unparseable `TransportEndpoint`, or a missing or non-`protobuf`
  `ProtocolType`, is a present-but-unusable configuration: the environment is
  host-only and the connect entrypoints report `IM001`.
- `sdk/src/ipc/frame.rs`, `sdk/src/ipc/pipe.rs`, `sdk/src/supervisor.rs`, the
  `ProcessSupervisor`, the sidecar Job Object path, and `Sidecar::spawn` are
  deleted. The setup-provider Job Object remains (`platform.rs`), because the
  setup provider is still a spawned process. The `grpc` Cargo feature is
  deleted; tonic is always built.
- There is no local-process production mode. Loopback endpoints are still
  authenticated (decision 4).
- The version-1 envelope, the unary `Sidecar.Call` service, the 64 MiB bound,
  and the session/deadline/cancel semantics in decisions 3 and 5 are unchanged.

### 7. Request deadlines come from the ODBC timeout attributes

`IpcTimeoutMs` is retired; each request carries the deadline its ODBC attribute
defines, in seconds, and `0` means no deadline exactly as the reference states.

| Operation | Deadline source | Expiry SQLSTATE |
|---|---|---|
| `hello` + `alloc_env` at `SQLAllocHandle(ENV)` | No DBC exists, so no attribute applies: a fixed host constant, 30 s | `08001` on the host-only environment |
| Connect and authentication (`SQLConnect`, `SQLDriverConnect`) | DBC `SQL_ATTR_LOGIN_TIMEOUT` | `HYT00` on the DBC |
| Prepare and execution (`SQLPrepare`, `SQLExecDirect`, `SQLExecute`, and every fetch entrypoint) | statement `SQL_ATTR_QUERY_TIMEOUT` | `HYT00` on the statement |
| Catalog, info, and describe requests | DBC `SQL_ATTR_CONNECTION_TIMEOUT` | `HYT01` on the calling handle |
| Best-effort teardown (`disconnect`, `free_connect`, `free_stmt`, `free_env`) | DBC `SQL_ATTR_CONNECTION_TIMEOUT`; the env default for `free_env` | Ignored, as today |
| Cancel acknowledgement | The deadline of the targeted operation | `08001`, as today |

The reference decides the split: `SQLExecDirect` and `SQLDriverConnect` map a
query and login timeout to `HYT00` and a connection timeout to `HYT01`, and
`SQLSetConnectAttr` defines `SQL_ATTR_CONNECTION_TIMEOUT` for requests "not
associated with query execution or login". `SQL_ATTR_QUERY_TIMEOUT` accepts
every nonnegative value and reads it back; there is no data-source minimum or
maximum, so no `01S02` substitution is defined.

A missed attribute deadline cancels the in-flight RPC and loses the request,
not the session (decision 3). It is not an unrecoverable transport failure;
`08001`/`08S01` remain for a closed channel, a failed authentication, an
unsupported protocol version, or a malformed reply. The environment handshake
has no DBC and therefore no attribute, so its 30 s host constant is
implementation-defined and its expiry follows the establish-time rule: the
environment is returned host-only with `08001` stored for the connect
entrypoints. A `0` attribute waits without an ODBC deadline; the host does not
substitute a private default for the attribute.

That does not mean a call can wait forever. A separate transport-liveness
backstop, `TransportMaxCallMs` (absent, empty, or `0` is 300000 ms; a positive
value overrides it), bounds an operation whose ODBC deadline is absent. The
operation computes one absolute instant at entry — the attribute deadline, or
now plus the backstop — and uses it for the slot wait, the reopen wait, the
response wait, the refresh and retry stages, and the cancel acknowledgement.
Expiry returns the operation's existing timeout mapping (`HYT00`, `HYT01`, or
`08001` on the establish path) and names the configured period; it introduces
no new error class. The backstop is a transport setting beside
`TransportIdleTimeoutMs`, not an ODBC attribute, so it does not change what a
`0` attribute means to the application. The client also applies HTTP/2
keepalive (30 s ping interval, 10 s ping timeout, pings while idle) and a 60 s
TCP keepalive on every endpoint, so a half-open peer is detected rather than
held open by the backstop alone.

## Alternatives considered

- **`ipc.mode=grpc`.** Rejected in decision 1: conflates transport selection
  with the pipe's mode and contradicts ADR 0002 §7 / D12.
- **Carry the length-prefixed frame inside a gRPC `bytes` field.** Rejected in
  decision 2: double framing, a forked codec, and worse cancellation and
  message-bound behavior.
- **Keep kill-and-reap as the timeout policy.** Rejected in decision 3: there
  is no child, and one slow RPC must not destroy every connection under the
  environment.
- **Mark the session dead on every timeout.** Rejected for the same reason;
  only an unrecoverable transport failure kills the session.
- **One channel shared by all environments.** Rejected in decision 5:
  lifetime and credential boundaries.
- **Anonymous loopback, with authentication only for remote.** Rejected in
  decision 4: loopback is not a security boundary against local processes.
- **Server streaming or background fetch.** Out of scope; contradicts the
  pull/unary fetch contract (ADR 0002 §6).
- **Implement gRPC now.** Not implemented; the Phase 7 queue carries it as a
  later task with its own sidecar SDK and authentication work.

## Consequences and risks

- A new config selector and conditional `implementation.cmd` landed in
  `7-transport-config` (#176); a `grpc` configuration now parses, validates,
  and allocates a host-only environment reporting `IM001`.
- A gRPC sidecar SDK surface (server, authentication, session scope) is larger
  than the pipe surface; each language that wants a remote sidecar implements
  it. The pipe samples keep their framing codec and share a frame conformance
  vector instead.
- TLS and certificate deployment become operational requirements for a
  remote endpoint.
- No Job Object: the sidecar owns server-side session cleanup on channel
  close, and abandoned sessions need a server-side idle policy.
- A hung backend no longer forces a host-side process kill; the server must
  honor cancellation for the per-request timeout to unblock the host.
- Per-request abort versus session death is a policy split inside the gRPC
  composition; the `Session` dispatcher itself is reused unchanged.
- The pipe wire format and `PROTOCOL_VERSION = 1` are unchanged, so this ADR
  has no effect on existing captures, tests, or sidecars.

## Implementation status

- **Prerequisites, landed:** `7-transport-seam` (#163, message-level
  `SessionTransport` and removal of the stale socket comment), `7-transport-deadline`
  (#170, deadline/abort through the seam), `7-session-supervisor` (#172,
  transport-agnostic `Session`), and `7-process-supervisor` (#173,
  `ProcessSupervisor` composed under `Sidecar`).
- **Config and framing, landed:** `7-transport-config` (#176, G4:
  `transport.type`, conditional `implementation.cmd`, docs) and
  `7-frame-conformance-vector` (G5 part 1, host and Rust sample, #178) with its
  C#/Java part `7-frame-vector-csharp-java` (G5 part 2, #179).
- **Service definition, landed (`7-grpc-service-definition`):**
  `proto/service.proto` defines the single unary `Sidecar.Call(Request)`
  binding over the same envelope. Tonic is always compiled; the Rust binding
  reuses the crate's `Request`/`Response` through `extern_path`, and the C#
  (`Grpc.Tools`) and Java (`protoc-gen-grpc-java`) sample hooks generate the
  stubs. No envelope field or `PROTOCOL_VERSION` changed.
- **Transport client, landed (`7-grpc-transport-client`):**
  `sdk/src/ipc/grpc.rs` implements the blocking `SessionTransport` over the
  unary `Sidecar.Call`: one process-wide tokio runtime, one unary task per
  request, the 64 MiB encode/decode bound, explicit tonic-status to `IpcError`
  mapping, abort cancelling in-flight calls and unblocking `recv`, and
  fail-fast after an unrecoverable transport failure. Its tests run in the
  default build: `cargo test -p flex-odbc --lib`.
- **Session composition, landed (`7-grpc-session-composition`):**
  `Sidecar::connect_grpc` opens one channel to `transport.endpoint` and reuses
  `Session` dispatch unchanged. `alloc_env` shares the `hello` → `alloc_env`
  handshake and capacity negotiation. A missed deadline cancels the in-flight
  RPC and keeps the session alive (decision 3); `SessionAbort::close` is the
  terminal action that unblocks the reader so teardown joins without detaching
  a thread. Slice 4 removed the pipe and the feature gate, so `connect_grpc` is
  the only constructor and tonic is always built.
- **Server SDK (Rust), landed (`7-grpc-server-sdk-rust`):**
  `crates/flex-odbc-server` provides a TLS-only listener, bearer-token and/or
  mutual-TLS authentication before dispatch, one application session per
  accepted channel, cancel interception that reports `HY008` on the cancelled
  call, the 64 MiB message bound, a bounded idle close, exactly-once session
  cleanup, and stderr-only logging. The Rust sample serves its unchanged
  `CsvBackend` + `RequestRouter` through it.
- **End-to-end conformance, landed (`7-grpc-conformance`):**
  `test-harness/tests/grpc_conformance.rs` starts an in-process TLS server with
  minted PKI and drives the same `DriverApi` lifecycle, query, and
  function-replay tiers over the remote transport, including the
  `transport_applied_fate` host rule: a missed deadline loses the request, not
  the session. The harness CLI's `--sidecar` path starts each command as a gRPC
  server and runs the lifecycle and golden tiers against the in-process CSV
  session, and the DLL query tier step in the CI `test` job keeps the tier
  green.
- **Server SDKs (C# and Java), landed
  (`7-grpc-server-sdks-csharp-java`):** each sample serves the same unary
  `Sidecar.Call` over a TLS-only listener with bearer-token and/or mutual-TLS
  authentication before dispatch, one application session per accepted
  channel, cancel interception with `HY008` on the cancelled call, the 64 MiB
  message bound, a bounded idle close, exactly-once session cleanup, and
  stderr-only logging. The C# sample uses Kestrel/ASP.NET Core gRPC and the
  Java sample `NettyServerBuilder`; both keep their unchanged
  `RequestRouter`/backend and expose the same TLS/token flag surface as the
  Rust sample. A minimal handshake/`alloc_env`/`free_env` conformance run per
  language is in each sample's test suite.
- **Authorization decision point, landed
  (`7-grpc-authorization-policy`):** the Rust, C#, and Java server SDKs expose
  the §4a policy hook over the listener identity and request context, deny a
  governed request with SQLSTATE `42000` in its ordinary reply shape, and
  render a fixed, sanitized stderr audit line per decision. Lifecycle,
  teardown, and cancel entries stay exempt; there is no proto field, capability
  bit, or host change. The contract and cases are in
  `docs/test-specs/phase-7/authorization-policy.md`.
- **Deployment guide, documented (`7-grpc-deployment-docs`):**
  [docs/grpc-deployment.md](../grpc-deployment.md) is the operator reference:
  the gRPC-only build, property keys, loopback mTLS/token and remote mTLS
  examples, endpoint and trust-root rules, authentication-material
  provisioning, the `IM001`/`08001`/`08S01` mapping, timeouts and session
  fate, the server idle policy, and verification.
- **gRPC-only, landed:** decisions 6 and 7 are implemented. The ordered slices
  in `docs/test-specs/phase-7/grpc-only-transport.md` landed through the slice-4
  pipe flip: attribute-derived deadlines, the gRPC fixture infrastructure, the
  pipe removal and grammar flip, and the removal of the `grpc` feature. The
  slice-5 current-facing documentation pass remains; it is recorded in
  `docs/deferred.md` and `docs/architecture/doc-code-audit.md`.
- **Host idle close and transparent reopen, landed
  (`7-grpc-idle-reuse`):** the environment channel closes after
  `TransportIdleTimeoutMs` with no request in flight and no connected
  connection, and the next sidecar-backed call reopens it, reruns the
  handshake, and re-allocates the disconnected connections (decision 5). The
  coverage is `test-harness/tests/grpc_idle_reuse.rs` per
  `docs/test-specs/phase-7/grpc-idle-reuse.md`; there is no wire change.
- **Transport runtime and liveness, landed (`10-transport-runtime`):** one
  process-wide four-worker tokio runtime (`flex-odbc-grpc`) serves every
  channel. A transport close aborts its dispatch task and drops the channel, so
  the peer observes the close; the runtime is never shut down and a later
  transport reuses it. Every endpoint applies the HTTP/2 and TCP keepalive
  above, and `TransportMaxCallMs` bounds an operation with no ODBC deadline
  (decision 7). The module is pinned with
  `GetModuleHandleExW(FROM_ADDRESS | PIN)` before the first runtime, launcher,
  or presenter thread, so a thread that outlives the DLL cannot execute
  unmapped code. A panic in a spawned call task removes its in-flight entry and
  reports one per-request `HY000`; the session stays usable.
- **Server resource bounds, landed (`10-server-resource-bounds`):** the Rust
  server SDK rejects a non-v1 envelope with `FailedPrecondition`, allows at
  most one `hello` per channel, creates sessions lazily after authentication
  under `max_connections`, applies `max_concurrent_streams`,
  `concurrency_limit_per_connection`, and TCP/HTTP2 keepalive to the tonic
  builder, reaps a connected session after `connected_idle_timeout` without
  busy-polling, and bounds each call by `call_timeout` (default 300 seconds,
  zero disables), answering `HYT00` in the envelope reply. The server does not
  parse the incoming `grpc-timeout` header; tonic's `GrpcTimeout` layer keeps
  enforcing it unchanged. The TLS configuration and `ServerConfig` are shared
  across connections. The contract is
  `docs/test-specs/phase-10/server-resource-bounds.md`.
- **Not implemented:** deployment automation. There is no remote endpoint
  provisioning, certificate rotation, or token-provisioning automation, and no
  full cross-language conformance matrix beyond the minimal handshake path.
  The server SDKs' bounded idle close remains the server-side session policy.
  This ADR records the decisions they must follow; it does not implement them.
  The authentication-material contract is recorded in ADR 0008.
