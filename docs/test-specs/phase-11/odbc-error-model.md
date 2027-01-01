# ODBC error model (Phase 11, tooling)

Plan task: `11-odbc-error-model`. Findings: Grok 08 G8-29 (E1) and G8-26 (A6).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/odbc_error_model.rs`; the coder introduces the error model,
the typed establish/reopen classification, and the typed error sources, plus
the call-site updates they require.

## Scope

In scope (behavior-neutral refactor; no logic, SQLSTATE, wire-protocol, or
baseline change):

1. **One `OdbcError`, `SqlOk`, and `finish` at the FFI edge (G8-29).**
   - Add `OdbcError { state: SqlState, native: i32, message: Cow<'static, str>,
     source: Option<Box<dyn Error + Send + Sync>>, fate: Fate }` with
     `From<ConvertError>`, `From<AuthError>`, `From<AttributeError>`, and
     `From<DescriptorSetError>`.
   - Add `Fate` with a `ShutdownTransport` variant; other variant names are not
     pinned.
   - Add `SqlOk { Success, WithInfo(Vec<DiagRecord>), NoData, NeedData }`.
   - Add one `finish(diags, env, Result<SqlOk, OdbcError>) -> SQLRETURN` at the
     FFI edge that posts records, applies `Fate::ShutdownTransport` in one
     place, and returns the code.
   - Replace the `Result<_, SQLRETURN>` side-effect returns (where the
     diagnostic was already posted) and the old
     `finish(Result<SQLRETURN, SQLRETURN>)` with the typed result.
   - Replace the `Result<(), String>` `establish_sidecar` with a typed
     `EnvReady::{Connected, HostOnly(ConfigFailure)}`.

2. **`classify` and typed error sources (G8-26).**
   - Add `fn classify(e: SidecarError) -> EstablishOutcome` with
     `EstablishOutcome { ConfigDefect(ConfigError), LaunchFailed(LaunchError),
     Transport(SidecarError) }`, used by both `establish_sidecar` and `reopen`.
   - Replace the stringly `SidecarError::Launch(String)`,
     `IpcError::Reestablish(String)`, `IpcError::Protocol(String)`, and
     `EstablishFailure::Transport(error.to_string())` with typed sources
     (`#[error(...)] Launch(#[source] LaunchError)`).
   - Introduce `LaunchError` (struct or enum; location not pinned).
   - The old stringly forms are gone from non-test code.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. The existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle and
  must stay green.
- No change to `scripts/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `docs/archive/deferred.md`.
- No new dependencies (the test uses `std` only).
- No ODBC reference or capture: this is a tooling contract.

## Target layout

### 1. `OdbcError`, `Fate`, `SqlOk`, `finish`, and `EnvReady`

- `struct OdbcError` is defined under `sdk/src/` with named fields:
  - `state: SqlState`
  - `native: i32`
  - `message: Cow<'static, str>`
  - `source: Option<Box<dyn Error + Send + Sync>>`
  - `fate: Fate`
- `enum Fate` is defined under `sdk/src/` and has a `ShutdownTransport` variant;
  other variant names are not pinned.
- `impl From<ConvertError> for OdbcError`, `impl From<AuthError> for OdbcError`,
  `impl From<AttributeError> for OdbcError`, and
  `impl From<DescriptorSetError> for OdbcError` exist in non-test code.
- `enum SqlOk` is defined under `sdk/src/` with unit variants `Success`,
  `NoData`, and `NeedData`, and `WithInfo(Vec<DiagRecord>)`.
- `fn finish` is defined under `sdk/src/` with three parameters: a `DiagSink`,
  an `Environment`, and `Result<SqlOk, OdbcError>`, returning `SQLRETURN`. Its
  body handles `SqlOk` and `OdbcError`, applies `Fate::ShutdownTransport` (calls
  `shutdown`), and is called at least once under `sdk/src/odbc/ffi/` with three
  arguments including `diags` and `env`.
- The old `fn finish(Result<SQLRETURN, SQLRETURN>)` is gone, and
  `Result<SQLRETURN, SQLRETURN>` is absent from non-test code.
