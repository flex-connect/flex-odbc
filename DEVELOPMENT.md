# Development guide

How the repository is organised, how the driver is layered, and how the tests are
split. For prerequisites and build commands see [BUILD.md](./BUILD.md); for the
contribution process see [CONTRIBUTING.md](./CONTRIBUTING.md).

## Repository layout

```
Cargo.toml                 workspace (resolver 3, edition 2024)
rust-toolchain.toml        pinned stable toolchain
proto/*.proto              sidecar contract (driver.proto + domain messages)
sdk/                       the driver crate -> flex_odbc.dll
  src/lib.rs               module tree and 64-bit guard
  src/odbc/ffi/            C ABI entrypoints, validation, pointer marshalling
  src/odbc/connect.rs      connection-open orchestration and DSN resolution
  src/odbc/response.rs     reply mapping to return codes and diagnostics
  src/odbc/handles/        registry, env, connection, statement, descriptor
  src/odbc/auth.rs         data-source auth: inference, secrets, wire material
  src/oauth/               OAuth2 engine: presets, discovery, PKCE, token, cache
  src/ipc/                 gRPC transport seam (`grpc.rs`): TLS, `Sidecar.Call`
  src/sidecar.rs           sidecar composition: one gRPC session per environment
  src/session.rs           transport-agnostic dispatch (waiters, slots)
  src/transport.rs         endpoint grammar, loopback, TLS/token client plan
  src/secret.rs            redacted, zeroizing secret wrapper
  src/config.rs            driver configuration discovery (ODBCINST.INI)
  src/setup_engine/        setup engine: schema, DSN registry, provider, dialog
    dialog/                shared dialog model and Win32 adapter (`win32.rs`)
  src/platform.rs          Windows helpers (module path, command line, registry)
crates/flex-odbc-proto/    prost-generated protocol types
crates/flex-odbc-server/   Rust gRPC server SDK for sidecars
crates/flex-odbc-test-support/  test-only environment guard (ABI and harness)
test-harness/              shared harness (lib + CLI) and SDK conformance tests
  tests/                   SDK conformance against the mock sidecar
  src/bin/mock_sidecar/    protocol-speaking test double (binary)
  src/bin/stub_setup_provider.rs  setup provider test double (binary)
tools/sqlserver-baseline/  captures query and function baselines from SQL Server
tools/client-simulator/    DM trace extract and replay fixtures
tools/perf/                flex-odbc-perf benchmark (ADR 0016)
tools/dm-proxy/            Driver Manager call tracer (standalone workspace)
tools/backlog-dashboard/   local tracking-store scanner and dashboard
sdk/abi-tests/             loads the built DLL and checks the C ABI (SDK)
setup/                     flex_odbc_setup.dll: ConfigDSN/ConfigDSNW
samples/                   sidecar samples, each with its own source and tests
  rust-sample/src/         Rust sidecar: library + thin binary (MVC layers)
  csharp-sample/           C# sidecar (src/ and test/)
  java-sample/             Java sidecar (src/main and src/test)
scripts/                   build, test, tool setup, gate, and queue control
config/setup-schema.json   setup dialog schema staged beside the driver
docs/                      documentation tree; audience index in docs/README.md
test-data/                 shared fixtures: customers.csv, orders.csv, expected/
  expected/                captured baselines (JSON) and query result CSVs
installer/                 WiX MSI definition, assets, and custom-action crate
fuzz/                      cargo-fuzz targets and corpus
.github/                   CI workflows, CodeQL, templates, CODEOWNERS
.claude/                   agent rulebook and harness configuration
  rules/                   path-scoped rules (ODBC, wire, config, replay)
  agents/                  subagent prompts (architect, tester, coder, ...)
  skills/                  skills (odbc-test-author, audit, adr-grill, ...)
  hooks/                   guard hooks (read guard, worktree isolation, edits)
  commands/                slash commands (queue and audit commands)
  settings.json            shared harness settings
.config/dotnet-tools.json  pinned .NET tool manifest
.vscode/extensions.json    recommended editor extensions
.local/                    untracked local state: queue, gate cache, logs
.worktrees/                untracked git worktrees (lanes and ad-hoc runs)
target/                    untracked Cargo build output
```

Three crate boundaries are deliberate:

- `crates/flex-odbc-proto` is standalone because the host, the harness, and the
  Rust sample all consume the same generated bindings without depending on the
  driver crate.
