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
  tests/connect_e2e.rs     end-to-end test
crates/flex-odbc-proto/    prost-generated protocol types
tests/mock-sidecar/        protocol-speaking test double (binary)
tests/abi/                 loads the built DLL and checks the C ABI
samples/                   sidecar samples in Rust, C#, and Java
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
4. Add a unit test for pure logic; extend the end-to-end test when the call
   crosses the process boundary.
5. Confirm the symbol is exported (`dumpbin /exports`, or `scripts/test.ps1`).

## Test strategy

Three tiers, by where they live:

| Tier | Location | Tests | Scope |
|---|---|---:|---|
| Unit | `#[cfg(test)] mod tests` inside `sdk/src/**` | 49 | One module, including private items |
| Integration / ABI | `tests/abi/tests/exports.rs` | 3 | The built `flex_odbc.dll`, resolved via `libloading` |
| End-to-end | `sdk/tests/connect_e2e.rs` | 1 | Driver API → mock sidecar process → pipes |

Unit tests by file: `config.rs` (8), `ipc/frame.rs` (8), `odbc/diag.rs` (3),
`odbc/ffi.rs` (15), `odbc/handles.rs` (8), `platform.rs` (7).

The end-to-end test (`connect_disconnect_round_trip`) allocates handles, calls
`SQLDriverConnect` with `SQL_NTS`, checks the echoed connection string and the
sidecar's received bytes, and covers reconnect (08002), disconnect (and 08003 on
a second call), sidecar failure/close/garbage responses, `SQLConnect` (including
an empty DSN), empty connection strings, output truncation (01004), and
non-ASCII values crossing the ANSI/UTF-8 boundary.

### Running

```powershell
cargo test -p flex-odbc --lib                                   # unit only
cargo test -p flex-odbc --test connect_e2e -- --test-threads=1  # end-to-end
cargo test -p flex-odbc-abi-tests                               # ABI (build the DLL first)
.\scripts\test.ps1                                             # everything + export table
```

`cargo test` alone does not build the mock sidecar binary, and the ABI tests
need `flex_odbc.dll` from a prior `cargo build`. `scripts/test.ps1` handles both.

The end-to-end test mutates process-global environment variables that spawned
sidecars inherit (`FLEX_ODBC_CONFIG`, `MOCK_SIDECAR_*`), so run it with
`--test-threads=1`.

### The mock sidecar

`tests/mock-sidecar` is a test fixture, not a test. Its behaviour is selected
with `MOCK_SIDECAR_MODE` (`ok`, `fail`, `close`, `garbage`), plus
`MOCK_SIDECAR_REPORT` and `MOCK_SIDECAR_PIDFILE` for assertions. `garbage`
answers with a well-formed frame carrying invalid protobuf, so the host's decode
path is exercised.

### Not covered yet

A sidecar that accepts a request and never answers — tracked in
[issue #1](https://github.com/flex-connect/flex-odbc/issues/1).

## Formatting and lint

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Protocol notes

- Wire format: 4-byte little-endian length, then the protobuf payload.
- There is no message envelope or correlation ID; the host knows the response
  type per call and the sidecar must answer in order. See the dispatch table in
  `sdk/src/ipc/mod.rs`.
- `DisconnectRequest` encodes to zero bytes, so an empty frame is a disconnect.
  The host rejects an empty connection string before sending, which guarantees
  that a connect request always produces a non-empty frame.