- `enum EnvReady` is defined under `sdk/src/` with a unit `Connected` variant
  and `HostOnly(ConfigFailure)`.
- `establish_sidecar` returns `EnvReady` (possibly wrapped in a `Result`; the
  error side is not pinned) and no longer returns `Result<(), String>`.

### 2. `classify`, `EstablishOutcome`, and typed sources

- `fn classify` is defined under `sdk/src/`, takes `SidecarError` by value, and
  returns `EstablishOutcome`; its body constructs `ConfigDefect`,
  `LaunchFailed`, and `Transport`.
- `enum EstablishOutcome` is defined under `sdk/src/` with variants
  `ConfigDefect(ConfigError)`, `LaunchFailed(LaunchError)`, and
  `Transport(SidecarError)`.
- `LaunchError` is a struct or enum defined under `sdk/src/`.
- `establish_sidecar` and `reopen` both call `classify`.
- `SidecarError::Launch` carries `LaunchError` (not `String`) and marks its
  typed source (`#[source]` or `#[from]`).
- `IpcError::Reestablish` and `IpcError::Protocol` carry typed sources (not
  `String`) and mark them (`#[source]` or `#[from]`); the concrete source types
  are not pinned.
- `EstablishFailure::Transport` carries a typed source (not `String`) and marks
  it (`#[source]` or `#[from]`); the concrete source type is not pinned.
- No `EstablishFailure::Transport(...)` or `Self::Transport(...)` construction
  in non-test code converts its argument with `to_string`.

Not pinned:

- The file holding `OdbcError`, `Fate`, `SqlOk`, `finish`, `EnvReady`,
  `classify`, `EstablishOutcome`, or `LaunchError`.
- Helper names beyond the listed ones.
- `Fate` variant names beyond `ShutdownTransport`.
- The concrete source types for `IpcError::Reestablish`, `IpcError::Protocol`,
  and `EstablishFailure::Transport` beyond being typed (not `String`).
- The error side of `establish_sidecar`'s return type.
- The `OdbcError` constructor/helper names.
- The `finish` parameter names.
- Whether `classify` is a free function or an associated function without
  `self`.

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- One `finish` at the FFI edge posts records, applies `Fate::ShutdownTransport`
  in one place, and returns the code.
- `OdbcError` has the five named fields and the four `From` impls.
- `SqlOk` has the four variants; `WithInfo` carries `Vec<DiagRecord>`.
- `EnvReady` has `Connected` and `HostOnly(ConfigFailure)`; `establish_sidecar`
  returns it.
- `classify` has the pinned signature and is used by both `establish_sidecar`
  and `reopen`.
- The four old stringly forms are gone from non-test code.
- No new dependencies.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q -p flex-odbc-test-harness --test odbc_error_model -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo run -q -p flex-odbc-test-harness -- --library --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"
.\scripts\gate.ps1
```

All must be green. The unified golden run is the `cargo run` line (the same
command as `CLAUDE.md`). The existing unit, ABI, SDK conformance, and golden
suites in these commands are the behavior oracle.

## Test contract

`test-harness/tests/odbc_error_model.rs` is the executable form of this spec.
It is a red structural assertion fixture: it fails on the current tree and
passes once the coder implements the refactor. It adds no dependencies and
reads repository files relative to `CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments, and strips `#[cfg(test)]`
items for "non-test code" assertions. It tokenizes non-test source with string
literals preserved for identifier, function-signature, enum/struct-variant,
impl-block, and call-argument checks, so formatting and whitespace do not
matter.

