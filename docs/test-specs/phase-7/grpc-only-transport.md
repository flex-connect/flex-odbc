# gRPC-only transport

- **Queue task:** `7-grpc-only-transport` (Phase 7)
- **Status:** frozen contract; implementation split into ordered slices and
  blocked as one PR
- **Reference:** [SQLSetStmtAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17),
  [SQLSetConnectAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17),
  [SQLExecDirect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17),
  [SQLDriverConnect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17)
- **ADRs:** ADR 0007 decisions 6 and 7 (this task amends them); ADR 0002 §2
  and §7 are superseded for the pipe
- **No SQL Server capture.** This task changes the transport, not ODBC result
  behavior; the function baselines are unchanged.

## 1. Goal

Make the gRPC transport the only sidecar transport. Remove the pipe transport,
its frame codec, its process supervisor, and its configuration surface, and
build tonic unconditionally. Keep the version-1 `Request`/`Response` envelope
over the unary `Sidecar.Call` RPC, the ADR 0007 session/deadline/cancel
semantics, and the 64 MiB message bound.

The ODBC surface does not change: the same entrypoints, SQLSTATEs, and
captures remain valid. Only the channel and the source of request deadlines
change.

## 2. Current state

- `sdk/src/ipc/frame.rs` and `sdk/src/ipc/pipe.rs` are the pipe codec and
  transport; `sdk/src/supervisor.rs` owns the `ProcessSupervisor`, the per-
  environment Job Object, and child reaping; `Sidecar::spawn` composes them.
- `sdk/src/ipc/grpc.rs` implements the blocking transport, and
  `Sidecar::connect_grpc` composes it, both behind the `flex-odbc` `grpc`
  feature. A default build compiles no tonic and a `grpc` configuration stores
  `IM001`.
- `sdk/src/config.rs` selects `TransportType = pipe|grpc` (absent means pipe)
  and reads `SidecarCommand`, `ProtocolType`, `TransportEndpoint`, the TLS and
  token paths, and `IpcTimeoutMs` (default 30000, `0` disables).
- Every request shares one per-environment deadline set at `Sidecar`
  construction from `IpcTimeoutMs`; `SQL_ATTR_LOGIN_TIMEOUT`,
  `SQL_ATTR_CONNECTION_TIMEOUT`, and `SQL_ATTR_QUERY_TIMEOUT` are stored but do
  not set deadlines, and `SQL_ATTR_QUERY_TIMEOUT` accepts only `0` (any other
  value is `HYC00`).
- The test tiers are pipe fixtures: `test-harness` `SidecarConfig` writes a
  driver key with `SidecarCommand` naming the mock executable (40 test files
  use it), `sdk/abi-tests` loads the DLL against the same mock, and
  `scripts/test.ps1` runs the replay and query tiers against the Rust, C#, and
  Java samples' pipe modes. The samples already implement a TLS-only `--grpc`
  server mode, and `test-harness` has an in-process `--grpc` path, but neither
  is the default tier.

## 3. Normative decisions

### 3.1 gRPC is the only transport and the only registry grammar

Every driver key that loads must name an endpoint and a protocol:

```text
TransportEndpoint  = https://host:port   # required
ProtocolType       = protobuf            # required, case-insensitive
TransportTlsCa / TransportTlsCert / TransportTlsKey / TransportTlsServerName
TransportTokenFile                       # optional authentication material
```

- `TransportType`, `SidecarCommand`, and `IpcTimeoutMs` are not configuration
  keys. An unknown registry value, including a stale `TransportType` or
  `SidecarCommand`, is ignored, as unknown keys already are.
- A missing `TransportEndpoint`, a missing or non-`protobuf` `ProtocolType`, or
  a `TransportEndpoint` that does not parse is a present-but-unusable
  configuration: the environment is host-only and the connect entrypoints
  report `IM001`, as they do for the current gRPC validation failures.
- TLS is mandatory (ADR 0007 decision 4 and ADR 0008). There is no plaintext
  production mode and no local-process spawn.
- The `grpc` Cargo feature is deleted. `flex-odbc`, `flex-odbc-proto`, and
  `flex-odbc-server` build their gRPC surfaces unconditionally.

### 3.2 Request deadlines come from ODBC attributes

`IpcTimeoutMs` is retired. Each request carries the deadline its ODBC
attribute defines, in seconds; `0` means no deadline, exactly as the reference
states for `SQL_ATTR_LOGIN_TIMEOUT`, `SQL_ATTR_QUERY_TIMEOUT`, and
`SQL_ATTR_CONNECTION_TIMEOUT`.

