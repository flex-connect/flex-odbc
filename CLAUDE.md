# CLAUDE.md

Project instructions for Claude Code in this repository. `DEVELOPMENT.md` has
the full layout and test strategy; `BUILD.md` has prerequisites and build steps.

## What this is

flex-odbc is an open-source ODBC driver framework (an alternative to SimbaEngine
and Progress DataDirect). A Rust host library, `flex_odbc.dll`, exports the ODBC
C ABI and delegates database work to a per-connection **sidecar** process — in
Rust, C#, Java, or any language — over length-prefixed protobuf on
stdin/stdout. The goals are language-agnostic driver development, memory-safe
FFI, opaque handles, and bounded IPC.

## Supported platform

64-bit Windows (MSVC) only today; 32-bit is rejected at compile time. Linux and
unixODBC are tracked in issue #4 (note that `SQLWCHAR` is 16-bit on Windows but
32-bit on unixODBC). Keep OS-specific code in `sdk/src/platform.rs` and
`sdk/src/ipc/`.

## Build, lint, test

Run from the repository root (PowerShell):

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `.\scripts\test.ps1` — builds the release DLL and mock sidecar, runs the
  suite, and verifies the export table
- `cargo build --release -p flex-odbc` → `target\release\flex_odbc.dll`
- `.\scripts\build_sdk.ps1` — builds the DLL and sample sidecar and stages
  `config\driver.properties` beside the DLL

Always run workspace tests with `--test-threads=1`: the end-to-end test mutates
process-global environment variables (`FLEX_ODBC_CONFIG`, `MOCK_SIDECAR_*`).

Test tiers:

- unit — `#[cfg(test)]` modules in `sdk/src/**`
- ABI — `tests/abi`, loads the built DLL with `libloading` and calls exports
- end-to-end — `sdk/tests/connect_e2e.rs`, drives the API against
  `tests/mock-sidecar`

Rust is pinned by `rust-toolchain.toml` (1.100.1, with rustfmt and clippy). The
C# sample requires .NET 10; the Java sample requires JDK 21 + Maven (generated
protobuf classes only, no server entrypoint yet).

## Architecture and invariants

Layers: `sdk/src/odbc/ffi.rs` (C ABI) → `sdk/src/odbc/handles.rs` (registry) →
`sdk/src/sidecar.rs` (process) → `sdk/src/ipc/` (framing/transport) → child
process.

- Every export is `extern "system"`, `#[unsafe(no_mangle)]`, and wrapped in
  `guard`/`guard_with_handle`: a panic becomes `SQL_ERROR` with a `HY000`
  diagnostic and must never unwind into the host.
- Handles are opaque monotonic tokens cast to `SQLHANDLE`; they are never
  dereferenced. Stale or bogus handles return `SQL_INVALID_HANDLE`; freeing a
  parent with live children returns `SQL_ERROR`/`HY010`.
- Never hold the registry lock while taking an object lock or doing I/O.
- The DLL must not import the ODBC Driver Manager (`odbc32`) — it is a driver.
- Keep `unsafe` at the FFI boundary with a `SAFETY` comment. Prefer borrowing,
  and validate lengths before allocating.

## Wire protocol

- Frame: 4-byte **little-endian** length followed by the protobuf payload;
  64 MiB maximum, checked before allocation.
- No envelope or correlation ID: dispatch is positional, and the sidecar must
  answer in order. See the table in `sdk/src/ipc/mod.rs`.
- `DisconnectRequest {}` encodes to zero bytes, so an empty frame means
  disconnect. The host rejects empty connection strings, so a connect request
  always produces a non-empty frame.
- Protobuf `string` fields are UTF-8. ANSI ODBC entrypoints receive characters
  in the active code page; use `platform::decode_ansi`/`encode_ansi` (`CP_ACP`)
  instead of assuming UTF-8.
- stdout is the protocol stream; sidecars must log to stderr only.
- The schema is `proto/driver.proto`. Rust types regenerate at build time
  (`crates/flex-odbc-proto/build.rs`); regenerate C#/Java with
  `scripts/compile_proto.ps1` (requires `protoc`).

## ODBC behavior

- Connection: empty connection string → `08001`; reconnect while open →
  `08002`; disconnect when closed → `08003`; empty `SQLConnect` DSN → `IM002`.
- `SQLSetEnvAttr`: only `SQL_ATTR_ODBC_VERSION` (ODBC 2/3), set before
  connections are allocated; unknown attribute → `HY092`, bad value → `HY024`,
  too late → `HY010`.
- Diagnostics are per handle: record numbers start at 1 (`SQLGetDiagRec` with
  `rec < 1` is `SQL_ERROR`), SQLSTATE is 5 bytes, truncation returns
  `SQL_SUCCESS_WITH_INFO` (with `01004` where a diagnostic is expected), and
  negative buffer lengths are `SQL_ERROR`.
- To add an entrypoint: implement it in `ffi.rs` under `guard_with_handle`,
  validate the handle, add proto messages and dispatch if it crosses the
  process boundary, then update `tests/abi`'s `EXPORTED`, `scripts/test.ps1`,
  and the docs.

## Configuration and lifecycle

- Discovery: `FLEX_ODBC_CONFIG` (strict when set) → `<dll>\config\driver.properties`
  → `<dll>\driver.properties`. The process CWD is never searched.
- `implementation.cmd` is a full command line; relative programs resolve against
  the config file's directory first, then the CWD. `protocol.type` must be
  `protobuf` (case-insensitive); `ipc.mode` must be `pipe`.
- Sidecars are spawned with stderr separate from the protocol pipe and are
  killed and reaped on `SQLDisconnect`, handle free, `Drop`, and spawn errors.
  Do not leave zombies.
- Known follow-ups (issues): read timeouts/cancellation (#1), `ODBCINST.INI`
  configuration (#3), Linux/unixODBC (#4), execute/fetch, a Windows setup DLL,
  and wide (`SQL...W`) entrypoints.

## Repository map

- `sdk/` — Rust driver crate (`flex_odbc.dll`)
- `crates/flex-odbc-proto/` — prost-generated protocol types
- `proto/driver.proto` — canonical contract
- `tests/mock-sidecar/`, `tests/abi/` — test double and ABI tests
- `samples/rust_sample/`, `samples/csharp_sample/`, `samples/java_sample/`
- `scripts/` — build, test, protobuf regeneration, dev toolchain installer
- `config/driver.properties` — default configuration template

## Working conventions

- Idiomatic Rust (edition 2024); `cargo fmt` and
  `cargo clippy --workspace --all-targets -- -D warnings` must pass.
- Add tests for new behavior and update `BUILD.md`/`DEVELOPMENT.md` when
  behavior or commands change.