| Test | Assertion |
| --- | --- |
| `odbc_error_struct_and_conversions` | `struct OdbcError` exists under `sdk/src/` with fields `state: SqlState`, `native: i32`, `message: Cow<'static, str>`, `source: Option<Box<dyn Error + Send + Sync>>`, and `fate: Fate`; `enum Fate` has `ShutdownTransport`; `impl From<ConvertError>`, `From<AuthError>`, `From<AttributeError>`, and `From<DescriptorSetError>` for `OdbcError` exist |
| `sql_ok_variants_and_finish_signature` | `enum SqlOk` has unit variants `Success`, `NoData`, `NeedData` and `WithInfo(Vec<DiagRecord>)`; `fn finish` takes a `DiagSink`, an `Environment`, and `Result<SqlOk, OdbcError>`, returns `SQLRETURN`, applies `ShutdownTransport` and `shutdown`, and is called under `sdk/src/odbc/ffi/` with three arguments including `diags` and `env`; the old `finish(Result<SQLRETURN, SQLRETURN>)` and `Result<SQLRETURN, SQLRETURN>` are gone |
| `env_ready_and_classify_used_by_establish_and_reopen` | `enum EnvReady` has unit `Connected` and `HostOnly(ConfigFailure)`; `enum EstablishOutcome` has `ConfigDefect(ConfigError)`, `LaunchFailed(LaunchError)`, `Transport(SidecarError)`; `LaunchError` is a struct or enum; `establish_sidecar` returns `EnvReady` (not `String`) and calls `classify`; `reopen` calls `classify`; `fn classify` takes `SidecarError` by value, returns `EstablishOutcome`, and constructs all three variants |
| `typed_error_sources_and_old_stringly_forms_gone` | `SidecarError::Launch` carries `LaunchError` (not `String`) with a typed source; `IpcError::Reestablish` and `IpcError::Protocol` carry typed sources (not `String`); `EstablishFailure::Transport` carries a typed source (not `String`); no `EstablishFailure::Transport(...)` or `Self::Transport(...)` construction converts with `to_string` |

The test does not pin the file holding any of the new types or functions;
helper names beyond the listed ones; `Fate` variant names beyond
`ShutdownTransport`; the concrete source types for `IpcError::Reestablish`,
`IpcError::Protocol`, and `EstablishFailure::Transport`; the error side of
`establish_sidecar`'s return; or whether `classify` is free or associated.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance, and
  golden suites in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `odbc_error_struct_and_conversions` | host-only tooling | red: `struct OdbcError` and `enum Fate` are undefined; the four `From` impls are missing | **green** |
| `sql_ok_variants_and_finish_signature` | host-only tooling | red: `enum SqlOk` is undefined; `finish` is still `fn finish(Result<SQLRETURN, SQLRETURN>)`; `Result<SQLRETURN, SQLRETURN>` remains in non-test code | **green** |
| `env_ready_and_classify_used_by_establish_and_reopen` | host-only tooling | red: `enum EnvReady`, `enum EstablishOutcome`, `LaunchError`, and `fn classify` are undefined; `establish_sidecar` returns `Result<(), String>` | **green** |
| `typed_error_sources_and_old_stringly_forms_gone` | host-only tooling | red: `SidecarError::Launch(String)`, `IpcError::Reestablish(String)`, `IpcError::Protocol(String)`, and `EstablishFailure::Transport(String)` are still stringly; `EstablishFailure::Transport(error.to_string())` remains | **green** |

## Conflicts / pending

- No ODBC reference or capture conflict applies. This is a tooling contract;
  the existing SQLSTATE tests are the behavior oracle.
- `LaunchError` does not exist on the current tree; the coder introduces it
  (struct or enum; location not pinned).
- `IpcError::Reestablish`, `IpcError::Protocol`, and
  `EstablishFailure::Transport` source types are not pinned by the goal; the
  test requires only that they are typed sources (not `String`) with a
  `#[source]`/`#[from]` marker.
- `finish` is not a unique name in `sdk/src` (`ffi/cancel.rs` and
  `setup_engine/dialog.rs` also define `finish`); the test identifies the new
  FFI-edge `finish` by its three-parameter signature, not by name alone.
- The current tree has `EstablishFailure::Transport(error.to_string())` in
  `reopen` (`sdk/src/odbc/handles/env.rs`); the agreed-findings line reference
  (`env.rs:362`) has shifted. The test checks the pattern, not a line number.