| Operation | Deadline source | Expiry SQLSTATE |
|---|---|---|
| `hello` + `alloc_env` at `SQLAllocHandle(ENV)` | No DBC exists, so no attribute applies: a fixed host constant, 30 s | `08001` recorded on the host-only environment |
| `SQLConnect` / `SQLDriverConnect` (connect and auth exchange) | DBC `SQL_ATTR_LOGIN_TIMEOUT` | `HYT00` on the DBC |
| `SQLPrepare`, `SQLExecDirect`, `SQLExecute`, `SQLFetch`, `SQLFetchScroll`, `SQLExtendedFetch` | statement `SQL_ATTR_QUERY_TIMEOUT` | `HYT00` on the statement |
| Catalog and info requests (`SQLTables`, `SQLColumns`, `SQLPrimaryKeys`, `SQLStatistics`, `SQLSpecialColumns`, `SQLForeignKeys`, `SQLProcedures`, `SQLProcedureColumns`, `SQLTablePrivileges`, `SQLColumnPrivileges`, `SQLGetInfo`, `SQLDescribeParam`) | DBC `SQL_ATTR_CONNECTION_TIMEOUT` | `HYT01` on the calling handle |
| Best-effort teardown (`disconnect`, `free_connect`, `free_stmt`, `free_env`) | The DBC's `SQL_ATTR_CONNECTION_TIMEOUT`; the env default for `free_env` | Ignored, as today |
| Cancel acknowledgement | The deadline of the operation it targets | `08001` for a missed acknowledgement, as today |

Reference basis:

- `SQLExecDirect` lists `HYT00` ("The query timeout period expired before the
  data source returned the result set. The timeout period is set through
  `SQLSetStmtAttr`, `SQL_ATTR_QUERY_TIMEOUT`") and `HYT01` ("The connection
  timeout period expired … set through `SQLSetConnectAttr`,
  `SQL_ATTR_CONNECTION_TIMEOUT`").
- `SQLDriverConnect` lists `HYT00` for `SQL_ATTR_LOGIN_TIMEOUT` and `HYT01` for
  `SQL_ATTR_CONNECTION_TIMEOUT`.
- `SQLSetConnectAttr` defines `SQL_ATTR_CONNECTION_TIMEOUT` as "the number of
  seconds to wait for any request on the connection to complete … not
  associated with query execution or login", which is why catalog and info
  calls use it rather than `SQL_ATTR_QUERY_TIMEOUT`.

Consequences:

- `SQL_ATTR_QUERY_TIMEOUT` must accept every nonnegative value and read it
  back. The driver has no data-source minimum or maximum to substitute, so no
  `01S02` substitution is defined.
- A missed attribute deadline cancels the in-flight RPC and loses the request,
  not the session (ADR 0007 decision 3). It is not an unrecoverable transport
  failure: `08001`/`08S01` remain reserved for a channel that closed,
  authentication that failed, an unsupported protocol version, or a malformed
  reply.
- The environment handshake deadline is host-defined because no DBC, and
  therefore no ODBC timeout attribute, exists at `SQLAllocHandle(ENV)`. Its
  expiry follows the existing establish-time rule (ADR 0008 §5): the
  environment is returned host-only with `08001` stored for the connect
  entrypoints. 30 s matches the retired default and keeps allocation bounded.
- A `0` attribute means the host waits without a deadline. The host does not
  substitute a private default for `0`; that would contradict the reference and
  would make `SQLGetStmtAttr`/`SQLGetConnectAttr` disagree with the wire.

### 3.3 What does not change

- The v1 `Request`/`Response` envelope, `PROTOCOL_VERSION = 1`, and the unary
  `Sidecar.Call` service. No new transport field, no double framing.
- The 64 MiB maximum message size.
- One environment, one session, one channel; per-environment serialization;
  `SQLDisconnect` leaves the session up and `SQLFreeHandle(ENV)` sends
  `free_env` then closes the channel.
- Capability-negotiated cancel (`HelloResponse.supports_cancel`, `HYC00`,
  `HY008`) and the out-of-band single cancel slot.
- Every ODBC result, diagnostic, and capture outside the timeout states above.

## 4. Ordered slices

This task cannot land as one green PR. Removing the pipe from `sdk/` breaks
compilation of the harness, ABI tests, mock, and samples in the same change,
and those fixtures cannot be migrated before the host can connect over gRPC
without the feature gate. The slices below are ordered so each PR leaves the
workspace green. They are sequential, not parallel: they edit the same config,
harness, and script files.

### Slice 1 — freeze the contract (this commit)

Docs only: this spec; ADR 0007 decisions 6 and 7 and status; ADR 0002 §2/§7
amendment notes; a `docs/archive/deferred.md` entry recording the split. No code. The
D3 gate is unchanged and green.

Acceptance: the timeout table above is normative, and the registry grammar is
frozen.

### Slice 2 — attribute-derived deadlines

Retire `IpcTimeoutMs` and derive each request's deadline from the table in
§3.2 on both transports. Add a per-request deadline argument to
`Sidecar::request`/`Session::wait` (or an equivalent per-request deadline
handle), thread it through every `Environment::request` call site, accept
nonzero `SQL_ATTR_QUERY_TIMEOUT`, and map expiry to `HYT00`/`HYT01`/`08001`.
Update `ipc_deadline.rs`, the mock's `hang`/`slow` modes, and the config unit
tests. Pipe keeps its kill-and-reap session fate in this slice; gRPC keeps the
session.

Files: `sdk/src/config.rs`, `sdk/src/session.rs`, `sdk/src/sidecar.rs`,
`sdk/src/odbc/attributes.rs`, `sdk/src/odbc/ffi/{env,connection,statement}.rs`,
`sdk/src/odbc/handles/`, `test-harness/src/lib.rs`,
`test-harness/tests/ipc_deadline.rs`, the mock modes, and the timeout tests in
`sdk/abi-tests`.

Acceptance: a zero attribute waits (no deadline); a nonzero attribute expires
with the reference SQLSTATE; `SQL_ATTR_QUERY_TIMEOUT` round-trips; the gate is
green on both transports.

### Slice 3 — gRPC fixture infrastructure

Make every test tier able to run against gRPC while the pipe still exists:

- Give the mock sidecar a TLS gRPC mode that reuses its request handlers and
  its `MOCK_SIDECAR_*` behavior switches, with the same report and pid-file
  outputs.
- Teach `SidecarConfig` to start the mock over gRPC and write
  `TransportEndpoint` plus TLS material instead of `SidecarCommand`; keep the
  40 call sites unchanged.
- Add the equivalent fixture to `sdk/abi-tests` so the DLL tests can run
  against the gRPC mock.
- Extend the cross-implementation tier so `FLEX_ODBC_CONFORMANCE_SIDECARS`
  entries run in the samples' `--grpc` mode with minted PKI, and make the
  replay/query golden tiers pass over gRPC for all three samples.
- Add the gRPC fixture tiers to `scripts/test.ps1` and CI without removing the
  pipe tiers.
- The test contract for this slice, including the pipe-only exclusions, is
  `docs/test-specs/phase-7/grpc-only-slice3-fixtures.md`.

Acceptance: the full gate, the ABI suite, and all three samples pass over
gRPC; the pipe tiers are still green.

### Slice 4 — flip to gRPC-only

Delete the pipe and its configuration surface:

- Delete `sdk/src/ipc/frame.rs`, `sdk/src/ipc/pipe.rs`, `sdk/src/supervisor.rs`,
  `Sidecar::spawn`, the `ProcessSupervisor`, and the Job Object path; make
  `sdk/src/ipc/grpc.rs` the only transport.
- Apply the §3.1 registry grammar; remove `TransportType`, `SidecarCommand`,
  and the pipe config branches and errors.
- Delete the `grpc` Cargo feature from `flex-odbc`, `flex-odbc-proto`,
  `flex-odbc-server`, `test-harness`, and `samples/rust-sample`; build tonic
  always.
- Switch the harness, ABI tests, mock, scripts, CI, and samples to the gRPC
  fixture as the only mode; remove the samples' pipe transport and `--grpc`
  gate (the gRPC server becomes the default mode), and retire the frame
  conformance vector and its tests.
- Update `scripts/build-sdk.ps1`, `scripts/test.ps1`, `scripts/test-dm.ps1`,
  and `.github/workflows/ci.yml`.

Acceptance: no pipe, frame, supervisor, or `SidecarCommand` reference remains;
a default `cargo build` compiles tonic; the full D3 gate, ABI, DM, and
cross-implementation tiers pass over gRPC only.

### Slice 5 — current-facing documentation

Update `BUILD.md`, `DEVELOPMENT.md`, `README.md`, `docs/developer/grpc-deployment.md`,
`docs/developer/odbc-support.md`, `docs/archive/roadmap.md`, `docs/archive/deferred.md`, ADR 0002/0007
status, `test-harness/README.md`, and the three sample READMEs to describe the
gRPC-only driver. Remove every `TransportType`, `SidecarCommand`,
`IpcTimeoutMs`, pipe, Job Object, and frame-vector reference. The sidecar
developer guide (`7-sidecar-developer-guide`) then writes against this state.

## 5. Blocking rationale

The queue record for `7-grpc-only-transport` is one task, one branch, one PR.
Its own instruction says to split into ordered slices and block the umbrella
when one green PR is not achievable. The measured surface is:

- about 1,600 lines of host pipe/config/transport code plus its unit tests;
- a 5,900-line mock whose I/O loop and 40 harness fixtures assume
  stdin/stdout, plus a 7,000-line ABI export test and its fixture helper;
- three sample implementations whose pipe transports, scripts, and CI jobs
  must be retired; and
- the timeout refactor, which reaches every one of the roughly 40
  `Environment::request` call sites.

That is four sequential PRs. Landing a partial flip would leave `main` red or
leave the dependent guide describing a driver that does not exist. The
umbrella therefore stays blocked until slices 1–5 land; the scheduler should
create one queue task per slice, in order, and remove this task only after
slice 5 is merged.
