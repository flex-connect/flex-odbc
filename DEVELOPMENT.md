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
  csharp_sample/test/      C# sidecar unit tests
  java_sample/src/test/    Java sidecar unit tests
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

The test tiers are:

| Tier | Location | Tests | Scope |
|---|---|---:|---|
| Unit | `#[cfg(test)] mod tests` inside `sdk/src/**` | 49 | One module, including private items |
| Unit | `samples/rust_sample/src/main.rs` | 5 | Backend and envelope handling |
| Integration / ABI | `tests/abi/tests/exports.rs` | 3 | The built `flex_odbc.dll`, resolved via `libloading` |
| SDK conformance | `tests/conformance/tests/mock_sidecar.rs` | 1 | Driver API → mock sidecar |
| Cross-implementation conformance | `tests/conformance/tests/external_sidecars.rs` | 1 | Driver API → configured sidecars (`FLEX_ODBC_CONFORMANCE_SIDECARS`) |
| Sample conformance | `samples/rust_sample/tests/conformance.rs` | 1 | Driver API → `rust-sidecar.exe` |
| C# sample | `samples/csharp_sample/test/SidecarTests.cs` | 12 | Envelope dispatch, `OdbcBackend`, and `DemoBackend` |
| Java sample | `samples/java_sample/src/test/java/dev/flexconnect/odbc` | 9 | Envelope dispatch and `DemoBackend` |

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

The C# and Java samples implement the same version-1 interface:

- `samples/csharp_sample/src/SidecarServer.cs` holds `ISidecarBackend`, the
  envelope dispatcher (`SidecarServer`), and `OdbcBackend` (using
  `System.Data.Odbc`). `DemoBackend` is the default in-memory implementation;
  `--odbc` selects `OdbcBackend`. Its xunit tests cover dispatch/version
  handling and both backends.
- `samples/java_sample/src/main/java/dev/flexconnect/odbc/SidecarServer.java`
  holds the same pieces with an in-memory `DemoBackend`. Its JUnit tests cover
  the same behavior. `mvn package` produces the executable
  `target/java-sidecar.jar`.

Cross-implementation conformance is covered at two levels when
`FLEX_ODBC_CONFORMANCE_SIDECARS` is set to newline-separated command lines:
`tests/conformance/tests/external_sidecars.rs` drives the same lifecycle through
the library, and the ABI suite's `connects_through_the_dll_to_configured_sidecars`
loads `flex_odbc.dll` and connects through the real C ABI. CI's
`sample-conformance` job builds the Rust sample, the C# sidecar, and the
Java jar and runs both suites against all three.

### Running

```powershell
cargo test -p flex-odbc --lib                                  # unit only
cargo build -p flex-odbc-mock-sidecar
cargo test -p flex-odbc-conformance-tests -- --test-threads=1  # SDK -> mock
cargo test -p flex-odbc-rust-sample --test conformance         # SDK -> sample
cargo test -p flex-odbc-abi-tests                              # ABI (build the DLL first)
dotnet test samples\csharp_sample\test\Sidecar.Tests.csproj    # C# sample
mvn -B -f samples\java_sample\pom.xml test                     # Java sample
.\scripts\test.ps1                                             # Rust + export table
```

Cross-implementation conformance needs the sidecar artifacts built and their
commands configured:

```powershell
$env:FLEX_ODBC_CONFORMANCE_SIDECARS = @(
  "target\debug\rust-sidecar.exe",
  "dotnet samples\csharp_sample\src\bin\Debug\net10.0\CSharpSidecar.dll",
  "java -jar samples\java_sample\target\java-sidecar.jar"
) -join "`n"
cargo test -p flex-odbc-conformance-tests --test external_sidecars -- --test-threads=1
cargo test -p flex-odbc-abi-tests -- --test-threads=1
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