- `crates/flex-odbc-test-support` holds test-only helpers, currently the
  `EnvGuard` that restores process-global environment variables, shared by the
  harness library and the ABI tests without either depending on the other.
- `sdk/abi-tests` is a separate workspace member because it tests the built DLL
  as an external artifact rather than the Rust API, so it must run after the
  driver is built.

### Configuration, transport, and authentication

Configuration discovery, the gRPC transport, and data-source authentication are
owned by [docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md),
[docs/developer/sidecar-guide.md](docs/developer/sidecar-guide.md), and
[ADR 0009](docs/adr/0009-data-source-auth.md). In the tree, `sdk/src/config.rs`
discovers the driver key, `sdk/src/ipc/` and `sdk/src/sidecar.rs` carry the
transport, and `sdk/src/odbc/auth.rs` plus `sdk/src/oauth/` own data-source
authentication.

### Naming conventions

- A module names a domain, not one function: `ffi/env.rs`,
  `ffi/connection.rs`, `ffi/statement/`, `handles/env.rs`, and
  `handles/connection.rs`.
- Statement-scoped entrypoints live in `ffi/statement/`; binding storage and
  `SQLGetData` state live on `odbc/result_set.rs`, the ARD/APD in
  `odbc/descriptor/`, and SQL-to-C conversion under `odbc/convert/`.
- `SQLGetInfo`/`SQLGetInfoW` resolve information types in `odbc/info.rs`;
  `SQLGetFunctions` reads `odbc/functions.rs`; `SQLGetTypeInfo`/`SQLGetTypeInfoW`
  build the basic-type catalog in `odbc/type_info.rs`.
