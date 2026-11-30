# Development guide

How the repository is organised, how the driver is layered, and how the tests are
split. For prerequisites and build commands see [BUILD.md](./BUILD.md); for the
contribution process see [CONTRIBUTING.md](./CONTRIBUTING.md).

## Repository layout

```
Cargo.toml                 workspace (resolver 3, edition 2024)
rust-toolchain.toml        pinned stable toolchain
proto/driver.proto         canonical sidecar contract
sdk/                       the driver crate -> flex_odbc.dll
  src/lib.rs               module tree and 64-bit guard
  src/odbc/                C ABI: types, exports, handles, diagnostics
  src/ipc/                 transport trait, framing, pipe implementation
  src/sidecar.rs           child process lifecycle and request/response
  src/config.rs            driver.properties discovery and parsing
  src/platform.rs          Windows helpers (module path, command line)
crates/flex-odbc-proto/    prost-generated protocol types
test-support/              shared harness for host <-> sidecar tests
tests/mock-sidecar/        protocol-speaking test double (binary, SDK tests)
tests/abi/                 loads the built DLL and checks the C ABI (SDK)
tests/conformance/         SDK conformance against the mock sidecar
samples/                   sidecar samples, each with its own source and tests
  rust_sample/tests/       SDK -> Rust sample conformance test
  csharp_sample/test/      C# sample tests (protocol v1, planned)
  java_sample/src/test/    Java sample tests (protocol v1, planned)
scripts/                   build, test, protobuf regeneration, tool setup
config/driver.properties   default sidecar configuration
```

## Layers

```
ffi.rs (C ABI)  ->  handles.rs (registry)  ->  sidecar.rs (process)  ->  ipc/ (frames)  ->  child process
```

Rules that keep the boundary sound:

- Every export is `extern "system"` and wrapped in `guard`; a panic returns
  `SQL_ERROR` instead of unwinding into the host application.
- Handles are opaque integer tokens; no application-supplied pointer is ever
  dereferenced.
- The registry lock is released before taking an object lock or doing I/O.
- Frames are length-prefixed, bounded, and explicitly little-endian.
- stderr is never part of the protocol stream; stdout carries frames only.

### Adding an ODBC entrypoint

1. Add the signature in `sdk/src/odbc/ffi.rs` and wrap the body in `guard`.
2. Validate the handle through `handles::get_*`; on failure record a diagnostic
   on the handle (`dbc.diags.set(sql_state, native, message)`) and return
   `SQL_INVALID_HANDLE` or `SQL_ERROR`.
3. If it needs the sidecar, add request/response messages to
   `proto/driver.proto`, regenerate, and extend the dispatch table in
   `sdk/src/ipc/mod.rs`.
4. Add a unit test for pure logic; extend the conformance scenario when the
   call crosses the process boundary.
5. Confirm the symbol is exported (`dumpbin /exports`, or `scripts/test.ps1`).

## Test strategy

Three tiers, by where they live:

| Tier | Location | Tests | Scope |
|---|---|---:|---|
| Unit | `#[cfg(test)] mod tests` inside `sdk/src/**` | 49 | One module, including private items |
| Unit | `samples/rust_sample/src/main.rs` | 5 | Backend and envelope handling |
| Integration / ABI | `tests/abi/tests/exports.rs` | 2 | The built `flex_odbc.dll`, resolved via `libloading` |
| SDK conformance | `tests/conformance/tests/mock_sidecar.rs` | 1 | Driver API → mock sidecar |
| Sample conformance | `samples/rust_sample/tests/conformance.rs` | 1 | Driver API → `rust-sidecar.exe` |

Unit tests by file: `config.rs` (8), `ipc/frame.rs` (8), `odbc/diag.rs` (3),
`odbc/ffi.rs` (15), `odbc/handles.rs` (8), `platform.rs` (7).

`test-support` holds the shared harness: it writes a temporary
`driver.properties`, sets `FLEX_ODBC_CONFIG`, and provides the ODBC wrappers,
diagnostic helpers, process checks, and the common lifecycle scenario. It
allocates an environment (which spawns the sidecar and runs the handshake),
sets the ODBC version, allocates two connections that share the process, and
covers connect, reconnect (08002), disconnect (and 08003 on a second call),
truncation (01004), non-ASCII values, `SQLConnect` (including an empty DSN),
empty connection strings, and freeing the environment while connections remain
(HY010).

- The SDK conformance test (`tests/conformance`) runs that scenario against the
  mock with its report/pid assertions, then covers `fail`, `close`, `garbage`,
  `bad-version`, `die-after-env`, `die-after-connect`, and the ODBC 2.x
  wrappers.
- The Rust sample's conformance test (`samples/rust_sample/tests`) runs the same
  scenario against the sample binary (located through `CARGO_BIN_EXE`) and
  checks its `FAIL` connection-string failure (`28000`).

The C# and Java samples still speak the old protocol. Their protocol-v1
implementations and tests are planned under `samples/csharp_sample/test` and
`samples/java_sample/src/test` (ADR phases 2 and 3); the C# test project exists
but has no test sources yet, and the Java sample has no server entrypoint yet.

### Running

```powershell
cargo test -p flex-odbc --lib                                  # unit only
cargo build -p flex-odbc-mock-sidecar
cargo test -p flex-odbc-conformance-tests -- --test-threads=1  # SDK -> mock
cargo test -p flex-odbc-rust-sample --test conformance         # SDK -> sample
cargo test -p flex-odbc-abi-tests                              # ABI (build the DLL first)
.\scripts\test.ps1                                             # everything + export table
```

`cargo test` alone does not build the mock sidecar binary, and the ABI tests
need `flex_odbc.dll` from a prior `cargo build`. The Rust sample's conformance
test builds its binary automatically (`CARGO_BIN_EXE`). `scripts/test.ps1`
handles the rest.

The conformance tests set process-global environment variables that spawned
sidecars inherit (`FLEX_ODBC_CONFIG`, `MOCK_SIDECAR_*`), so run the workspace
with `--test-threads=1`.

### The mock sidecar

`tests/mock-sidecar` is a test fixture, not a test. Its behaviour is selected
with `MOCK_SIDECAR_MODE` (`ok`, `fail`, `close`, `garbage`, `bad-version`,
`die-after-env`, `die-after-connect`), plus `MOCK_SIDECAR_REPORT` and
`MOCK_SIDECAR_PIDFILE` for assertions. `garbage` answers with a well-formed
frame carrying invalid protobuf, so the host's decode path is exercised;
`bad-version` completes the handshake with the wrong protocol version;
`die-after-env`/`die-after-connect` exit after that operation's response to
exercise the mid-session `08001` paths.

### Not covered yet

A sidecar that accepts a request and never answers — tracked in
[issue #1](https://github.com/flex-connect/flex-odbc/issues/1).

## Formatting and lint

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Protocol notes

- Wire format: 4-byte little-endian length, then a `Request`/`Response`
  envelope (`protocol_version = 1`, `request_id`, `oneof` body).
- One sidecar process per environment: `SQLAllocEnv` spawns it and runs
  `hello` + `alloc_env`; `SQLFreeEnv` runs `free_env` and reaps it.
- Dispatch is ordered: one outstanding request per environment, answered in
  order. The request id is echoed and validated.
- There is no empty-frame disconnect; a zero-length frame is a protocol error.
  See `docs/adr/0001-sidecar-per-environment.md` and the table in
  `sdk/src/ipc/mod.rs`.
