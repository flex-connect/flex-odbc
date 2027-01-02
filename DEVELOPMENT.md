# Development guide

How the repository is organised, how the driver is layered, and how the tests are
split. For prerequisites and build commands see [BUILD.md](./BUILD.md); for the
contribution process see [CONTRIBUTING.md](./CONTRIBUTING.md).

## Repository layout

```
Cargo.toml                 workspace (resolver 3, edition 2024)
rust-toolchain.toml        pinned stable toolchain
proto/*.proto              canonical sidecar contract (driver.proto envelope + domain messages)
sdk/                       the driver crate -> flex_odbc.dll
  src/lib.rs               module tree and 64-bit guard
  src/odbc/ffi/            C ABI entrypoints, handle/argument validation, and pointer marshalling
  src/odbc/connect.rs      connection-open orchestration: completion plan, DSN resolution, prompt, forwarded connect
  src/odbc/response.rs     sidecar operation-reply mapping to ODBC return codes and diagnostics
  src/odbc/handles/        registry, environment, connection, statement
  src/odbc/auth.rs         data-source auth: inference, secret sources, wire material, auth-config merge
  src/oauth/               OAuth2 engine: keys/presets, discovery, PKCE, token, cache, HTTP and browser seams
  src/ipc/                 gRPC transport seam (`grpc.rs`): TLS channel, unary `Sidecar.Call`
  src/sidecar.rs           sidecar composition: one gRPC session per environment
  src/session.rs           transport-agnostic dispatch (waiters, slots, in-flight, deadline)
  src/transport.rs         endpoint grammar, loopback classification, TLS/token client plan
  src/secret.rs            redacted, zeroizing secret wrapper
  src/config.rs            driver configuration discovery (ODBCINST.INI + properties) and parsing
  src/setup_engine/        setup engine: property schema, DSN registry, provider contract and process supervision, mode matrix, completion, host validation, provider retry, headless scripted dialog, and the shared dialog model with a thin Win32 adapter (`dialog.rs`)
  src/platform.rs          Windows helpers (module path, command line, registry access)
crates/flex-odbc-proto/    prost-generated protocol types
crates/flex-odbc-server/   Rust gRPC server SDK for sidecars (router, config, authorization, capabilities, sessions)
crates/flex-odbc-test-support/  test-only environment guard shared by the ABI and harness tests
test-harness/              shared harness (lib + CLI) and SDK conformance tests
  tests/                   SDK conformance against the mock sidecar
  src/bin/mock_sidecar.rs  protocol-speaking test double (binary)
  src/bin/stub_setup_provider.rs  out-of-process setup provider test double (binary)
tools/sqlserver-baseline/  captures query and function baselines from SQL Server
tools/client-simulator/ extracts a compact fixture from an ODBC DM trace and
                           replays it against flex-odbc (direct or DM mode)
tools/perf/                flex-odbc-perf benchmark (workspace member; the
                           gate lints it and CI runs its tests; see ADR 0016)
tools/dm-proxy/            dev-only Driver Manager call tracer (standalone
                           workspace; not built by the gate or the MSI; the
                           developer bundle ships its release build)
tools/backlog-dashboard/   local Python scanner and dashboard for the tracking store
sdk/abi-tests/             loads the built DLL and checks the C ABI (SDK)
setup/                     flex_odbc_setup.dll: ConfigDSN/ConfigDSNW over the SDK setup engine, with the Win32 confirmation adapter
samples/                   sidecar samples, each with its own source and tests
  rust-sample/src/         Rust sidecar: library + thin binary (MVC layers)
  csharp-sample/           C# sidecar (src/ and test/)
  java-sample/             Java sidecar (src/main and src/test)
scripts/                   build, test, tool setup, gate, and queue control
config/setup-schema.json   setup dialog schema staged beside the driver
docs/                      documentation tree; audience index in docs/README.md
  README.md                documentation index by audience
  adr/                     architecture decision records (historical)
  archive/                 archived historical docs: old deferred store (deferred/), roadmap, gRPC spike, review playbook, spec-precedence audit, agent-changes, and historical plans (ipc-spine, odbcinst-config, setup-dialog)
  assets/                  diagram assets used by docs
  audits/                  cumulative audit ledgers, one per domain (see audits/README.md)
  <domain>/                git-ignored audit snapshots (*-map.md, *-review.md) stay in their domain folders
  developer/               sidecar implementer guides (sidecar-guide, matrices, deployment, demos, static analysis) and workflow/process guides (ai-assisted-development, queue-lanes, queue-progress, security-review, strategic-direction)
  test-specs/              frozen per-function test specs, grouped by phase
  tracking/                canonical tracking items (items/<YYYY-MM>/<id>.md) and generated items.csv
test-data/                 shared test fixtures: customers.csv, orders.csv, and expected/ captured baselines
  expected/                captured function/query/parameter baselines (JSON) and query result CSVs
installer/                 WiX MSI definition (flex-odbc.wxs), assets, and custom-action crate
fuzz/                      cargo-fuzz targets and corpus for config, protobuf, and SQL-normalization parsers
.github/                   CI workflows, CodeQL config, issue/PR templates, CODEOWNERS, dependabot
.claude/                   agent rulebook and harness configuration
  rules/                   path-scoped rules (ODBC behavior, wire protocol, config, replay fixtures)
  agents/                  subagent prompts (architect, tester, coder, reviewer, triage, audits)
  skills/                  skills (odbc-test-author, audit skills, adr-grill, codeql-triage)
  hooks/                   guard hooks (read guard, worktree isolation, primary-checkout edits)
  commands/                slash commands (queue and audit commands)
  settings.json            shared harness settings
.config/dotnet-tools.json  pinned .NET tool manifest
.vscode/extensions.json    recommended editor extensions
.local/                    untracked local state: queue, gate cache, logs
.worktrees/                untracked git worktrees for queue lanes and ad-hoc agent runs
target/                    untracked Cargo build output
```

Three crate boundaries are deliberate. `crates/flex-odbc-proto` is standalone
because the host, the harness, and the Rust sample all consume the same
generated bindings without depending on the driver crate.
`crates/flex-odbc-test-support` holds test-only helpers, currently the
`EnvGuard` that restores process-global environment variables, shared by the
harness library and the ABI tests without either depending on the other.
`sdk/abi-tests` is a separate workspace member because it tests the built DLL
as an external artifact rather than the Rust API, so it must run after the
driver is built.

### Configuration discovery

`SQLAllocHandle(SQL_HANDLE_ENV)` resolves the sidecar configuration from the
resolved `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` key (64-bit view), which is
the only source. The key is resolved from an explicit driver identifier
(`lpszDriver` or `DRIVER=`) or a DSN's `Driver=` — a registered key name first,
then a matching `Driver` DLL path — and falls back to the constant `flex-odbc`.
Only `HKLM` is read. There is no `FLEX_ODBC_CONFIG`, no `driver.properties`, and
no property-file parser.

The values are strings: `REG_SZ`, or `REG_EXPAND_SZ` with `%VAR%` references
expanded by the host: `ProtocolType`, `TransportEndpoint`, the `TransportTls*`
material paths, `TransportTokenFile`, the `SidecarLaunch*` values, and the
setup-only `SetupSchema`/`SetupProvider`. An empty value (including one that
expands to empty) counts as absent, and any other registry type is
present-but-unusable (`IM001`). The optional setup-only values never satisfy the
connection configuration; a key with no connection values is `IM002`. Material
paths resolve against the DLL directory. Unknown values, including a stale
`TransportType`, `SidecarCommand`, or `IpcTimeoutMs`, are ignored and do not
count. In launch mode only `ProtocolType`, `SidecarLaunchExecutable`,
`SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, and `SidecarIdleTimeoutMs` are
read; the endpoint, material, and transport idle values are ignored.

The loader reads the production `HKLM` base. `FLEX_ODBC_ODBCINST_ROOT` is a
test/deployment override naming a registry path relative to `HKCU`, mirroring
`FLEX_ODBC_ODBCINI_ROOT`; the test tiers create a throwaway
`HKCU\SOFTWARE\FlexOdbcTests\<unique>` key there and delete it on drop.

A discovery failure does not fail `SQLAllocHandle(SQL_HANDLE_ENV)`: the
environment is returned host-only (`SQL_SUCCESS`, no sidecar) with the failure
stored. The four connect entrypoints then report it on the DBC as `IM002` when
no configuration was found (`ConfigError::NotFound`, or an `Io` error with
`ErrorKind::NotFound`) and `IM001` when it was found but is unusable, before DSN
resolution and any request. Failures after a valid load (channel connect,
handshake, `alloc_env`) still return `SQL_ERROR` with details on stderr.

The setup engine persists DSNs with `sdk/src/setup_engine/registry.rs`: user scope
`HKCU\SOFTWARE\ODBC\ODBC.INI`, system scope the `HKLM` counterpart, with
`[ODBC Data Sources]` and `Driver=` bookkeeping. A data source named `Default`
(the reference's default data source specification) is written as a section
but is not listed in `[ODBC Data Sources]`. Its injectable test root
`FLEX_ODBC_ODBCINI_ROOT` maps both scopes beneath a throwaway `HKCU` path. At
`SQLConnect`/`SQLDriverConnect` the host resolves a `DSN=` value from
`HKCU\Software\ODBC\ODBC.INI` and then `HKLM\SOFTWARE\ODBC\ODBC.INI` (explicit
connection-string values win), forwards the merged keyword set, and returns the
canonical completed string in `OutConnectionString` when a DSN resolves. With
no usable DSN the raw input is echoed unchanged. `ConfigDSN` reads the
user/system scope with `SQLGetConfigMode` from the ODBC Installer DLL
(`odbccp32`), not `odbc32`.

### gRPC transport

gRPC over TLS is the only transport (ADR 0007, ADR 0008). It is built
unconditionally; there is no feature gate. Configuration requires
`ProtocolType=protobuf` and `TransportEndpoint=https://host[:port]`, with
optional TLS client material (`TransportTlsCert`/`TransportTlsKey`/
`TransportTlsServerName`) and `TransportTokenFile`. Server trust comes from
the Windows system store outside launch mode; a stale `TransportTlsCa` is
unknown and ignored. Every endpoint needs at least one client credential: a
client certificate and key pair or a token file, or both, for loopback and
remote alike. Launch mode is the exception: the host mints the token and an
ephemeral certificate per spawn, writes them to the child's stdin, and pins the
certificate instead of reading the store. The host opens the TLS channel at
environment allocation, authenticates before `hello`/`alloc_env`, maps local
material defects to host-only `IM001`, establish-time auth failures to `08001`,
and mid-session failures to `08S01`. Per-request deadlines come from the ODBC
attributes (`SQL_ATTR_LOGIN_TIMEOUT`, `SQL_ATTR_QUERY_TIMEOUT`,
`SQL_ATTR_CONNECTION_TIMEOUT`), and the environment handshake is bounded by a
fixed 30-second host constant; a missed deadline cancels the in-flight RPC and
keeps the session. The operator reference is
[docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md).

### Data-source authentication

Data-source authentication (ADR 0009) is host-side and independent of the
transport. `sdk/src/odbc/auth.rs` infers the family from the completed
connection string, resolves its secret source, builds one `AuthMaterial`, and
owns the pre-connect auth-config exchange and merge. `sdk/src/oauth/` is the
OAuth2 engine and the browser/HTTP test seams.

At environment allocation the host records the sidecar's hello capability
bits. On each connect, `sdk/src/odbc/connect.rs` parses the completed
string and infers the family (OAuth2, API key, bearer, Basic, UID-only, or
anonymous, in that precedence). When the sidecar advertises both capability
bits, the host sends `auth_config { connection_id, connection_string }` after
`alloc_connect` and before `connect`; the reply's accepted methods and OAuth2
provider metadata are merged with the explicit application keys. Explicit
values always win, a client secret or token is never taken from the sidecar, an
empty `methods` list means no configuration, and an explicit family is never
silently switched. The host then resolves the material and sends
`ConnectRequest.auth` when the sidecar advertises `supports_auth_material`; the
material bit alone skips the exchange, the config bit alone is ignored, and a
sidecar with neither bit keeps the legacy connection-string path. An inferred
bearer, API-key, or OAuth2 family without the material bit is `IM001`.

The host carries bare per-connection values only and never reads credential
files or environment variables: `ApiKey` is the secret with an optional
`ApiKeyName` (the sidecar applies the name, or its configured default, and
owns header/query placement), `AccessToken` is the bearer token, and
`OAuth2AccessToken`/`OAuth2RefreshToken` are literal pre-acquired tokens. A
connection string that still sets a removed key (`ApiKeyFile`, `ApiKeyEnv`,
`ApiKeyLocation`, `BearerToken`, `BearerTokenFile`, `BearerTokenEnv`, or an
OAuth2 access/refresh File/Env key) is `IM001` naming the replacement;
`ApiKeyLocation` has none because the sidecar owns placement. `PWD` without
`UID` is `IM001`. All secret values are held behind `Secret`; diagnostics and
logs name the key, never the value, and the connection string is never
logged.