- Catalog functions keep filter state on the statement and leave catalog
  semantics to the sidecar backends (the Java sample implements them; the
  reduced Rust and C# starters do not, ADR 0015).
- Exported functions keep the exact ODBC name (`SQLFetch`, `SQLGetData`).
  Internal wrappers and helpers drop the `SQL` prefix and are named for what
  they do (`connect`, `Connection::release`, `Environment::establish_sidecar`).
- Test modules use `<domain>_<aspect>.rs`: `process_lifecycle.rs`,
  `statement_exec_direct.rs`, `function_baseline_replay/`. The harness splits
  baseline I/O from execution: `function_baselines.rs`/`query_baselines.rs`
  load, validate, and compare the captured JSON;
  `function_baseline_replay/`/`query_baseline_replay.rs` execute it.

### Samples layout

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
  builds the response envelopes; sidecars send typed values, not preformatted
  text.
- `backend` — the implementer surface plus the sample backends (the reduced C#
  starter has the CSV backend only). The Java sample's backend is H2 over the
  shared `WireBackend`; `H2Backend` keeps JDBC confined to itself. Owns
  connection/cursor state and SQLSTATE decisions.
- `router` — the Rust sample uses the `flex-odbc-server` SDK `Router`; the C#
  and Java samples keep their own `RequestRouter` and handlers. Owns version,
  missing-body, and close decisions.
- `server` — the gRPC `Sidecar.Call` service: decodes the request envelope,
  delegates to the router, and encodes the reply. The Rust sample uses the SDK
  `Router` and `grpc.rs`; the C# and Java samples have `controller` and
  `server` directories.
- the entry point is the composition root: backend selection, data load, stderr
  diagnostics, and exit code. Rust: `run` in `src/lib.rs` (the thin
  `src/main.rs` maps its result to an exit code); C#/Java: `Program.cs` and
  `Main.java`. The Java `Main` reads `FLEX_ODBC_SAMPLE_BACKEND` (unset, blank,
  or `h2` selects H2; any other value is a usage error); the fixture is loaded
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

The full invariant list is in [CLAUDE.md](./CLAUDE.md#architecture-and-invariants).

### Adding an ODBC entrypoint

1. Add the signature in `sdk/src/odbc/ffi/` and wrap the body in `guard`.
2. Validate the handle through `handles::get_*`; on failure record a diagnostic
   on the handle (`dbc.diags.set(sql_state, native, message)`) and return
   `SQL_INVALID_HANDLE` or `SQL_ERROR`.
3. If it needs the sidecar, add request/response messages to the matching
   `proto/*.proto` domain file and extend the `request::Body` match in
   `sdk/src/session.rs` (`InFlight::from_body`); bindings regenerate on the
   next build.
4. Add a unit test for pure logic; extend the conformance scenario when the
   call crosses the process boundary.
5. Confirm the symbol is exported (`dumpbin /exports`, or `scripts/test.ps1`).

## Test strategy

The test tiers are:

| Tier | Location | Scope |
|---|---|---|
| Unit | `#[cfg(test)] mod tests` in `sdk/src/**`, `setup/src/**`, `samples/rust-sample/src/**` | One module, including private items |
| ABI | `sdk/abi-tests/tests/` | The built `flex_odbc.dll` and `flex_odbc_setup.dll` export tables and behavior through the DLL |
| SDK conformance | `test-harness/tests/` | Host behavior against the mock sidecar |
| gRPC end-to-end | `test-harness/tests/grpc_conformance.rs` | In-process TLS server with minted PKI |
| Cross-implementation | harness CLI against the Rust, C#, and Java samples | Lifecycle, replay, query, and parameter tiers |
| C# sample | `samples/csharp-sample/test` | Envelope routing, CSV starter, gRPC server |
| Java sample | `samples/java-sample/src/test/java/dev/flexconnect/odbc` | Envelope routing, H2 backend, gRPC server |
| Client simulator | `tools/client-simulator` | Trace extraction and fixture replay |
| Driver Manager (CI-only) | `scripts/test-dm.ps1` | DM lifecycle, query coverage, and wide entrypoints through `odbc32.dll` |
| E2E replay (CI-only) | `scripts/replay-scenarios.ps1` | Captured client scenarios; DM-backed via `scripts/test-dm.ps1 -ClientSimulator` |

`docs/developer/conformance-matrix.md` maps each of the 96 exports to the
SQLSTATEs and argument rules the host enforces and to the test of record that
asserts them.

The conformance tests set process-global environment variables that started
sidecars inherit (`FLEX_ODBC_ODBCINST_ROOT`, `MOCK_SIDECAR_*`,
`FLEX_ODBC_SAMPLE_DATA`), so every test binary runs with `--test-threads=1`.
`scripts/run-test-binaries.ps1` runs the compiled test binaries as separate
processes in one wave (default `-Throttle 3`; use 2 when lane runners share the
machine), retries failed binaries once serially, and gives every job its own
OAuth cache root. It reports failures after all jobs and retries finish. CI and
the local gate both call this runner. Commands for every tier are in
[BUILD.md](./BUILD.md#testing); sample tests are in
[BUILD.md](./BUILD.md#sample-tests).

The performance benchmark (`tools/perf`, package `flex-odbc-perf`, ADR 0016)
is described in [BUILD.md](./BUILD.md#performance-benchmark).

The Driver Manager call tracer (`tools/dm-proxy`) is a standalone workspace
that `odbc32.dll` loads in place of the driver; see
`tools/dm-proxy/README.md`.

The client simulator (`tools/client-simulator`) is a separate workspace member:

- `extract` turns a Windows DM `SQL.LOG` into a compact, credential-free
  fixture; `replay` drives the captured sequence directly (linked library or
  `flex_odbc.dll`) or through `odbc32.dll`. Direct replay is hermetic and
  reuses `SidecarConfig`; missing functions and DM-screened calls are PENDING,
  not failures.
- Checked-in fixtures: `tools/client-simulator/power-bi/import/power-bi-import.json`
  and `tools/client-simulator/power-bi/direct-query/power-bi-directquery.json`;
  the mock answers the DirectQuery statements from
  `direct-query/direct-query-cases.json`.
- The scenario registry is `tools/client-simulator/power-bi/scenarios.json`;
  `scripts/replay-scenarios.ps1` replays every entry in its own process
  (serially or with `-Parallel`).
- `tests/replay_direct.rs` replays both fixtures against the mock.
- DM mode needs a pre-registered DSN; the `E2E tests` job provisions one with
  `scripts/test-dm.ps1 -ClientSimulator` and replays the Import fixture with
  `--sample-sql --strict`. The job installs no Rust: it stages the debug
  artifact and passes `-SkipBuild` to `scripts/replay-scenarios.ps1` and
  `scripts/test-dm.ps1`.
- Crate tests: see [BUILD.md](./BUILD.md#testing). Details:
  `tools/client-simulator/README.md`,
  `docs/test-specs/phase-4/power-bi-import-trace.md`, and
  `docs/test-specs/phase-4/power-bi-directquery-trace.md`.

### Cross-implementation conformance

Cross-implementation conformance uses the harness CLI (`test-harness`):

- `flex-odbc-test-harness` runs the lifecycle against every command in
  `FLEX_ODBC_CONFORMANCE_SIDECARS` (or repeated `--sidecar` arguments), either
  through the linked library (`--library`) or a built DLL (`--dll <path>`).
- CI's `build_debug` job keeps the debug setup DLL in its own
  `cargo build -p flex-odbc-setup` invocation (the combination with the other
  debug packages was investigated and rejected because cargo feature
  unification would change the setup DLL exports), builds the test harness,
  mock sidecar, Rust sample sidecar, client simulator, and debug perf tool in
  one cargo invocation (plus the test DLL and dm-proxy), and uploads
  `flex-odbc-debug-binaries`; the `Rust tests` job runs the perf DLL transport
  parity, proto schema compatibility guard, and TLS 307 checks concurrently in
  one step after the unit test wave with each child in its own process
  environment;
  `build_release` runs `build-sdk.ps1 -SkipSample`, builds the release perf
  tool with `--locked`, builds the installer custom action once, and uploads
  `flex-odbc-release-binaries` and `flex-odbc-perf-release` (the `perf` job
  downloads it instead of restoring a release target cache). `installer_build`
  reuses the release custom action with `build-installer.ps1 -SkipBuild
  -SkipCustomAction` and installs no Rust.
- The `samples_rust`, `samples_csharp`, and `samples_java` jobs (`Rust sample`,
  `C# sample`, `Java sample`) download `flex-odbc-debug-binaries`, each build
  only their own sidecar, and run the downloaded harness in DLL mode against
  one `--sidecar` command through `scripts/sample-conformance.ps1`.
- A no-tier invocation is the unified run, so every sample selects its tiers
  explicitly: the Rust and C# starters run
  `--queries --case customer_types --case longvarchar_20kb` (no function-replay
  wave, ADR 0015), and the Java sample runs the unified strict acceptance bar
  (`strict-acceptance: 'true'`, `--strict-acceptance`).
- The lifecycle is step 0 of each run. All three jobs run on Windows. `tests/`
  itself stays SDK-only (mock sidecar).
- Commands are in [BUILD.md](./BUILD.md#testing-a-sidecar-implementation); the
  per-export test of record is in
  [docs/developer/conformance-matrix.md](docs/developer/conformance-matrix.md).

### Baselines

The query baselines under `test-data/expected/` are SQL Server captures:

- `query-baselines.json` is the machine oracle the tests read where the ODBC
  reference is silent or explicitly driver-defined; a capture that contradicts
  the reference is a documented deviation in
  `docs/tracking/items/<YYYY-MM>/<id>.md`, not an expectation.
- It is `schemaVersion: 2`: each column carries the `SQLDescribeCol` metadata
  (`typeCode`, `columnSize`, `decimalDigits`, `nullable`), a JSON `null` cell
  is `SQL_NULL_DATA`, and a case may set `readAs: wchar`.
- `expected/*.csv` are generated human-readable views (a `NULL` token marks a
  NULL cell).
- Function-level expectations follow the same rule: the reference decides
  behavior and SQLSTATEs, and the capture is the oracle only where the
  reference is silent or explicitly driver-defined. A capture that contradicts
  the reference is a documented deviation (possibly an explicit
  `PENDING_REPLAY` entry), never the host expectation; record the deviation
  and proceed, and escalate only when the reference is genuinely ambiguous.
- The same tool is an ODBC application that calls the Driver Manager and
  records return codes, SQLSTATEs, diagnostic records, and handle state for a
  cataloged call sequence.
- To add an expectation, add a scenario to
  `tools/sqlserver-baseline/Scenarios/<Domain>Scenarios.cs` and re-capture;
  never hand-edit the generated JSON. `Catalog.cs` fixes the baseline order.
- `docs/tracking/items/` records known differences between the capture and the
  current host behavior.
- Capture commands are in
  [BUILD.md](./BUILD.md#capturing-sql-server-baselines); the JSON validation
  command is in [BUILD.md](./BUILD.md#testing).

### The mock sidecar

`test-harness/src/bin/mock_sidecar/` is a test fixture, not a test.

- Behaviour is selected with `MOCK_SIDECAR_MODE` (`ok`, `fail`, `exec-fail`,
  `fetch-batches`, `close`, `bad-version`, `die-after-env`,
  `die-after-connect`, `free-stmt-fail`, `get-info-fail`, `get-info-malformed`),
  plus `MOCK_SIDECAR_REPORT` and `MOCK_SIDECAR_PIDFILE` for assertions.
- The `auth-*` modes (`auth-none`, `auth-material-only`, `auth-config-only`,
  `auth-both`, `auth-config-empty`, `auth-config-fail`, `auth-config-malformed`,
  `auth-config-hang`, `auth-reject`, `auth-record`) add the hello capability
  bits, an `auth_config` reply, and connect validation;
  `MOCK_SIDECAR_AUTH_METHODS`, `MOCK_SIDECAR_AUTH_REQUIRED`, the
  `MOCK_SIDECAR_AUTH_OAUTH2_*` provider keys, and
  `MOCK_SIDECAR_AUTH_REJECT_FAMILY` shape the reply.
- The mode list is the doc comment in
  `test-harness/src/bin/mock_sidecar/mod.rs`; the auth-mode table is in
  `docs/test-specs/phase-8/README.md`.
- Retired pipe-framing names (for example `garbage`) are ignored by the gRPC
  mock.
- `exec_direct` returns a `Result` and a `Page` for queries (typed cells:
  integer, decimal, double, bit, text, timestamp, binary); a prepared `execute`
  of an empty normalized statement or modeled DDL (such as the `create
  procedure` setup with `set nocount on`) succeeds with no result or page.
- The nine golden query cases hard-code the rows captured in
  `test-data/expected/query-baselines.json`;
  `test-harness/tests/query_baseline_replay.rs` fails if they drift.
- The one- and two-column customer, name, and NULL shapes answer the
  function-replay scenarios.
- `fetch` returns the next `Page` or an empty one, and `fetch-batches` splits
  the rows between the `exec_direct` page and one `fetch` page (`has_more =
  true` on the first).
- `exec-fail` answers `exec_direct` with the
  `MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE` record; `bad-version`
  completes the handshake with the wrong protocol version;
  `die-after-env`/`die-after-connect` exit after that operation's response to
  exercise the mid-session `08001` paths.

### Not covered yet

- gRPC deployment automation: the transport, TLS/mTLS/token client,
  Rust/C#/Java server SDKs, end-to-end conformance, and the operator guide
  ([docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md)) are
  landed. Endpoint provisioning, certificate and token distribution/rotation,
  authorization policy, and audit shipping remain deferred operator tooling
  (ADR 0007, ADR 0008).

## Formatting and lint

`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D
warnings`, `cargo fmt --manifest-path installer\custom-action\Cargo.toml -- --check`,
and `cargo clippy --manifest-path installer\custom-action\Cargo.toml -- -D warnings`
must pass; `.\scripts\gate.ps1` runs all four. See
[CONTRIBUTING.md](./CONTRIBUTING.md#before-you-submit).

## Agent tooling

The repository ships `.claude/` so a Claude Code session follows the same
process on every machine. The operating model, roles, queue, and audit workflow
are in
[docs/developer/ai-assisted-development.md](docs/developer/ai-assisted-development.md)
and [CLAUDE.md](./CLAUDE.md); none of it is required to build or test.

## Local cleanup

`scripts\cleanup-local.ps1` removes leftover local state and frees disk space:

- Removes merged ad-hoc worktrees and branches, stale cargo build units and
  incremental caches, stray `target\` entries, and `.local\` scratch and log
  stamps.
- Refuses to act unless the primary worktree is on `main` with a clean
  `git status` (`-Force` downgrades a refusal to a warning).
- Protects the active lane worktrees and `.local\queue`, and reports a live
  queue runner without blocking unrelated cleanup.
- `-Register` and `-RegisterOnly` still refuse while a lane is live, because
  re-pointing the machine-wide driver registration can disrupt a lane's tests.
- Run `.\scripts\cleanup-local.ps1 -WhatIf` to preview; see the script's help
  for the remaining flags.

## Protocol notes

The wire contract, capability negotiation, paging, SQLSTATE ownership, and
timeouts are in
[docs/developer/sidecar-guide.md](docs/developer/sidecar-guide.md); decisions
are in [docs/adr/README.md](docs/adr/README.md).