The OAuth2 engine selects its flow from the `OAuth2*` keys and a preset
(`oidc`, `authorization_code`, `client_credentials`, `device_code`), fetching
OpenID Connect discovery metadata from `OAuth2Issuer`, an explicit
`OAuth2DiscoveryUrl`, or a sidecar-supplied discovery point; metadata is
cached per issuer for five minutes with single-flight. The authorization-code
flow generates a CSPRNG `state` and an S256 PKCE verifier and challenge and
accepts a loopback redirect; the device flow
polls the token endpoint and presents the user code through a Win32
presenter. Client credentials authenticate with HTTP Basic (the default) or
form `client_secret_post`. The process-global token cache partitions entries
by a SHA-256 key over the client identity and grant, reuses a token while
`expires_at - now > 60`, shares one concurrent acquisition, refreshes with a
rotated refresh token, and falls back to a fresh flow only when the caller
permits it. A DPAPI-protected per-user file tier persists refresh-token-bearing
authorization-code and device-code entries. A token rejected on a data
operation triggers one non-interactive refresh and retry (ADR 0009 decision
6). The production HTTP client is WinHTTP over HTTPS with the Windows
system trust store and the `OAuth2Proxy` policy (`system`, `none`, or explicit
`http`); there is no external CA key. Tests install `ScriptedTransport`,
`ScriptedBrowser`, and `DeviceCodePresenter` seams so no real network, browser,
or message box is used.

The completion mode is the consent policy: `SQL_DRIVER_NOPROMPT` and
`SQLConnect` never prompt and fail `28000` when interactive consent would be
required, while `PROMPT`/`COMPLETE`/`COMPLETE_REQUIRED` may open the system
browser or display a device code. The loopback listener binds the host named
by `OAuth2RedirectUri`
(`127.0.0.1`, `[::1]`, or `localhost`) on the configured or an
ephemeral port, serves exactly one callback, validates `state`, and closes; a
custom-scheme redirect is `IM001` for the authorization-code flow. A second
thread's
`SQLCancelHandle(SQL_HANDLE_DBC, ...)` wakes the consent or token-acquisition
wait and makes the original connect `HY008` (ADR 0009 decision 11). A consent
timeout or local cancellation is `HY008` and a browser-launch or presenter
failure is `HY000`. SQLSTATE mapping: host configuration defects `IM001`,
sidecar data-source rejection `28000`, auth-config or token/discovery
transport failure `08001` (an auth-config login deadline is `HYT00`),
malformed reply `HY000`, and a `success = false` auth-config
reply posts its own `sql_state`. The full table is ADR 0009 decision 8.

### Naming conventions

- A module names a domain, not one function: `ffi/env.rs`,
  `ffi/connection.rs`, `ffi/statement.rs`, `ffi/allocation.rs`,
  `handles/env.rs`, `handles/connection.rs`, and `handles/statement.rs`.
  Statement-scoped entrypoints (`SQLPrepare`, `SQLExecDirect`, `SQLExecute`,
  `SQLFetch`, `SQLFetchScroll`, `SQLBindCol`, `SQLBindParameter`, `SQLGetData`, `SQLNumParams`,
  `SQLDescribeParam`, `SQLNumResultCols`, `SQLDescribeCol`,
  `SQLColAttribute`, `SQLRowCount`, `SQLFreeStmt`, `SQLCloseCursor`,
  `SQLGetDescField`, `SQLGetDescFieldW`, `SQLGetDescRec`, `SQLSetDescField`,
  `SQLSetDescFieldW`, `SQLSetDescRec`,
  `SQLCopyDesc`,
  `SQLGetTypeInfo`, `SQLGetTypeInfoW`, `SQLTables`, `SQLTablesW`, `SQLColumns`,
  `SQLColumnsW`, `SQLPrimaryKeys`, `SQLPrimaryKeysW`, `SQLForeignKeys`,
  `SQLForeignKeysW`, `SQLStatistics`, `SQLStatisticsW`, `SQLSpecialColumns`,
  `SQLSpecialColumnsW`, `SQLProcedures`,
  `SQLProcedureColumns`, `SQLProcedureColumnsW`, `SQLTablePrivileges`,
  `SQLTablePrivilegesW`, `SQLColumnPrivileges`, `SQLColumnPrivilegesW`) are exported from
  `ffi/statement.rs`; the
  binding storage and `SQLGetData` read state live on
  `odbc/result_set.rs` (`ResultSet`/`Cursor`) and the ARD/APD in
  `odbc/descriptor.rs`, and SQL-to-C conversion lives under `odbc/convert/`.
  `SQLGetInfo` (with its wide `SQLGetInfoW`) is exported from `ffi/connection.rs` and resolves its
  information types in `odbc/info.rs`; `SQLGetFunctions` shares
  `ffi/connection.rs` and reads the single supported-function table in
  `odbc/functions.rs`; `SQLGetTypeInfo` (with its wide `SQLGetTypeInfoW`) shares
  `ffi/statement.rs` and builds its
  basic-type catalog in `odbc/type_info.rs`; `SQLTables` (with its wide
  `SQLTablesW`), `SQLColumns` (with its wide `SQLColumnsW`), `SQLPrimaryKeys`,
  `SQLForeignKeys`, the ANSI `SQLStatistics`, the ANSI `SQLSpecialColumns`
  (with its wide `SQLSpecialColumnsW`), the ANSI `SQLProcedures`,
  `SQLProcedureColumns` (with its wide `SQLProcedureColumnsW`), the ANSI
  `SQLTablePrivileges`, and the ANSI `SQLColumnPrivileges` share
  `ffi/statement.rs`, keep their filter state on the statement
  (`handles/statement.rs`), and leave the catalogs and pattern/literal
  semantics to the sidecar backends
  (`samples/java-sample/src/main/java/dev/flexconnect/odbc/model/*Catalog.java`;
  the reduced Rust and C# starters implement none, ADR 0015).
- Exported functions keep the exact ODBC name (`SQLFetch`, `SQLGetData`).
  Internal wrappers and helpers drop the `SQL` prefix and are named for what
  they do (`connect`, `Connection::release`, `Environment::establish_sidecar`).
- Test modules use `<domain>_<aspect>.rs`: `process_lifecycle.rs`,
  `statement_exec_direct.rs`, `function_baseline_replay.rs`. The harness splits
  baseline I/O from execution: `function_baselines.rs`/`query_baselines.rs`
  load, validate, and compare the captured JSON;
  `function_baseline_replay.rs`/`query_baseline_replay.rs` execute it.

All three samples use the same layers:

```
main / Program / Main  ->  server  ->  router  ->  backend  ->  model
                                            |          |
                                            +-> view --+-> data
```

- `model` — fixture entities, result metadata, row values, cursor/page policy,
  and normalized-query dispatch. No protobuf, I/O, or environment access.
- `data` — CSV discovery (via `FLEX_ODBC_SAMPLE_DATA`), headers, parsing, and
  validation. No protobuf.
- `view` — projects the model onto protobuf `Result`/`Page`/`Row`/`Cell` and
  builds the response envelopes. The model's typed cells become `Value`; sidecars
  send typed values rather than preformatted text.
- `backend` — the implementer surface plus the sample backends (the reduced C#
  starter has the CSV backend only). The Java sample's backend is H2: its wire
  layer is the shared package-private `WireBackend`, and `H2Backend` adds the
  JDBC execution and keeps JDBC confined to itself. Owns connection/cursor
  state and SQLSTATE decisions.
- `router` — the Rust sample uses the `flex-odbc-server` SDK `Router`, which
  dispatches each envelope to the capability traits wired by `RouterBuilder`;
  the C# and Java samples keep their own `RequestRouter` and
  environment/connection/statement handlers. Owns version, missing-body, and
  close decisions.
- `server` — the gRPC `Sidecar.Call` service: decodes the request envelope,
  delegates to the router, and encodes the reply.
- the entry point is the composition root: backend selection, data load, stderr
  diagnostics, and exit code. For Rust that is `run` in `src/lib.rs` (the thin
  `src/main.rs` only maps its result to an exit code); for C# and Java it is
  `Program.cs` and `Main.java`. The Java `Main` reads
  `FLEX_ODBC_SAMPLE_BACKEND` (unset, blank, or `h2` selects H2; any other value
  is a usage error) and
  passes the selected factory to `GrpcOptions.run`; the fixture is loaded
  lazily per accepted channel.

## Layers

```
ffi/ (C ABI)  ->  handles/ (registry)  ->  sidecar.rs (gRPC session)  ->  ipc/ (gRPC TLS)  ->  sidecar server
```

Rules that keep the boundary sound:

- Every export is `extern "system"` and wrapped in `guard`/`guard_with_handle`;
  a panic returns `SQL_ERROR` instead of unwinding into the host application.
- Handles are opaque integer tokens; no application-supplied pointer is ever
  dereferenced.
- The registry lock is released before taking an object lock or doing I/O.
- Parent handles track children in `Environment.connections` and
  `Connection.statements`; freeing a parent with live children is
  `SQL_ERROR`/`HY010`. Concurrent child allocation against a parent free is
  expected to be gated by the Driver Manager; direct-FFI callers must not race a
  parent free until the future transport close marker lands.
- Messages are bounded at 64 MiB and carried by the unary `Sidecar.Call` RPC.
- The protocol is gRPC, not a stdio stream; a sidecar logs to stderr only.

### Adding an ODBC entrypoint

1. Add the signature in `sdk/src/odbc/ffi/` and wrap the body in `guard`.
2. Validate the handle through `handles::get_*`; on failure record a diagnostic
   on the handle (`dbc.diags.set(sql_state, native, message)`) and return
   `SQL_INVALID_HANDLE` or `SQL_ERROR`.
3. If it needs the sidecar, add request/response messages to the matching
   `proto/*.proto` domain file and extend the dispatch table in
   `sdk/src/ipc/mod.rs`; bindings regenerate on the next build.
4. Add a unit test for pure logic; extend the conformance scenario when the
   call crosses the process boundary.
5. Confirm the symbol is exported (`dumpbin /exports`, or `scripts/test.ps1`).

## Test strategy

The test tiers are:

| Tier | Location | Tests | Scope |
|---|---|---:|---|
| Unit | `#[cfg(test)] mod tests` inside `sdk/src/**` | 1397 | One module, including private items |
| Unit | `setup/src/**` (crate `flex-odbc-setup`) | 22 | Attribute grammar, scope resolution |
| Unit | `samples/rust-sample/src/**` | 41 | Reduced starter: CSV backend, data parsing, envelope handling, the fixture queries, and its `HYC00` gaps |
| Integration / ABI | `sdk/abi-tests/tests/{export_table,connect,timeouts,catalog,diagnostics,statement}.rs` | 126 | The built `flex_odbc.dll` (and the test DLL's two allowed seam exports), resolved via the shared `tests/common/mod.rs` loader |
| Integration / ABI | `sdk/abi-tests/tests/auth_abi.rs` | 19 | Static and bare-value auth material, connect-cancel, echo redaction, and the auth-config exchange through the DLL |
| Integration / ABI | `sdk/abi-tests/tests/auth_integrated_abi.rs` | 14 | Windows integrated selectors, the dual capability gate, certificate fail-closed `IM001`, and prompt outcomes through the DLL |
| Integration / ABI | `sdk/abi-tests/tests/oauth_abi.rs` | 20 | OAuth2 NOPROMPT, discovery and sidecar discovery, device-code, refresh, and establish-failure SQLSTATEs through the DLL |
| Integration / ABI | `sdk/abi-tests/tests/setup_exports.rs` | 5 | The built `flex_odbc_setup.dll` export table (exactly `ConfigDSN` and `ConfigDSNW`), the request-error post, and the high-code `GENERAL_ERR` fallback |
| SDK conformance | `test-harness/tests/process_lifecycle.rs` | 1 | Multi-connection process lifecycle, mock fault modes, 2.x wrappers |
| SDK conformance | `test-harness/tests/connection_get_info.rs` | 1 | Host-defined information values, buffers, failure modes, and invalidation |
| SDK conformance | `test-harness/tests/connection_attributes.rs` | 7 | Host-local and sidecar-forwarded connection attributes, live-value gates, and invalidation |
| SDK conformance | `test-harness/tests/connection_get_functions.rs` | 1 | Host supported-function table, both array shapes, and direct-FFI state errors |
| SDK conformance | `test-harness/tests/environment_attributes.rs` | 10 | Environment version, output NTS, and `SQL_ATTR_CP_MATCH` on both entrypoints |
| SDK conformance | `test-harness/tests/cancel.rs` | 9 | `SQLCancel`/`SQLCancelHandle` during execute, fetch, and prepare against the mock |
| SDK conformance | `test-harness/tests/auth_wire.rs` | 18 | Capability negotiation, family inference on the wire, the bare-value surface and removed-key `IM001`, the auth-config exchange/merge, legacy fallback, and secret redaction against the mock's `auth-*` modes |
| SDK conformance | `test-harness/tests/oauth_flows.rs` | 57 | OAuth2 config/presets, discovery (issuer, explicit, sidecar) and its TTL, PKCE and device-code token flows, the in-memory and DPAPI cache tiers, reactive refresh, interactive consent, the proxy policy, connect merge, and SQLSTATE mapping through `ScriptedTransport`/`ScriptedBrowser`/`DeviceCodePresenter` |
| SDK conformance | `test-harness/tests/oauth_device_code.rs` | 13 | Device-authorization grant: polling, expiry, cancellation, and presenter failures |
| SDK conformance | `test-harness/tests/descriptor_handles.rs` | 1 | Explicit `SQL_HANDLE_DESC` lifetime and host-local behavior |
| SDK conformance | `test-harness/tests/statement_free.rs` | 1 | `SQLFreeHandle(STMT)` and the `free_stmt` notification |
| SDK conformance | `test-harness/tests/statement_free_stmt.rs` | 1 | `SQLFreeStmt(SQL_DROP)` and the `free_stmt` notification |
| SDK conformance | `test-harness/tests/statement_close_cursor_release.rs` | 5 | `free_cursor` release from both close paths, the no-request no-cursor paths, failure mapping, and prepared re-execution |
| SDK conformance | `test-harness/tests/statement_prepare.rs` | 1 | `SQLPrepare` host validation and sidecar failure mapping |
| SDK conformance | `test-harness/tests/statement_exec_direct.rs` | 3 | Host input validation, sidecar errors, and disconnect invalidation |
| SDK conformance | `test-harness/tests/statement_execute.rs` | 1 | Prepared and cursor gates, re-execution, row count, and failure mapping |
| SDK conformance | `test-harness/tests/statement_fetch.rs` | 7 | `fetch-batches` (`FetchRequest`) and disconnect invalidation |
| SDK conformance | `test-harness/tests/statement_extended_fetch.rs` | 3 | `SQLExtendedFetch` rowset batches, status arrays, and `SQL_ATTR_ROW_*` handling |
| SDK conformance | `test-harness/tests/statement_static_cursor.rs` | 3 | Static-cursor attributes, `SQLFetchScroll` orientations, and `SQLGetInfo` cursor values |
| SDK conformance | `test-harness/tests/statement_get_data.rs` | 4 | Host-defined indicator/text translation and validation, plus a malformed-cell `HY000` |
| SDK conformance | `test-harness/tests/statement_bind_col.rs` | 1 | Column-wise binding, bound fetch buffers, unbind/rebind, and lifetime |
| SDK conformance | `test-harness/tests/statement_bind_parameter.rs` | 12 | Host-local binding rules, `SQLNumParams`, and `SQLDescribeParam` |
| SDK conformance | `test-harness/tests/statement_parameter_execution.rs` | 18 | Bound values sent with execute, data-at-execution input, output write-back, and mock substitution |
| SDK conformance | `test-harness/tests/statement_parameter_conversions.rs` | 35 | The frozen C-to-SQL input-conversion matrix: every defined pair, the deferred `HYC00` pairs, undefined-pair `07006`, and rejection before any request |
| SDK conformance | `test-harness/tests/statement_attributes.rs` | 14 | Host-local and sidecar-forwarded statement attributes, substitution, and cursor gates |
| SDK conformance | `test-harness/tests/statement_num_result_cols.rs` | 1 | Host-local count, execution state, and invalidation |
| SDK conformance | `test-harness/tests/statement_describe_col.rs` | 1 | Host-local descriptor values, truncation, state, and invalidation |
| SDK conformance | `test-harness/tests/statement_col_attribute.rs` | 1 | Host-local descriptor fields, count, truncation, state, and invalidation |
| SDK conformance | `test-harness/tests/statement_row_count.rs` | 4 | Host-local cached row count, execution state, and invalidation |
| SDK conformance | `test-harness/tests/statement_diag_cursor_row_count.rs` | 8 | `SQL_DIAG_CURSOR_ROW_COUNT` and the exact `SQL_CA2_CRC_EXACT` bit through the host |
| SDK conformance | `test-harness/tests/statement_get_type_info.rs` | 1 | Host-local basic-type catalog, columns/attributes, and state errors |
| SDK conformance | `test-harness/tests/statement_more_results.rs` | 1 | Batch advancement: result sets, row-count-only results, `NO_DATA` exhaustion, and the no-request states |
| SDK conformance | `test-harness/tests/statement_tables.rs` | 7 | Sidecar-backed catalog columns/rows, filter semantics, cursor state, failure modes, and empty-result reply handling |
| SDK conformance | `test-harness/tests/statement_columns.rs` | 8 | Sidecar-backed column catalog, filters/metadata, cursor state, failure modes, multi-page continuation, and empty-result reply handling |
| SDK conformance | `test-harness/tests/statement_procedure_columns.rs` | 1 | Sidecar-backed procedure-column catalog, filters/metadata, cursor state, and failure modes |
| SDK conformance | `test-harness/tests/statement_procedures.rs` | 1 | `SQLProcedures` catalog filters, columns, and failure modes |
| SDK conformance | `test-harness/tests/statement_column_privileges.rs` | 1 | `SQLColumnPrivileges` catalog filters, columns, and failure modes |
| SDK conformance | `test-harness/tests/statement_foreign_keys.rs` | 1 | `SQLForeignKeys` primary/foreign key modes, columns, and failure modes |
| SDK conformance | `test-harness/tests/statement_statistics.rs` | 1 | `SQLStatistics` catalog filters, columns, and failure modes |
| SDK conformance | `test-harness/tests/statement_table_privileges.rs` | 1 | `SQLTablePrivileges` catalog filters, columns, and failure modes |
| SDK conformance | `test-harness/tests/transport_failures.rs` | 1 | Handshake, malformed replies, request-id/body faults, and mid-session transport failures |
| SDK conformance | `test-harness/tests/function_baseline_replay.rs` | 2 | Captured function baselines replayed against the mock |
| SDK conformance | `test-harness/tests/query_baseline_replay.rs` | 1 | Captured query cases replayed against the mock |
| SDK conformance | `test-harness/tests/parameter_baseline_replay.rs` | 1 | Hand-authored bound-value cases replayed against the mock |
| SDK conformance | `test-harness/tests/setup_provider.rs` | 12 | Provider discovery, spawn/deadline/oversize, per-invocation tree reaping, and response classification against the stub provider |
| SDK conformance | `test-harness/tests/setup_engine.rs` | 10 | Mode matrix, completion/validation, provider retry, add-only rename, and registry persistence through the engine |
| SDK conformance | `test-harness/tests/setup_config_dsn.rs` | 37 | `ConfigDSN` add/configure/remove, scope, request precedence, provider modes, secrets, `flags.test`, and the non-null-`HWND` dialog with scripted overwrite/remove confirmations |
| SDK conformance | `test-harness/tests/setup_connection_tester.rs` | 5 | The dialog's `HostConnectionTester` against the mock: one spawn per Test, reaping on success/failure, inline discovery/spawn failures, and the no-write guarantee |
| SDK conformance | `test-harness/tests/dm_cli.rs` | 9 | Hermetic `--dm`/`--dsn` usage validation; no Driver Manager load and no registry access |
| SDK conformance | `test-harness/tests/connection_driver_connect_prompt.rs` | 61 | `SQLDriverConnect` prompting: completion modes, DSN resolution, and scripted dialogs |
| SDK conformance | `test-harness/tests/connection_driver_connect_negative_buffer.rs` | 1 | `SQLDriverConnect`/`SQLDriverConnectW` negative `BufferLength` as no output buffer |
| SDK conformance | `test-harness/tests/ipc_deadline.rs` | 5 | Per-request deadlines: login/query/connection timeout expiry and session fate |
| SDK conformance | `test-harness/tests/teardown_deadline.rs` | 4 | The fixed teardown deadline bounds `free_stmt`, `free_connect`, and disconnect notifications |
| SDK conformance | `test-harness/tests/grpc_fixture.rs` | 9 | The gRPC mock-sidecar fixture: lifecycle, listening line, token/CA gate, and SQLSTATE switches |
| SDK conformance | `test-harness/tests/test_isolation.rs` | 1 | The `ODBC.INI`/driver-key fixture restores its registry root |
| gRPC end-to-end | `test-harness/tests/grpc_conformance.rs` | 37 | In-process TLS CSV and stub sessions, establish/auth failures, timeout fate, cancel, server shutdown, CLI usage, and the raw/normalized SQL dialect waves |
| CLI usage | `test-harness/tests/cli_usage.rs` | 1 | The retired `--grpc` flag is rejected as an unknown argument |
| Client simulator | `tools/client-simulator/src/**` | 52 | Trace parsing, fixture building, scenario manifest, bind extraction, dispatch, SQL selection, classification, report |
| Client simulator | `tools/client-simulator/tests` | 10 | Synthetic interleaved trace and hermetic Power BI Import and DirectQuery fixture replays |
| C# sample | `samples/csharp-sample/test` | 90 | Envelope routing, the reduced CSV starter and marker scan, and the gRPC server |
| Java sample | `samples/java-sample/src/test/java/dev/flexconnect/odbc` | 210 | Envelope routing, the H2 backend, backend selection, parameter substitution, and the gRPC server |

`docs/developer/conformance-matrix.md` maps each of the 96 exports to the
SQLSTATEs and argument rules the host enforces and to the test of record that
asserts them.

The Phase 8 authentication tiers have no SQL Server capture; the frozen contract
is `docs/test-specs/phase-8/`. Unit tests under `sdk/src/odbc/auth.rs` and
`sdk/src/oauth/**` cover inference, the bare-value surface, wire construction,
config validation, discovery and its TTL, PKCE and device-code polling, the
in-memory and DPAPI cache tiers, reactive refresh, and the proxy policy. The
ABI files load the real DLL and assert return codes and SQLSTATEs through
`SQLConnect`/`SQLDriverConnect` and `SQLGetDiagRec`. Both SDK-conformance files
run against the mock's `auth-*` modes and the in-process `ScriptedTransport`,
`ScriptedBrowser`, and `DeviceCodePresenter` seams, so the default gate uses no
real network, browser, message box, or certificate store. `--test-threads=1`
is required because the seams and the
gateway config are process-global. The mock OIDC server is that scripted
transport rather than a local HTTPS listener (see `docs/tracking/items/`).

The gRPC end-to-end tier needs the server SDK and `rcgen`, which are built
unconditionally: `test-harness/tests/grpc_conformance.rs` is part of the normal
workspace suite (always `--test-threads=1`, since `GrpcConfig` mutates
`FLEX_ODBC_ODBCINST_ROOT` and `FLEX_ODBC_SAMPLE_DATA`). It starts a real TLS
listener on loopback with minted PKI and either a CSV session that routes
through the Rust sample's SDK `Router` or a stub session with
delay, block, mismatched-id, wrong-body, and oversize faults, then drives the
same `DriverApi` lifecycle, query, function-replay, and parameter tiers. The
`test-harness/tests/cli_usage.rs` case asserts the retired `--grpc` flag is
rejected as an unknown argument.

The C# and Java samples carry the same server contract natively, and the Rust
sample exercises its `Router` wiring in the same tier. Each sample's gRPC
server tests run in its normal suite (no feature gate): a real TLS loopback
listener with a generated client driving the sample backend (the capability
traits on `CsvBackend` in Rust, `CsvBackend` in C#, `H2Backend` in Java) and
the sample's router (`Router` in Rust, `RequestRouter` in C# and Java) for the
handshake/`alloc_env`/`free_env` path, per-channel
session creation and exactly-once cleanup, bearer-token auth before dispatch,
cancel/`HY008`, configuration validation and redaction, and server flag
parsing. The tests mint their TLS material at run time; no private key is
checked in. Mutual TLS is implemented (client CA required when configured) but
its end-to-end handshake path is not part of this minimal run; see
`docs/tracking/items/`. The minimal handshake path is the cross-language
conformance bar for these SDKs; the full lifecycle, query, function-replay,
and parameter matrix stays on the Rust in-process tier above.

The setup tiers are added by ADR 0005: unit tests under `sdk/src/setup_engine/**`
(schema, DSN registry, merge/normalize, provider contract, the engine's mode
matrix/completion/validation/retry, and the headless dialog model with its Test
seam),
`test-harness/tests/setup_engine.rs` (the engine driven by the stub provider),
`test-harness/tests/setup_config_dsn.rs` (ConfigDSN add/configure/remove with a
stub provider and an injected `ODBC.INI` root, plus the non-null-`HWND` dialog
and confirmations through the `config_dsn_with` seam),
`test-harness/tests/connection_driver_connect_prompt.rs` (the four
`DriverCompletion` modes, `IM008`, `SQL_NO_DATA`, `01004`, and the unchanged
no-DSN `NOPROMPT` echo), and
`test-harness/tests/setup_connection_tester.rs` (the production
environment -> connect (`NOPROMPT`) -> free tester against the mock sidecar).
Setup tests set `FLEX_ODBC_ODBCINI_ROOT` so they never touch real DSNs. The stub
provider's `--expect-hwnd <decimal>` flag asserts the `hwnd` request field end
to end, and `SetupEngine::provider_request` sets `flags.test` for every
add/configure/connect-prompt request so a custom provider owns the live test.
There is no UI automation and no sidecar connection when a dialog opens; the
`ScriptedDialog`/`ScriptedConfirm` seam exercises the dialog and confirmation
policy headlessly.

The dialog's Test button is visible in add, configure, and connect-prompt
modes. A click syncs the controls, validates them with the same rules the
engine persists, and only then calls the `ConnectionTester` seam exactly once;
invalid values connect to nothing and show their problems inline. The
production tester allocates one environment -> DBC -> connects with
`SQL_DRIVER_NOPROMPT` -> frees the DBC and then the ENV on every path (success,
connect failure, or discovery/channel failure), so the session is released and
a configuration failure is inline rather than a panic. The headless
`ScriptedConnectionTester` covers the model without a window.

A manual 64-bit `odbcad32.exe` smoke is documented and opt-in: build and
register with `.\scripts\build-sdk.ps1 -Register`, then Add
(tabs, scrolling, masked secrets), click **Test** and see the inline success,
Save over the existing name and confirm the overwrite, reopen to Configure, and
Remove with confirmation.

`.\scripts\test-dm.ps1` is the Driver Manager tier runner. It is not
referenced by `scripts/test.ps1`, which stays the hermetic local gate. The
tier runs against the staged mock sidecar
(`target\debug\flex-odbc-mock-sidecar.exe`) rather than the reduced Rust
sample. By default it checks the staged DLLs/config and the HKLM driver /
HKCU DSN keys, skips cleanly (exit 0, with the provisioning command) when
anything is missing,
and otherwise runs the harness DM lifecycle, query coverage, and wide-entrypoint
application case (`--dm --dsn <DsnName>`) and propagates its exit code.
`-ClientSimulator` replaces that harness run with the client simulator's DM
replay of the Power BI import fixture
(`--dm --dsn <DsnName> --sample-sql --strict`), which the E2E job uses.
`-RequireRun` turns every skip, a harness `SKIP:` or a run with no `PASS` line,
and a run missing any of the three wide-entrypoint `PASS` lines into a
failure. `-Provision`
requires an elevated shell: it creates only the absent system-scope driver key
(Driver/Setup, unquoted full DLL paths) and `ODBC Drivers` entry under
`HKLM\SOFTWARE\ODBC\ODBCINST.INI`, creates the user-scope `ODBC Data Sources`
entry and DSN key under `HKCU\SOFTWARE\ODBC\ODBC.INI`, never modifies a
pre-existing driver or DSN key, and removes exactly what that invocation
created.
`-VerifyCleanup` fails when any resource this invocation created is still
present after that cleanup. `-SetupSmoke` keeps the interactive
`SystemRoot\System32\odbcad32.exe` Test-button flow unchanged; it rejects the
32-bit SysWOW64 administrator and verifies that no DSN was left behind.
`-SelfTest` runs an unprivileged self-test of the provisioning helpers and the
persistent state path: it mints and validates persistent material, round-trips
`provisioning.json`, parses endpoints, resolves a fake registration, rebinds the
mock sidecar on a fixed loopback port, and asserts the real `HKCU`/`HKLM` ODBC
trees are state-for-state unchanged. It never writes `HKLM`, launches
`odbcad32.exe`, or touches the real `ODBC.INI` tree.
For a non-elevated local lane, `-Persist` (elevated, provisioning-only) writes a
persistent per-worktree registration once: a ~365-day self-signed
`localhost`/`127.0.0.1` certificate, key, and token under
`%LOCALAPPDATA%\flex-odbc-dm\<DriverName>\`, a free loopback port recorded in
`provisioning.json`, and the same HKLM driver values and HKCU DSN tree
`-Provision` writes. The lane then runs the script without `-Provision`; it
auto-detects the state file, treats the registration as read-only input, starts
the mock sidecar on the recorded port with the persisted material, and injects
the persisted certificate through the `test-trust-roots` seam. It never writes
the registration and never starts a server without persisting material.
`-VerifyCleanup` in this mode checks only per-run resources. `-Unpersist`
(elevated) removes exactly what `-Persist` recorded, state file last. Rotation
is `-Unpersist` then `-Persist`; the lane fails once the certificate is within a
day of expiry. `-SetupSmoke` is unavailable while persistent provisioning
exists, because `odbcad32.exe` cannot trust the self-signed certificate. A
concurrent worktree must use a distinct `-DriverName`/`-DsnName`, because the
HKLM driver key is global per name even though the recorded paths are
per-worktree.
The `abi-test` job runs `.\scripts\build-sdk.ps1` and then
`.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` at the end on a
GitHub-hosted `windows-latest` runner; the E2E job runs the same script with
`-ClientSimulator`. The default hermetic gate stays DM-free: the CLI argument
validation and the skip/fail SQLSTATE classification are ordinary `cargo test
--workspace` cases, and a real connect is never attempted there.

Unit tests by file: `config.rs` (77), `odbc/convert/` (253),
`setup_engine/` (202: dsn 32, dialog 67, registry 35, schema 13, provider 8, engine 27, enumerate 20),
`odbc/attributes.rs` (25), `odbc/descriptor.rs` (85), `odbc/diag.rs` (16),
`odbc/functions.rs` (8), `odbc/info.rs` (20), `odbc/parameters.rs` (6),
`odbc/type_info.rs` (7), `odbc/ffi/` (125: allocation 8, cancel 11, common 2,
connection 11, diagnostics 8, env 28, statement 22, strings 33, test_trust 2),
`odbc/handles/` (48: channel 5, connection 1, env 5, registry 13, statement 24),
`odbc/result_set.rs` (61), `platform.rs` (26), `sidecar.rs` (33),
`session.rs` (21). The `dialog.rs` count includes 20 headless Win32 tests
(`win32::tests`) that never show a window: panic containment, `WM_QUIT`,
per-module class registration, and loop-body unwinds.
The `flex-odbc-setup` crate adds 9: `attributes.rs` 5, `scope.rs` 4.

`test-harness` holds the shared harness and a CLI: `SidecarConfig`/`DriverApi`
create a throwaway HKCU driver key and set `FLEX_ODBC_ODBCINST_ROOT`, provide the
ODBC wrappers, diagnostic helpers, process checks, and the common lifecycle scenario,
and can drive either the linked SDK library or a built `flex_odbc.dll`. It allocates an
environment (which opens the channel and runs the handshake), sets the ODBC
version, allocates two connections that share the process, and covers connect,
reconnect (08002), disconnect (and 08003 on a second call), truncation (01004),
non-ASCII values, `SQLConnect` (including an empty DSN), empty connection
strings, and freeing the environment while connections remain (HY010). The
direct-FFI ABI tier covers the same connect path through `SQLDriverConnectW`
with UTF-16LE input, echo, `SQLWCHAR`-counted lengths, and truncation (pair-safe
truncation is asserted by the `strings.rs` unit tests), and through
`SQLConnectW` with UTF-16LE `ServerName`/`UserName`/`Authentication` and
`SQLWCHAR`-counted lengths.

The harness also replays the captured function baselines
(`test-harness/src/function_baseline_replay.rs`): flex/portable scenarios run against the driver
and are asserted with the baseline matcher, including the host-local
`SQLPrepare`, `SQLExecute`, `SQLBindCol`, `SQLNumResultCols`, `SQLDescribeCol`,
`SQLColAttribute`, and `SQLRowCount` scenarios; scenarios that cannot replay yet
are listed in `PENDING_REPLAY` with reasons (a known deviation, or an
entrypoint that has not landed). `test-harness/tests` runs the replay against
the mock; the CLI runs it as the second step of the unified run against any
sidecar.

The query tier (`test-harness/src/query_baseline_replay.rs`) drives
execute → fetch → `SQLGetData` against `query_baselines::query_cases()` and compares
the accumulated text rows with `test-data/expected/query-baselines.json`. It derives
the column count from the captured column descriptor (metadata functions do
not exist yet), allocates a fresh environment per case, and reports PASS/FAIL
per case. The harness sets `FLEX_ODBC_SAMPLE_DATA` for every sidecar it starts,
so every sample reads `test-data/customers.csv` and
`orders.csv` without manual environment setup. The same cases run in
`test-harness/tests` against the mock, whose hard-coded rows mirror the JSON;
drift fails that test.

The parameter tier (`test-harness/src/parameter_baseline_replay.rs`) binds
each `test-data/expected/parameter-baselines.json` case's typed values with
`SQLBindParameter(SQL_PARAM_INPUT)`, executes with `SQLExecDirect`, and reuses
the query tier's fetch/`SQLGetData` loop and row comparison. The fixture is
hand-authored, not a SQL Server capture: its `customer_lookup_carol` and
`customer_lookup_frank` cases target the parameterized customer lookup the mock
and every sample sidecar implement, and the expected names come from the captured
`customer_types` case. The same cases run in `test-harness/tests` against the
mock and in the unified run against each sidecar.

The client simulator (`tools/client-simulator`) is a separate workspace
member. `extract` turns a Windows DM `SQL.LOG` into a compact,
credential-free fixture (see `tools/client-simulator/README.md`,
`docs/test-specs/phase-4/power-bi-import-trace.md`, and
`docs/test-specs/phase-4/power-bi-directquery-trace.md`); `replay` drives the
captured sequence directly (linked library or `flex_odbc.dll`) or through
`odbc32.dll`. Direct replay is hermetic and reuses `SidecarConfig`; missing
functions and DM-screened calls are PENDING, not failures. The checked-in
fixtures are `tools/client-simulator/power-bi/import/power-bi-import.json` and
`tools/client-simulator/power-bi/direct-query/power-bi-directquery.json`; the mock answers
the DirectQuery statements from `direct-query/direct-query-cases.json`. The
scenario registry is `tools/client-simulator/power-bi/scenarios.json`, and
`scripts/replay-scenarios.ps1` replays every entry in its own process (serially
or with `-Parallel`). `tests/replay_direct.rs` replays both fixtures against
the mock. DM mode needs a
pre-registered DSN; the `E2E tests` job provisions one with
`scripts/test-dm.ps1 -ClientSimulator` and replays the Import fixture with
`--sample-sql --strict`. Run the crate tests with
`cargo test -p client-simulator -- --test-threads=1`.

The performance benchmark (`tools/perf`, package `flex-odbc-perf`, ADR 0016)
is a workspace member: the gate lints it with the workspace, `scripts/test.ps1`
still excludes it from its `cargo test --workspace` runs, and CI's `Perf tests`
job runs its tests. `--local` times the
host-local hot paths over an in-process mock setup: it installs one all-types
buffered page through the SDK's public handle surface and drives the real ANSI
entrypoints (`SQLFetch`, `SQLGetData`, `SQLBindCol`, descriptors, metadata,
diagnostics) with no sidecar and no IPC. Each phase reports p50/p95/p99 and
throughput in a machine-tagged JSON report. `scripts/perf.ps1` is report-only
by default; `-Compare <baseline.json>` adds a comparison and `-Enforce` makes a
p95 regression beyond the baseline's carried tolerance (50% provisional) exit
3. Local runs never tune the CI baselines; the CI `perf` job is the
authoritative gate. Run the crate's tests explicitly:

```powershell
cargo test -p flex-odbc-perf
cargo run -q -p flex-odbc-perf -- --local
.\scripts\perf.ps1
```

The Driver Manager call tracer (`tools/dm-proxy`, a standalone workspace like
`fuzz/`, not built by `scripts/gate.ps1` or the MSI; the developer bundle
ships its release build as `flex_odbc_dm_proxy.dll`) is a forwarding `cdylib`
that `odbc32.dll` loads in place of the driver when a scratch DSN's `Driver`
registry value points at the proxy DLL. It forwards every export to the real
`flex_odbc.dll` and logs `NAME args=[hex...] -> SQLRETURN` to
`%TEMP%\flex_odbc_dm_proxy.log`; arguments are raw hex only (pointers are
never dereferenced), so connection strings and secrets never reach the log.
Use it when a DM-tier failure differs from direct-FFI behavior or a diagnostic
is missing through `odbc32.dll` (`SQL.log` stops at the DM layer). Build with
`cargo build --release --manifest-path tools/dm-proxy/Cargo.toml`; set
`FLEX_ODBC_DM_PROXY_TARGET_DLL` to trace a locally built `flex_odbc.dll`
without installing, and `FLEX_ODBC_DM_PROXY_SHIM_DIAG_FIELDS=1` for the
diagnostic-field experiment. Registration and cleanup steps are in
`tools/dm-proxy/README.md`. CI builds the proxy for the developer bundle but
does not run it; reproduce a DM-tier CI failure locally with it.

The performance audit (`/performance-audit`, `.\scripts\audit.ps1 -Kind
performance`, ADR 0016) uses this tool report-only. It maps the hot paths and
the benchmark's coverage, measures `--local` and `--target mock --library`, and
records cumulative `PRF` findings in `docs/audits/performance/agreed-findings.md`. It
never edits a baseline, never runs `-Enforce` or `-Dm`, and never spawns a
sidecar from stage 2.

- The SDK conformance test (`test-harness/tests`) runs that scenario against the
  mock with its report/pid assertions, then covers `fail`, `close`, `garbage`,
  `bad-version`, `die-after-env`, `die-after-connect`, `die-after-prepare`,
  `exec-fail`, `execute-fail`, `prepare-fail`, and the ODBC 2.x wrappers.
- `descriptor_handles` covers explicit `SQL_HANDLE_DESC` allocation and free:
  the `08003` gate on an unopened or disconnected connection, the `HY010`
  parent rule when the DBC is freed with a live descriptor, disconnect
  invalidation, wrong-type/stale handles, and the absence of any sidecar request
  (the mock's report file is unchanged by host-local descriptor calls). The
  captured `alloc_desc_*`, `free_desc_handle`, `free_dbc_with_live_desc`, and
  `disconnect_with_live_desc` scenarios are replay-covered.
- `statement_free` covers `SQLFreeHandle(SQL_HANDLE_STMT)`: the mock records the
  best-effort `free_stmt` notification, a double free and a null handle return
  `SQL_INVALID_HANDLE`, and a sidecar `free_stmt` failure (`free-stmt-fail`) is
  ignored so the local free still returns success. The allocation gate itself
  is replay-covered by `alloc_stmt_*`.
- `statement_free_stmt` covers `SQLFreeStmt(SQL_DROP)`: the mock records the
  best-effort `free_stmt` notification with non-zero ids, and the handle is
  invalid for later statement calls. The captured `SQLFreeStmt` scenarios
  (CLOSE with and without a cursor, CLOSE then fetch, UNBIND, RESET_PARAMS,
  invalid option, and disconnect invalidation) are replay-covered.
- `SQLCloseCursor` sends the D17 `free_cursor` and discards the buffered
  cursor when one is open; with no cursor it stays host-local at
  `SQL_ERROR`/`24000` and sends nothing, and `SQLFreeStmt(SQL_CLOSE)` with no
  cursor stays success with no effect and no request. A sidecar error keeps the
  buffered cursor open; a transport failure is `08S01` and a missed deadline is
  `HYT00`. `statement_close_cursor_release` pins both release paths through the
  mock report, the no-request paths, and the failure mapping. The captured
  `SQLCloseCursor` scenarios (close after execute, close twice, close then
  fetch/execute, and disconnect invalidation) are replay-covered;
  `sdk/abi-tests` pins the release and the `24000` no-cursor and
  `SQL_INVALID_HANDLE` after-disconnect paths through the DLL.
- `statement_prepare` covers `SQLPrepare`: `HY009` for a null pointer, `HY090`
  for zero or negative lengths, the explicit-length prefix reaching the sidecar
  (asserted through the mock report), prepare twice, prepare after close and
  after `SQLExecDirect`, the `24000` open-cursor gate (fetched and unfetched),
  the prepared-state metadata and `HY010`/`24000` errors, `SQLFreeStmt(SQL_CLOSE)`
  preserving the prepared state, `SQL_INVALID_HANDLE` after disconnect, and the
  `prepare-fail` and `die-after-connect` mock modes. The captured
  prepared-only scenarios replay through the replay tier.
- `statement_execute` covers `SQLExecute`: the never-prepared `HY010` and
  open-cursor `24000` gates, re-execution after both close paths, the prepared
  IRD restore (metadata functions) with `SQLRowCount` back to `HY010`, fetch and
  `SQLGetData` through a prepared execute, the execute-time row counts
  (non-empty `-1`, empty page `0`, prepared non-query `0` executed twice), the
  `SQLExecDirect` replacement, null/bogus handles, and the `execute-fail` and
  `die-after-prepare` mock modes. The captured execute scenarios replay through
  the replay tier.
- `statement_exec_direct` keeps host-only `SQLExecDirect` coverage: `HY009` for
  a null pointer, `HY090` for a bad length, a length above `i16::MAX`, the
  explicit-prefix `FAIL` marker, invalid handles, `SQLDisconnect`
  invalidation, and the `exec-fail` and `die-after-connect` mock modes. The
  captured `exec_direct_*` scenarios cover the rest.
- `statement_fetch` keeps the mock-only `fetch-batches` mode that crosses the
  `FetchRequest` path, plus `SQL_INVALID_HANDLE` after `SQLDisconnect`. The
  captured `fetch_*` scenarios cover end-of-set, before-execute, and empty
  result sets.
- `statement_get_data` keeps the host-defined output translation: full and
  part reads, indicators, a zero-length buffer, target-type and length errors,
  a null target, and `SQL_INVALID_HANDLE` after `SQLDisconnect`. Captured
  `get_data_*` scenarios cover invalid columns, before-fetch, NULL values, and
  consumed columns. A second test drives the mock's `exec-malformed-cell` mode:
  the fetch succeeds and reading the type-mismatched cell is `HY000`.
  `SQLGetData` still reads the buffered cell for a column
  that is also bound; the captured bound-column `07009` is Driver-Manager-only.
- `statement_bind_col` covers column-wise `SQLBindCol`: character/wide and
  fixed-target buffer writes with their indicators, two columns, NULL with and
  without an indicator (`22002`), truncation (`"Al"`, converted length 5,
  `01004`), unbind via a null target and `SQL_UNBIND`, rebind, binding survival
  across close/re-execute, column 0 and out-of-range (`07009`), unknown C
  (`HY003`), negative buffer (`HY090`), the deferred targets binding
  successfully, stale and disconnected handles, and `SQLGetData` still reading
  a bound column. The captured `bind_col_*` scenarios cover the same outcomes
  through the replay tier.
- `statement_bind_parameter` covers the parameter surface:
  `SQLBindParameter` binding, rebinding, and NULL-parameter binding with no
  sidecar request, the reference argument rules (`07009`, `HY003`, `HY004`,
  `HY090`, `HY105`, `HY009`, `HY104`, and `HYC00` for the streamed parameter
  kinds), `SQLNumParams` counting the prepared text's `?` markers after a
  successful prepare (`HY010` before it), and `SQLDescribeParam` reporting the
  mock sidecar's per-marker type/size/digits/nullability, with `07009` for
  parameter 0 and for a number past the markers, `HY000` for malformed
  metadata, and `08S01` when the sidecar exits.
  `statement_parameter_execution` covers the execution half: the host snapshots
  the APD and sends `repeated Parameter` with `SQLExecDirect`/`SQLExecute`, a
  rebound value is sent by the next execute, a NULL binding arrives as a NULL
  cell, character text converts to the bound integer type, `SQL_C_WCHAR`
  follows the same path, an approximate value truncates to an integer,
  data-at-execution enters `SQL_NEED_DATA` and assembles host-side, and a
  successful reply writes back output and input/output values (a deferred
  output C target or a sidecar without `supports_output_parameters` is
  `HYC00`). Unconvertible character values are `22018`/`22001`, and the mock's
  marker-count mismatch is `07002`. The
  SDK unit tests cover the remaining `ColumnSize` truncation and
  `SQL_DEFAULT_PARAM`. The mock and all three samples parse and substitute
  markers; see `docs/tracking/items/`.
- `statement_num_result_cols` covers the host-local `SQLNumResultCols` contract:
  the IRD count after a successful select, 0 after a successful non-query,
  `HY010` before execute and after `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)`,
  `SQL_INVALID_HANDLE` for a stale or disconnected statement, and a null output
  pointer that is not dereferenced. The captured `num_result_cols_*` scenarios
  cover the rest through the replay tier.
- `statement_describe_col` covers the host-local `SQLDescribeCol` contract: the
  IRD name/type/size/digits/nullability for a known result, `01004` with the
  truncated name and full length, a null name buffer that only reports the
  length, `07009` for bookmark 0 and an out-of-range column, `HY010` before
  execute and after both close paths, `07005` after a successful non-query,
  `HY090` for a negative buffer, `SQL_INVALID_HANDLE` for a stale or disconnected
  statement, and null output pointers that are not dereferenced. The captured
  `describe_col_*` scenarios cover the rest through the replay tier.
- `statement_col_attribute` covers the host-local `SQLColAttribute` contract:
  numeric and character fields for a known result, `SQL_DESC_COUNT` ignoring
  the column number and reporting 0 for a successful non-query, `07005` for
  other fields on a non-query, `01004` with `"cus"` and the reference's ANSI
  length 11, a null character buffer that only reports the length, `07009` for
  bookmark 0 and an out-of-range column, `HY091` for an unknown field, `HY090`
  for a negative buffer, `HY010` before execute and after both close paths,
  `SQL_INVALID_HANDLE` for a stale or disconnected statement, and null output
  pointers that are not dereferenced. The captured `col_attribute_*` scenarios
  cover the rest through the replay tier.
- `statement_row_count` covers the host-local `SQLRowCount` contract: `-1` for a
  non-empty SELECT and a successful non-query, `0` for an empty initial result
  page, `HY010` before execute and after `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)`
  or a failed execute, `SQL_INVALID_HANDLE` for a stale or disconnected
  statement, a null output pointer that is not dereferenced, and a count that
  does not change while fetching to the end. The captured `row_count_*`
  scenarios cover the same outcomes through the replay tier.
- `scripts/test.ps1` builds `rust-sidecar.exe` alongside the harness, then runs
  the harness CLI in library and DLL modes against it; the sample crate has no
  dependency on the harness. CI splits the build by profile: `build_debug`
  (`Build (debug)`) runs formatting and lint, builds the test DLL, debug setup
  DLL, and one cargo invocation for the debug harness CLI, mock sidecar,
  `rust-sidecar.exe`, and debug perf tool, plus dm-proxy, smoke-tests the perf
  tool, and uploads the binaries as `flex-odbc-debug-binaries`; `build_release`
  (`Build (release)`) runs `build-sdk.ps1 -SkipSample` for the release DLLs and
  schema, builds the release perf tool with `--locked`, and uploads the DLLs
  and schema as `flex-odbc-release-binaries` and the tool as
  `flex-odbc-perf-release` (the `perf` job downloads it instead of restoring a
  release target cache).
  `unit_test` (`Unit tests`) checks out the full
  history and runs the host unit and proto contract tiers, the server, setup,
  and test-support tests, and the proto schema-compatibility guard after
  `changes` (not `build_debug`); `perf_tests` (`Perf tests`) runs the perf
  benchmark tests; `client-simulator` (E2E
  tests) runs the client simulator crate tests and then
  `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup -ClientSimulator`
  to replay the Power BI fixture through the ODBC Driver Manager; `abi_test`
  runs the ABI tests, the Perf DLL transport parity check, the DLL query tier,
  and the Driver Manager harness tier;
  and the `samples_rust`, `samples_csharp`, and `samples_java` jobs (`Rust
  sample`, `C# sample`, `Java sample`) each build only their own sidecar and
  run the harness in DLL mode against one `--sidecar` command. `conformance`
  does not depend on the build jobs: it starts with the `changes` job and runs
  the harness conformance suite, because the suite builds the test binaries it
  needs and overlaps that compile with the build jobs.

The DLL query tier over gRPC runs inside `abi-test` against the same default
build; gRPC is the only transport, so it needs no separate job or
feature-scoped cache. The local gate runs the same tier: `scripts/test.ps1`
invokes the shared `scripts/abi-query-tier.ps1` in both parallel and sequential
modes, so the CI and local harness argument lists cannot drift. The Rust harness
suite covers mutual TLS against the mock
sidecar, and the C# and Java sample suites cover it in their own sample jobs, so
there is no separate mTLS job. Cargo caches are split by profile and keyed by
`Cargo.lock`: `Windows-cargo-deps-<hash>` holds `~/.cargo/registry` and
`~/.cargo/git` and is saved by `build_debug`; `Windows-cargo-debug-<hash>`
holds `target/debug` and `target/test-dll` and is saved by `build_debug`;
`Windows-cargo-release-<hash>` holds `target/release` and is saved by
`build_release`. Every other job restores the caches it needs, so a job that
finishes first cannot spend minutes compressing a duplicate that the cache
rejects. CI sets `CARGO_INCREMENTAL=0` so the shared `target` stays small and
saves and restores faster.

`crates/flex-odbc-proto/tests/schema_compat.rs` is the wire-compatibility
guard: it compiles `proto/` at `git merge-base HEAD $PROTO_COMPAT_BASE` and at
HEAD with the vendored `protoc`, decodes both `FileDescriptorSet`s, and fails on
a removed message, field number, or enum value, a renamed or renumbered field,
a changed type/label/`oneof` membership, or a base-reserved number reused. CI
sets `PROTO_COMPAT_BASE=origin/main` and checks out the full history so the
merge base resolves; locally without the variable the guard prints a skip note
and passes.

Documentation-only pull requests skip the heavy jobs. The always-running
`changes` job diffs the base against `HEAD` on `pull_request` and `before`
against `sha` on `push` to `main`, and sets `docs_only` only when every changed
path is under `docs/` or ends in `.md`. Rust-read docs (the
`Get-RustSurfaceDocs` list) and paths under
`.claude/`, `config/`, `scripts/`, and `.github/` always count as code even
when they hold markdown;
an all-zero `before`, a diff that cannot be computed, and any other path also
count as code. The build jobs and `conformance` skip through a job-level `if:`
on that output, and the artifact consumers skip because their build jobs are
skipped.

`build_debug` and `build_release` need only `changes` and skip on a
documentation-only diff or a scheduled run. `unit_test` and `perf_tests` need
only `changes`; `installer_build`,
`dev_bundle`, and the three sample jobs need only `build_debug` or
`build_release`; `client-simulator`, `abi_test`, and `perf` need both;
`installer_test` needs `installer_build` and `build_debug`; `dev_bundle`
(`Build developer bundle`) needs `build_debug` and compiles nothing itself.
Those jobs keep the implicit `success()` check, so a failed or skipped
prerequisite skips them without a hand-written condition. `docs_checks`,
`queue_runner_selftest`, `scripts_selftest`, `dependency_scan`, and
`conformance` are independent
parallel checks that gate nothing: `docs_checks`, `queue_runner_selftest`, and
`scripts_selftest` each
take minutes on their own runners, so the build does not wait for them;
`conformance` compiles from the shared Cargo cache, consumes no build artifact,
and overlaps its compile with the build jobs, so gating it on other jobs would
only lengthen the run;
`dependency_scan` produces no artifact. A skipped required check counts as a
pass for branch protection, so `Docs checks`, `Script self-tests`, `Build
(debug)`, `Build (release)`, `Build developer bundle`, `Conformance tests`,
and `Dependency scan` are themselves required checks: a failure in one of them
blocks the merge even though the jobs it skipped report skipped.
`dependency_scan`, `queue_runner_selftest`, and `scripts_selftest` also run
when `changes` fails, so a
failed change detection cannot silently skip a required check.

The
workflow trigger is never filtered: a skipped job is reported as skipped and
satisfies branch protection, while a `paths-ignore` trigger would leave the
required checks unreported. The first post-merge documentation-only pull
request is the live check that the skip works; any change under `.github/`
counts as code, so a workflow change still runs the full suite.

GitHub otherwise titles every run of a commit with that commit's message, so
the runs one pull request starts are indistinguishable in the Actions list.
Each workflow sets `run-name` to its own name followed by the pull request
number, or the branch on push and schedule. The commit message is not used:
its multi-line body renders as an oversized title, and its conventional
scope (`CI:`, `Host:`) reads like a second workflow name.

Dependency updates are automated. `.github/dependabot.yml` groups minor and
patch updates per ecosystem and ignores major bumps, which need code changes
and are taken as an explicit upgrade task; GitHub Actions majors stay enabled
because a stale action runtime breaks CI. `dependabot-auto-merge.yml` enables
auto-merge on each Dependabot pull request, so a grouped update lands as soon
as the required checks pass.

The C# and Java samples implement the same version-1 interface with the same
layers as the Rust sample:

- `samples/csharp-sample/src/Program.cs` is the composition root. `Model/` and
  `Data/` are protobuf-free; `View/` projects onto `Result`/`Page` and builds
  responses; `Backend/ISidecarBackend.cs` is the implementer surface, and
  `Backend/CsvBackend.cs` is the reduced CSV starter (two fixture queries,
  `customer_types` and `longvarchar_20kb`, `HYC00` elsewhere, with the retained `prepare`/`describe_param`
  marker scan in `Model/MarkerScan.cs`); `Controller/RequestRouter.cs` owns
  envelope routing and the per-domain handlers, and `Server/Grpc*.cs` is the
  gRPC server loop, service, and session surface. There is no `OdbcBackend` and
  no `--odbc` flag. Its xunit tests live in `test/Backend`, `test/Controller`,
  `test/Model`, and `test/Server`.
- `samples/java-sample/src/main/java/dev/flexconnect/odbc/Main.java` is the
  composition root with the same packages (`model`, `data`, `view`, `backend`,
  `controller`, `server`). H2 is its backend; `FLEX_ODBC_SAMPLE_BACKEND`
  accepts unset, blank, or `h2`, and any other value is a usage error.
  `server/Grpc*.java` is the gRPC server loop,
  service, and session surface. Its JUnit tests live in
  `src/test/java/dev/flexconnect/odbc/{backend,controller,server,support}`.
  `mvn package` produces the executable `target/java-sidecar.jar` whose manifest
  class is `dev.flexconnect.odbc.Main`.
- The Rust sample is a library (`src/lib.rs`) plus a thin `src/main.rs`; its
  modules are `model`, `data`, `view`, `backend` (the capability-trait
  implementations and `Router` wiring), and `grpc` (the gRPC server).
- The Rust and C# samples' CSV backends load the
  source `customers.csv` and `orders.csv` from `FLEX_ODBC_SAMPLE_DATA` at
  startup and answer the fixture queries with two-row pages. The Java backend is
  H2: it seeds a named in-memory database from the same CSVs and executes the
  normalized ANSI text, with the catalog supplying metadata and escape results.
  The expected JSON/CSV views are tooling-only; the samples never read them.

The query baselines under `test-data/expected/` are SQL Server
captures. `query-baselines.json` is the machine oracle the tests read where
the ODBC reference is silent or explicitly driver-defined; a capture that
contradicts the reference is a documented deviation in `docs/tracking/items/<YYYY-MM>/<id>.md`, not
an expectation. It is `schemaVersion: 2`: each column carries the
`SQLDescribeCol` metadata (`typeCode`, `columnSize`, `decimalDigits`,
`nullable`), a JSON `null` cell is `SQL_NULL_DATA`, and a case may set
`readAs: wchar`. `expected/*.csv` are generated human-readable views (a `NULL`
token marks a NULL cell). The `tools/sqlserver-baseline` console app creates
the `flex_odbc_test` database from the source CSVs, loads them, runs each
case's `# query:` line through the installed SQL Server ODBC driver, and
rewrites both artifacts. It is a local development step, not part of CI. To add
a case, create `expected/<case>.csv` with `# name:`, `# query:`, and optionally
`# readAs:` lines and re-capture.

Function-level expectations follow the same rule: the reference decides
behavior and SQLSTATEs, and the capture is the oracle only where the reference
is silent or explicitly driver-defined. A capture that contradicts the
reference is a documented deviation (possibly an explicit `PENDING_REPLAY`
entry), never the host expectation; record the deviation and proceed, and
escalate only when the reference is genuinely ambiguous. The same tool is an ODBC
application that calls the Driver Manager and records return codes, SQLSTATEs,
diagnostic records, and handle state for a cataloged call sequence. To add an
expectation, add a scenario to
`tools/sqlserver-baseline/Scenarios/<Domain>Scenarios.cs` and re-capture; never
hand-edit the generated JSON. `Catalog.cs` fixes the baseline order. The JSON is
validated in CI by `cargo test -p flex-odbc-test-harness`. `docs/tracking/items/`
records known differences between the capture and the current host behavior.

Baseline commands:

```powershell
dotnet run --project tools\sqlserver-baseline -c Release -- load       # schema + rows
dotnet run --project tools\sqlserver-baseline -c Release -- queries    # query-baselines.json + expected/*.csv
dotnet run --project tools\sqlserver-baseline -c Release -- functions  # function-baselines.json
dotnet run --project tools\sqlserver-baseline -c Release -- all        # one load, both captures
```

Cross-implementation conformance uses the harness CLI (`test-harness`):
`flex-odbc-test-harness` runs the lifecycle against every command in
`FLEX_ODBC_CONFORMANCE_SIDECARS` (or repeated `--sidecar` arguments), either
through the linked library (`--library`) or a built DLL (`--dll <path>`). CI's
`build_debug` job uploads the harness executable and test DLL as the
`flex-odbc-debug-binaries` artifact. The `samples_rust`, `samples_csharp`, and
`samples_java` jobs (`Rust sample`, `C# sample`, `Java sample`) download it,
each build only their own sidecar, and run the downloaded harness in DLL mode
against one `--sidecar` command through `scripts/sample-conformance.ps1`. A
no-tier invocation is now the unified run, so every sample selects its tiers
explicitly: the Rust and C# starters run `--queries --case customer_types
--case longvarchar_20kb` (no function-replay wave, ADR 0015), and the Java sample keeps the strict
`--replay --queries --parameters` tiers. The lifecycle is step 0 of each run.
All three jobs run on Windows. `tests/` itself stays SDK-only (mock sidecar).

Enumeration is not an ODBC function, so the CLI tiers do not drive it.
`test-harness/tests/setup_schema_enumeration.rs` runs the host's setup probe
against every command in `FLEX_ODBC_CONFORMANCE_SIDECARS` (skipping when the
variable is unset), so a local cross-implementation run exercises the probe
against the configured samples. Adoption is per sample: the Java H2 starter
advertises `supports_enumeration` and serves `SCHEMAS`, and the Rust and C# CSV
starters omit the bit and refuse an unexpected probe with `HYC00`
(`docs/test-specs/phase-6/schema-enumeration-samples.md`).

The harness also has an opt-in Driver Manager tier,
`flex-odbc-test-harness --dm --dsn <name>`, which drives the environment and
connection lifecycle through `odbc32.dll` against an already-registered driver
and DSN: `SQLAllocHandle(ENV)`, `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION,
SQL_OV_ODBC3)`, `SQLAllocHandle(DBC)`, `SQLConnectW`, `SQLDisconnect`, and both
frees. Between `SQLConnectW` and `SQLDisconnect` it runs the query flow on the
same connection: the three `query_cases()` execute with `SQLExecDirect` and
their rows are read with `SQLGetData(SQL_C_CHAR)` and compared with
`query-baselines.json`; `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`,
and `SQLRowCount` are checked; one case also runs `SQLExecDirectW`,
`SQLDescribeColW`, and `SQLColAttributeW`; and `SQLBindCol`/`SQLFetch` are
covered through a mixed integer/bit/double binding, a NULL cell, and
character/wide truncation. It then drives the wide entrypoint application case:
`SQLDriverConnectW` with a short, exact-fit, null, and zero-length output buffer
and with null or negative arguments, each on its own DBC freed inside the case,
and `SQLColAttributeW` with byte-counted `SQL_DESC_NAME` and a numeric
`SQL_DESC_COUNT` that ignores the character arguments. It then covers
diagnostics: a statement error is
triggered and its records are walked with `SQLGetDiagRec`/`SQLGetDiagField`
(header and record fields, ANSI and wide, and ANSI/wide truncation). Finally it
checks the disconnect/cleanup sequence: freeing the ENV with a live DBC is
`HY010`, freeing a connected DBC with no statements is `HY010`, freeing the
DBC with a live statement is `HY010`, the first disconnect
succeeds, and a second disconnect is `08003`. It prints `PASS` per step and
exits 0, prints `SKIP` with the reason and exits 0 when the host or the
registration is unavailable, and prints `FAIL <step>: <SQLSTATE> <message>` and
exits 1 otherwise. Only `IM002`/`IM003` from the first `SQLConnectW` diagnostic
are skips; `IM004`/`IM005`/`IM006` and all driver, statement, or transport
errors after that fail. `--dm` conflicts with `--library`, `--dll`, a tier
selection, and `--sidecar`; `--dsn` requires `--dm`, and the Driver Manager
path requires
no sidecar command because the driver discovers its own.
`scripts/test-dm.ps1` provisions the registration and invokes it. The `abi-test`
job runs it at the end on every push to `main` and every pull request against a
GitHub-hosted `windows-latest` runner: `.\scripts\build-sdk.ps1` stages the
DLLs and the config, then
`.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` requires an
elevated runner, registers the driver under HKLM and the test DSN as a user
DSN under HKCU, requires the run to pass, and verifies the cleanup. The E2E job
runs the same script with `-ClientSimulator` to replay the Power BI fixture
over the DM. Extend the same tier to unixODBC when Linux support lands (#4):
registration via `odbcinst.ini`, the 32-bit `SQLWCHAR` difference, and
DM-specific behavior must be covered there as well.

For a non-elevated local lane, run the script once with `-Persist` from an
elevated shell to write a per-worktree persistent registration: the driver
values, the `ODBC Drivers` value, the HKCU user DSN, and a persistent
`%LOCALAPPDATA%\flex-odbc-dm\<DriverName>\` state directory holding a ~365-day
self-signed `localhost`/`127.0.0.1` certificate, its key, a token, and
`provisioning.json` with the free loopback port. The lane then runs
`.\scripts\test-dm.ps1 -RequireRun` without elevation and without `-Provision`.
Auto-detection sees the state file, validates it and the recorded files against
the staged paths and the registration, treats the registration as read-only
input, starts the mock sidecar on the recorded fixed port (with a bounded
rebind retry for a listener still closing from the prior run) under the
persisted certificate/key/token, injects the persisted certificate through the
`test-trust-roots` seam, and reaps the server and per-run logs in `finally`. It
writes no registry key. The state is per worktree because the recorded DLL paths
point into that worktree; the HKLM key is global per `-DriverName`, so
concurrent worktrees pass distinct names. The lane fails once the certificate is
within a day of expiry; rotate with `-Unpersist` then `-Persist`, which also
picks a new port and token. `-Unpersist` (elevated) removes exactly what
`-Persist` recorded, and refuses to touch a registration that no longer matches
the record. `-SetupSmoke` fails while persistent provisioning exists, because
`odbcad32.exe` cannot trust the self-signed certificate.

### Running

```powershell
cargo test -p flex-odbc --lib                                  # unit only
cargo build --release -p flex-odbc-setup                       # flex_odbc_setup.dll (setup ABI)
cargo build -p flex-odbc-test-harness                          # CLI + mock sidecar (ABI needs it)
cargo test -p flex-odbc-rust-sample -- --test-threads=1        # sample unit tests
cargo test -p flex-odbc-abi-tests                              # ABI (build both DLLs first)
cargo test -p flex-odbc-test-harness -- --test-threads=1       # harness unit + SDK -> mock
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj    # C# sample, including gRPC
mvn -B -f samples\java-sample\pom.xml verify                   # Java sample, including gRPC and checkstyle
.\scripts\start-sidecar.ps1                                    # start the Java H2 sidecar from the registered driver material
.\scripts\start-sidecar.ps1 -Implementation rust -Build        # build and start the reduced Rust CSV starter
.\scripts\start-sidecar.ps1 -DryRun                            # resolve the registration and print the command only
.\scripts\test.ps1                                             # Rust, all samples, replay, queries, exports
.\scripts\gate.ps1                                             # fmt + clippy + test.ps1 -Parallel with docs checks concurrent with the build only; docs-only and scripts-only skip Rust, scripts-only runs the CI script self-tests, a later docs or scripts fix reuses the last green Rust tier, and the audit-ledger and fixture-freeze guards still run
.\scripts\gate.ps1 -Full                                       # force the complete gate even for a docs-only or scripts-only diff or a matching green cache
.\scripts\gate.ps1 -SelfTest                                   # docs-only, scripts-only, tiered reuse, script self-test plan, and task-id self-tests
.\scripts\gate.ps1 -Security                                   # the gate plus cargo deny check (needs cargo-deny)
.\scripts\test.ps1 -Parallel                                   # same gate, throttled parallel test and harness processes
.\scripts\test.ps1 -SelfTestJobTimeout                         # per-job timeout self-test (no build, no network)
.\scripts\audit.ps1 -Kind document                             # cumulative doc-vs-code audit; commits the result, adds accepted code findings to the queue
.\scripts\audit.ps1 -Kind document -NoQueue                    # same, but print the -AddTask commands instead
.\scripts\audit.ps1 -Kind architecture                         # cumulative architecture audit; commits the result
.\scripts\audit.ps1 -Kind memory                               # cumulative memory audit; proof-status findings, measurement queued
.\scripts\audit.ps1 -Kind memory -WhatIf                       # print the brief; run nothing
.\scripts\audit.ps1 -Kind performance                          # cumulative performance audit; measures report-only, commits the ledger
.\scripts\audit.ps1 -Kind performance -NoQueue                 # same, but print the -AddTask commands instead
.\scripts\audit.ps1 -Kind compliance                           # cumulative ODBC compliance and diagnostics audit
.\scripts\audit.ps1 -Kind ffi                                  # cumulative FFI, ABI, and panic-safety audit
.\scripts\audit.ps1 -Kind design-patterns                      # cumulative module-level design-patterns audit
.\scripts\audit.ps1 -Kind concurrency                          # cumulative concurrency and thread-safety audit
.\scripts\audit.ps1 -Kind test-quality                         # cumulative test-quality and coverage audit
.\scripts\audit.ps1 -Kind wire-protocol                        # cumulative wire-protocol compatibility audit
.\scripts\audit.ps1 -Kind document -WhatIf                     # print the brief; run nothing
.\scripts\audit.ps1 -Kind backlog                              # cumulative backlog audit (grooming); commits the item store and views on the audit branch
.\scripts\backlog-audit.ps1 -WhatIf                            # print the backlog audit brief; run nothing
.\scripts\update-tracking.ps1                                  # regenerate the tracking views from docs/tracking/items/
.\scripts\check-tracking.ps1 -SelfTest                         # tracking store and view guard self-test
.\scripts\check-audit-deliverable.ps1 -SelfTest                # guard self-test (no git, no network)
cargo install cargo-deny --locked --version 0.22.3             # once per machine for the security scan
cargo deny check                                               # advisories, licenses, sources, and bans
cargo +nightly fuzz run protobuf                               # fuzz the protobuf envelope decode
cargo +nightly fuzz run config                                 # fuzz the ODBCINST-free config parsers
.\scripts\build-sdk.ps1 -Register                              # build, provision local TLS material and trust, and register the 64-bit driver locally (elevated)
.\scripts\build-sdk.ps1 -SelfTest                              # unprivileged self-test of the local TLS provisioning helpers
.\scripts\cleanup-local.ps1 -WhatIf                            # preview leftover worktree/target/branch cleanup; no destructive action
.\scripts\cleanup-local.ps1                                    # clean up, prune stale target build units, delete merged local branches
.\scripts\cleanup-local.ps1 -CleanTarget                       # remove whole target directories instead of pruning
.\scripts\cleanup-local.ps1 -Register                          # re-register from the primary main checkout, then clean up
.\scripts\cleanup-local.ps1 -SelfTest                          # target-selection self-test (no git, no network)
.\scripts\test-dm.ps1                                          # DM lifecycle + query coverage against an already-provisioned DSN
.\scripts\test-dm.ps1 -Persist                                 # one-time persistent provisioning for this worktree (elevated)
.\scripts\test-dm.ps1 -RequireRun                              # non-elevated lane against the persistent registration
.\scripts\test-dm.ps1 -Unpersist                               # remove the persistent provisioning (elevated)
.\scripts\test-dm.ps1 -Provision                               # create the missing HKLM driver and HKCU DSN (elevated), run, clean up
.\scripts\build-sdk.ps1; .\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup   # the DM sequence CI's abi job runs at the end
.\scripts\test-dm.ps1 -SetupSmoke                              # interactive odbcad32 Test-button smoke (local only)
.\scripts\test-dm.ps1 -SelfTest                                # unprivileged provisioning/state self-test
dotnet run --project tools\sqlserver-baseline -c Release -- all   # re-capture both baselines
```

`-Parallel` runs the package tests, each harness test target, and the harness matrix as separate processes, at most `-Throttle` (default 4) at a time. It covers the same tiers as the sequential gate; the default stays the handoff gate.

`-BuildOnly` builds the harness, mock sidecar, and `target\debug\rust-sidecar.exe` and exits before the suite; `-SkipBuild` reuses existing artifacts and requires `target\debug\rust-sidecar.exe` to exist.

Every parallel job has a wall-clock bound: package jobs 900 s and harness tiers 1200 s. `-JobTimeoutSeconds <n>` overrides both (`0` disables the bound). A job past its bound is killed as a process tree, appends one `[timeout] <job>: killed after <n>s (process tree)` line to its log, and the job prints `TIMEOUT (<n>s)` and fails with exit `124`, so a wedged test fails the gate fast instead of blocking it. The in-job bound is the primary timeout; the parallel loop also stops a helper that wedges past its bound plus a 30 s grace and records the same `124`.

`gate.ps1 -Security` adds `cargo deny check` (advisories, licenses, sources, and
bans) and fails with install instructions when `cargo-deny` is absent. It runs
before the docs-only early return, so an explicit `-Security` always scans; the
default gate stays offline. The CI `Dependency scan` job runs
`cargo deny check advisories licenses sources` on `ubuntu-latest` for every pull
request and push that is not documentation-only and on a weekly schedule; it
reads `Cargo.lock`, so it needs no Windows build. `.github/dependabot.yml` opens
weekly grouped update PRs for Cargo, NuGet, Maven, and GitHub Actions.

The `fuzz/` crate is a separate workspace (excluded from the root workspace)
with `cargo-fuzz` targets for the protobuf `Request`/`Response` decode path and
the pure config parsers, seeded from `fuzz/corpus/`. The `Fuzz` workflow runs a
bounded nightly sweep of the `protobuf` target weekly and on manual dispatch,
never as a PR gate; the `config` and `sql_normalize` targets need the
Windows-only host crate and are not built on the Linux runner. The
`CodeQL` workflow analyzes the Rust workspace (`build-mode: none`, scoped by
`.github/codeql/codeql-config.yml` to shipped and core code, including the
dev-bundle binaries) and the GitHub Actions workflows (buildless) on pull
requests and pushes to `main` that change more than documentation, and weekly,
and uploads its SARIF to code scanning; neither job is a required check. The
coverage decision is in `docs/developer/static-analysis.md`. The reviewer
checklist is `docs/developer/security-review.md`.

The `Scorecard` workflow runs the OpenSSF Scorecard weekly and on
branch-protection changes, uploads the SARIF result to code scanning, and
publishes the score to the public OpenSSF API that backs the README badge.

`scripts/cleanup-local.ps1` acts on the primary worktree resolved from
`git worktree list` for worktree, path, and branch cleanup, and on every
worktree (or the ones named by `-Worktree`) for target cleanup. It refuses
unless the primary is on `main` and clean (`-Force` downgrades a refusal to a
warning). A live queue runner or claimed task is reported but does not block
worktree, path, target, or branch cleanup: the hard-coded keep list protects the
active lane worktrees and `.local/queue`, and only `-Register`/`-RegisterOnly`
refuse while a lane is live. Target cleanup prunes stale cargo build-unit
directories and incremental caches, removes stray top-level `target\` entries,
and with `-CleanTarget` removes the whole target directory; it refuses while
cargo or rustc is running. Merged local `feat/*` and `fix/*` branches that are
checked out nowhere are deleted by default (`-PruneBranch` limits the set,
`-NoPruneBranches` skips it). `-WhatIf` previews every removal and branch
delete and runs no build or registry write.

Cross-implementation conformance needs the sidecar artifacts built and their
commands configured:

```powershell
$env:FLEX_ODBC_CONFORMANCE_SIDECARS = @(
  "target\debug\rust-sidecar.exe",
  "dotnet samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll",
  "java -jar samples\java-sample\target\java-sidecar.jar"
) -join "`n"
# The reduced Rust starter (ADR 0015) runs the lifecycle plus its fixture query cases.
cargo run -p flex-odbc-test-harness -- --library --queries --case customer_types `
  --case longvarchar_20kb --sidecar "target\debug\rust-sidecar.exe"
# The Java sample runs the strict tiers; a no-tier invocation is the unified run.
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll --replay --queries --parameters `
  --sidecar "java -jar samples\java-sample\target\java-sidecar.jar"
```

A no-tier invocation is the unified run: lifecycle step 0 plus every tier. The
deprecated `--replay`/`--queries`/`--parameters` aliases still select one tier
each (they are hidden from `--help`), and `--scenario`/`--case` filter the
function-replay and query tiers for bisection. Every tier prints a stable
`SUMMARY tier=<tier> ...` line.

The harness sets `FLEX_ODBC_SAMPLE_DATA` to `test-data` for every
sidecar it starts, so the CSV-backed samples need no manual environment.
`cargo test -p flex-odbc-test-harness` builds the mock sidecar for its own
tests; the ABI tests need that binary and `flex_odbc.dll` from a prior
`cargo build`.
`dll_path()` loads the most recently built of the release and debug DLLs
(override with `FLEX_ODBC_DLL`), so build the profile you mean to
test; `scripts/test.ps1` builds `--release` first and is the reliable entry
point. `scripts/test.ps1` builds the Rust, C#, and Java samples and runs the
DLL and library tiers against each (the starters query-only, Java strict).

The conformance tests set process-global environment variables that started
sidecars inherit (`FLEX_ODBC_ODBCINST_ROOT`, `MOCK_SIDECAR_*`,
`FLEX_ODBC_SAMPLE_DATA`), so run the workspace with `--test-threads=1`.

### The mock sidecar

`test-harness/src/bin/mock_sidecar.rs` is a test fixture, not a test. Its behaviour is selected
with `MOCK_SIDECAR_MODE` (`ok`, `fail`, `exec-fail`, `fetch-batches`, `close`,
`garbage`, `bad-version`, `die-after-env`, `die-after-connect`,
`free-stmt-fail`, `get-info-fail`, `get-info-malformed`), plus
`MOCK_SIDECAR_REPORT` and `MOCK_SIDECAR_PIDFILE` for assertions. The
`auth-none`, `auth-material-only`, `auth-config-only`, `auth-both`,
`auth-config-empty`, `auth-config-fail`, `auth-config-malformed`,
`auth-config-hang`, `auth-reject`, and `auth-record` modes add the hello
capability bits, an `auth_config` reply, and connect validation;
`MOCK_SIDECAR_AUTH_METHODS`, `MOCK_SIDECAR_AUTH_REQUIRED`, the
`MOCK_SIDECAR_AUTH_OAUTH2_*` provider keys, and
`MOCK_SIDECAR_AUTH_REJECT_FAMILY` shape the reply. The full mode table is
`docs/test-specs/phase-8/README.md`. `exec_direct` returns a `Result` and a `Page` for queries (typed
cells: integer, decimal, double, bit, text, timestamp, binary) and a bare
success for the `set nocount on` non-query. The three golden query
cases hard-code the rows captured in
`test-data/expected/query-baselines.json`; `test-harness/tests/query_baseline_replay.rs`
fails if they drift. The one- and two-column customer, name, and NULL shapes
answer the function-replay scenarios. `fetch` returns the next `Page` or an empty one,
and `fetch-batches` splits the rows between the `exec_direct` page and one
`fetch` page (`has_more = true` on the first).
`exec-fail` answers `exec_direct` with the
`MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE` record; `garbage` answers with a
well-formed reply carrying invalid protobuf, so the host's decode path is
exercised; `bad-version` completes the handshake with the wrong protocol
version; `die-after-env`/`die-after-connect` exit after that operation's
response to exercise the mid-session `08001` paths.

### Not covered yet

- ODBC asynchronous execution (`SQL_ATTR_ASYNC_ENABLE`, `SQL_STILL_EXECUTING`,
  `SQLCompleteAsync`).
- gRPC deployment automation: the transport, TLS/mTLS/token client,
  Rust/C#/Java server SDKs, end-to-end conformance, and the operator guide
  ([docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md)) are landed.
  Endpoint provisioning, certificate and token distribution/rotation,
  authorization policy, and audit shipping remain deferred operator tooling
  (ADR 0007, ADR 0008).

## Formatting and lint

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Agent tooling (Claude Code)

The repository ships `.claude/` so a Claude Code session follows the same
process on every machine:

- `.claude/settings.json` — shared `allow`/`deny` permissions (read-only git,
  cargo, dotnet, mvn, `scripts/*.ps1`, the Microsoft ODBC reference host).
- `.claude/agents/*.md` — the tester, coder, and reviewer roles from
  `docs/developer/agent-briefs.md`, the task-queue architect and planner, the
  architect-dispatched `task-triage` and `task-pr-watcher` leaves, and the
  architecture-cartographer, architecture-evaluator, document-cartographer,
  document-evaluator, security-cartographer, security-evaluator,
  workflow-cartographer, workflow-evaluator, memory-cartographer,
  memory-evaluator, performance-cartographer, performance-evaluator,
  backlog-cartographer, and backlog-evaluator roles, each with its tool list
  and a `model` alias.
- `.claude/rules/` and `.claude/skills/` — path-scoped rules and the test
  authoring, architecture-audit, document-audit, CodeQL-triage, security-audit,
  workflow-audit, memory-audit, performance-audit, compliance-audit, ffi-audit,
  design-patterns-audit, concurrency-audit, test-quality-audit,
  wire-protocol-audit, and backlog-audit skills.
- `.claude/skills/architecture-audit/` and `.claude/skills/document-audit/` —
  each spawns a cartographer/evaluator pair, reconciles at most two
  counter-rounds, and writes a cumulative deliverable
  (`docs/audits/architecture/agreed-findings.md` with `ARC` IDs,
  `docs/audits/architecture/doc-code-audit.md` with `DOC` IDs). `scripts/audit.ps1
  -Kind architecture|document` runs one locally with a snapshot/restore guard,
  commits the deliverable and doc edits when the guard passes, and queues
  accepted code findings by default (`-NoQueue` prints them);
  `scripts/check-audit-deliverable.ps1` is the deterministic guard, and
  `gate.ps1` runs it before the docs-only early return. The security, workflow,
  memory, performance, compliance, ffi, design-patterns, concurrency,
  test-quality, and wire-protocol audits use the same three-stage pattern:
  their ledgers are `docs/audits/security/agreed-findings.md` (`SEC` IDs),
  `docs/audits/workflow/agreed-findings.md` (`WFL` IDs),
  `docs/audits/memory/agreed-findings.md` (`MEM` IDs),
  `docs/audits/performance/agreed-findings.md` (`PRF` IDs),
  `docs/audits/compliance/agreed-findings.md` (`CMP` IDs; the 2026-12-16 Grok intake
  is `CMP001`–`CMP024`, new findings continue from the next unused number),
  `docs/audits/ffi/agreed-findings.md` (`FFI` IDs; the 2026-12-16 Grok intake is
  `FFI008`–`FFI013`, `FFI018`–`FFI039`, `CON011`), `docs/audits/design-patterns/agreed-findings.md` (`DP` IDs),
  `docs/audits/concurrency/agreed-findings.md` (`CON` IDs),
  `docs/audits/testing/agreed-findings.md` (`TST` IDs), and
  `docs/audits/wire/agreed-findings.md` (`WIR` IDs), selected with `-Kind`.
- `.claude/skills/compliance-audit/` — ODBC 3.5 compliance and the
  error/diagnostics surface: handle state transitions, SQLSTATE mapping,
  `SQLGetDiagRec`/`SQLGetDiagField`, truncation, redaction, `HY000` fallbacks,
  buffer and encoding rules, fetch and parameter edge cases,
  `SQLGetInfo`/`SQLGetFunctions` answers, escape translation, and
  autocommit/transactions. The reference decides; a capture is the oracle only
  where the reference is silent or driver-defined.
- `.claude/skills/ffi-audit/` — panic containment at every export and Win32
  callback, raw pointer and slice validation, handle validity and
  use-after-free, ABI widths, calling conventions and the export table, and
  module-pin, thread-join, class-registration, and DLL-unload edges.
- `.claude/skills/design-patterns-audit/` — module-level design: cohesion,
  coupling and cycles, visibility, state-machine ownership, stringly-typed
  dispatch, error-type consistency, and domain placement.
- `.claude/skills/concurrency-audit/` — lock ordering, locks held across I/O,
  cancel/free/fetch races, `Send`/`Sync`, atomics and memory ordering, async
  cancellation, task lifetime, and deadlocks.
- `.claude/skills/test-quality-audit/` — tautological or assertion-free tests,
  flaky timing and process-global state, missing refusal and error-path
  coverage, baseline and `PENDING_REPLAY` drift, tier placement, and test
  isolation.
- `.claude/skills/wire-protocol-audit/` — proto field numbers and wire types,
  backward and forward compatibility, capability negotiation and version
  pinning, Rust/C#/Java server SDK and mock parity, and wire-rule drift.
- `.claude/skills/security-audit/` also carries the resilience lens (TLS,
  OAuth, launch/trust, server auth and caps, wire resilience) and the
  supply-chain coverage lens (`deny.toml`, the CI `dependency_scan` job,
  Dependabot, Scorecard, the detached `fuzz/Cargo.lock`, and the NuGet/Maven
  dependency files). The CI job stays the deterministic gate; the audit checks
  coverage and policy drift.
- `.claude/skills/performance-audit/` — measures the SDK hot paths with the
  report-only `flex-odbc-perf` tool, records `PRF` findings with the command,
  report, machine tag, and commit, and writes
  `docs/audits/performance/agreed-findings.md`. `scripts/audit.ps1 -Kind performance`
  runs it with a 180-minute default, and the evaluator is the one audit agent
  allowed to build and run the benchmark; it never edits code or a baseline.
- `.claude/skills/backlog-audit/` — runs the deterministic scan
  (`tools/backlog-dashboard/backlog_scan.py`), then the cartographer/evaluator
  pair, and writes a verdict onto every non-terminal item in
  `docs/tracking/items/` and adds grooming findings (`G<n>`) as items: Priority
  (`high`/`medium`/`low`), Effort (`S`/`M`/`L`), a one-line rationale,
  evidence, and an action or trigger. `scripts/backlog-audit.ps1` (also
  `scripts/audit.ps1 -Kind backlog` and the dashboard's **Groom** button)
  snapshots the write surface, runs the audit, restores on a lost prior id or
  broken invariant, commits only the item store and generated view on the
  audit branch, and never pushes. `scripts/check-tracking.ps1`
  is the guard; `-RequireAllOpen` is wrapper-only. The store model and the
  generated views are described in `docs/tracking/README.md`.
- `scripts/queue-runner.ps1` — the durable task runner, in one or two lanes:
  `-QueueNumber 1|2`, `-Status`, `-Progress`, and the lane stop sentinels.
  `scripts/queue-control.ps1` owns every operator mutation and the locked
  `-Checkpoint`; `scripts/queue-proposer.ps1` is the proposal-only planning
  pass and never writes `tasks.json`; `scripts/queue-monitor.ps1` repairs
  settled blocked tasks and tops up a drained lane through that proposal path
  and the add-only apply.
- `docs/developer/queue-progress.md` — the progress-event contract between the task
  architect and `scripts/queue-runner.ps1`.
- `docs/developer/queue-lanes.md` — the lane model, the shared absolute `-QueuePath` and
  queue lock, the branch-from-`origin/main` rule, and delivery without a local
  `main` checkout.

`.claude/settings.local.json` is per-machine and gitignored. Keep provider and
model pinning there, never in the checked-in files.

An agent's `model` is an alias (`haiku`, `sonnet`, `opus`), a full model ID, or
`inherit`. An alias is resolved through Claude Code's environment, so a
contributor can run the agents on any Anthropic-API-compatible provider without
editing the agent files. For example:

```json
{
  "model": "opus",
  "env": {
    "ANTHROPIC_BASE_URL": "https://<gateway>/api",
    "ANTHROPIC_API_KEY": "",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL": "<model for the tester>",
    "ANTHROPIC_DEFAULT_SONNET_MODEL": "<model for the coder>",
    "ANTHROPIC_DEFAULT_OPUS_MODEL": "<model for the architect and reviewer>",
    "CLAUDE_CODE_SUBAGENT_MODEL": "<default for other subagent types>"
  }
}
```

Precedence: a spawn-time model, then the agent's `model`, then
`CLAUDE_CODE_SUBAGENT_MODEL`, then the main session. Setting
`CLAUDE_CODE_SUBAGENT_MODEL_FORCE=1` overrides the per-agent field entirely.
`CLAUDE_AUTOCOMPACT_PCT_OVERRIDE` is a percentage of the context window, so a
smaller window compacts sooner.

The example leaves `ANTHROPIC_API_KEY` empty. Set the real key in your shell
profile or with `apiKeyHelper`; an `env` value is written literally (no `$VAR`
expansion) and overrides the same variable from the shell, so never paste a key
into this file.

```powershell
# PowerShell $PROFILE
$env:ANTHROPIC_API_KEY = '<your key>'
```

`ANTHROPIC_AUTH_TOKEN` is the equivalent variable for a proxy that accepts a
bearer token.

None of this is required to build or test. The build, harness, and samples never
read these settings, and a contributor who does not use Claude Code can ignore
`.claude/` entirely.

## Protocol notes

- Wire format: the version-1 `Request`/`Response` envelope
  (`protocol_version = 1`, `request_id`, `oneof` body) carried by the unary
  `Sidecar.Call` RPC over TLS gRPC.
- One gRPC channel per environment: `SQLAllocHandle(ENV)` opens the channel and
  runs `hello` + `alloc_env`; `SQLFreeHandle(ENV)` runs `free_env` and closes
  the channel. `SQLDisconnect` leaves the session up.
- Data dispatch is ordered: one data request outstanding per environment,
  answered in order. The request id is echoed and validated. Each request
  carries the deadline its ODBC attribute defines; on a missed deadline the
  host cancels the in-flight RPC and keeps the session. Cancellation is a
  capability-negotiated out-of-band `cancel` call with one control slot
  (ADR 0002, ADR 0007).
- `Cell` carries a typed `Value` at field 4 (integer, `DecimalValue`,
  double, bit, text, `TimestampValue`, or binary); fields 2/3 are reserved. The
  host validates the variant against the column's SQL type family and converts
  it to the C target `SQLGetData` requests under `sdk/src/odbc/convert/`.
  `SQL_C_CHAR`/`SQL_C_WCHAR` text is canonical ODBC (bit `0`/`1`, decimals at
  their exact scale, doubles in shortest round-trip form, and
  `YYYY-MM-DD HH:MM:SS[.f...]` timestamps using the column's fractional digits);
  the fixed integer, float/double, bit, and date/time/timestamp targets are
  range- and truncation-checked.
- **Synchronization is a host choice, not a Driver Manager rule.** The DM
  enforces per-handle function-sequence rules (`HY010`) but explicitly permits
  out-of-band `SQLCancel`/`SQLCancelHandle`; different connection handles may run
  concurrently subject to the driver's thread-safety level. The per-environment
  serialization here is deliberate (one data request, ADR 0002). Separately, the
  sidecar enforces the advertised `SQL_MAX_CONCURRENT_ACTIVITIES = 1`: while one
  statement on a connection has results pending, another statement's
  cursor-opening operation returns the backend's busy SQLSTATE (D17).
- Fetch is pull/unary: the host sends a fetch request only from `SQLFetch` when
  the buffered `Page` reports `has_more`, with no server streaming or prefetch.
  The cursor advances over the `Page` buffered by `SQLExecDirect`, keeping the
  statement's `Result` metadata; `SQLGetData` reads columns from that page in
  the supported C target types, and `SQLFetch` writes the same row into the
  ARD's column-wise `SQLBindCol` buffers.
  Bulk reads are host-driven: the host asks for `PAGE_SIZE` (500) rows per page
  in `ExecDirectRequest`/`FetchRequest`.
- The 64 MiB message bound applies to every `Call`; an oversized message is a
  protocol error. See `docs/adr/0001-sidecar-per-environment.md` and the table
  in `sdk/src/ipc/mod.rs`.
