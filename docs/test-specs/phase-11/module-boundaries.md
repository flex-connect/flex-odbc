# Module boundaries (Phase 11, tooling)

Plan task: `11-module-boundaries`. Findings: Grok 08 G8-2 (H), G8-5 (M),
G8-6 (M).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/module_boundaries.rs`; the coder performs the moves and
updates the module declarations and imports.

## Scope

In scope (pure moves and import rewiring, no logic or behavior change):

1. **Neutral `connstr` and broken edges (G8-2).** Move the connection-string
   grammar (`ConnectionString`, `quote_value`, `DsnError`) and the declarative
   schema (`Schema`, `Group`, `Property`, `PropertyType`, `PropertyValue`,
   `SchemaError`, `MAX_SCHEMA_BYTES`) into a neutral `sdk/src/connstr.rs` that
   depends on nothing else in the crate. Keep the `setup_engine::dsn` and
   `setup_engine::schema` re-exports so `fuzz` and existing callers resolve.
   Move the enumeration probe implementation from `setup_engine/enumerate.rs`
   to `odbc/enumerate.rs`; keep the types and constants in
   `setup_engine/enumerate.rs`. Move the setup-dialog glue (`HostConnectionTester`,
   `HostEnumerator`, `plan_connect`, and the prompt/engine helpers) from
   `odbc/connect.rs` to `odbc/setup_glue.rs`; keep the `odbc::connect`
   re-exports so `setup/src/config_dsn.rs` resolves. Remove the
   `odbc` <-> `setup_engine` references from `setup_engine/`, `odbc/ffi/strings.rs`,
   and `odbc/connect.rs`.
2. **`auth` split and duplicate scanner removal (G8-5).** Split
   `sdk/src/odbc/auth.rs` into the module root plus
   `auth/{infer.rs, material.rs, echo.rs, oauth_flow.rs, seams.rs}`, preserving
   every public `flex_odbc::odbc::auth::*` path. Make `echo_connection_string`
   work on the parsed `ConnectionString` and delete the duplicate scanner
   (`Segment`, `scan_segment`, `connection_string_value`,
   `connection_string_has_key`).
3. **`platform` split (G8-6).** Keep `sdk/src/platform.rs` as the module root
   with one `mod imp;` switch (`platform/windows.rs` on Windows,
   `platform/fallback.rs` otherwise). Move the DPAPI token store to
   `platform/token_store.rs` and the registry to `platform/registry.rs`. Keep
   `platform/winhttp.rs` and `platform/security.rs`.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. Existing
  unit and conformance suites are the behavior oracle.
- No visibility narrowing or facade (owned by `11-visibility-facade`).
- No line-budget assertion beyond the `auth.rs` root-size check in this spec
  (the general budget is owned by `11-rs-line-budget`).
- No new dependencies (the test uses `std` only).
- No change to `scripts/`, `proto/`, `samples/`, or `test-data/`.
- No change to `CLAUDE.md` or ADR 0005: `platform.rs` remains the module root,
  so their `sdk/src/platform.rs` references stay accurate.

## Target layout

### 1. Neutral `connstr` and broken edges

- Create `sdk/src/connstr.rs` and declare `pub mod connstr;` in
  `sdk/src/lib.rs`.
- `connstr.rs` defines `ConnectionString`, `quote_value`, `DsnError`, `Schema`,
  `Group`, `Property`, `PropertyType`, `PropertyValue`, `SchemaError`,
  `MAX_SCHEMA_BYTES`, and the local `SQLSMALLINT`/`SQL_NTS` aliases. Its
  non-test code has no `crate::` references.
- `sdk/src/setup_engine/dsn.rs` re-exports `ConnectionString`, `quote_value`,
  and `DsnError` from `crate::connstr` and has no `crate::odbc` import.
- `sdk/src/setup_engine/schema.rs` re-exports `Schema`, `Group`, `Property`,
  `PropertyType`, `PropertyValue`, `SchemaError`, and `MAX_SCHEMA_BYTES` from
  `crate::connstr`.
- No file under `sdk/src/setup_engine/` contains a `crate::odbc` reference in
  non-test code.
- `sdk/src/odbc/ffi/strings.rs` has no `setup_engine` reference and uses
  `crate::connstr::quote_value`.
- `sdk/src/odbc/connect.rs` has no `setup_engine` reference and re-exports
  `HostConnectionTester` and `HostEnumerator` from `setup_glue`.
- Create `sdk/src/odbc/enumerate.rs`, declare it in `sdk/src/odbc/mod.rs`, and
  define `pub fn enumerate` there.
- `sdk/src/setup_engine/enumerate.rs` keeps `DEFAULT_MAX_ITEMS`,
  `DEFAULT_ENUMERATE_TIMEOUT`, `EnumerateScope`, `EnumerateLimits`, and
  `EnumerateOutcome`; it has no `crate::odbc` reference and no
  `pub fn enumerate`.
- Create `sdk/src/odbc/setup_glue.rs` holding `HostConnectionTester`,
  `HostEnumerator`, `plan_connect`, and the prompt/engine helpers moved from
  `odbc/connect.rs`.
- `test-harness/tests/setup_schema_enumeration.rs` imports `enumerate` from
  `flex_odbc::odbc::enumerate` while the types stay imported from
  `flex_odbc::setup_engine::enumerate`.
- `fuzz/fuzz_targets/config.rs` still imports
  `flex_odbc::setup_engine::dsn::ConnectionString` and
  `flex_odbc::setup_engine::schema::Schema`.
- `setup/src/config_dsn.rs` still imports `HostConnectionTester` and
  `HostEnumerator` from `flex_odbc::odbc::connect`.

### 2. `auth` split and duplicate scanner removal

- `sdk/src/odbc/auth.rs` remains the module root and declares `mod infer;`,
  `mod material;`, `mod echo;`, `mod oauth_flow;`, and `mod seams;` (or `pub
  mod` as needed).
- `sdk/src/odbc/auth/{infer.rs, material.rs, echo.rs, oauth_flow.rs, seams.rs}`
  all exist and are non-empty.
- `auth.rs` is small: fewer than 600 lines.
- `auth.rs` re-exports preserve the public `flex_odbc::odbc::auth::*` paths:
  `AuthError`, `Family`, `Selection`, `ResolvedAuth`, `CertificateSource`,
  `STATE_CONFIG`, `STATE_PROTOCOL`, `STATE_CONNECTION`, `STATE_AUTHORIZATION`,
  `STATE_TIMEOUT`, `AuthCapabilities`, `infer_family`, `build_material`,
  `integrated_material`, `build_validated_material`, `validate_material`,
  `auth_config_request`, `merge_selection`, `wire_connection_string`,
  `echo_connection_string`, `ScriptedTokenClock`,
  `install_scripted_token_clock`, `take_scripted_token_clock`,
  `clear_token_cache`, and the scripted seam re-exports (`LaunchRecord`,
  `ScriptedBrowser`, `install_scripted_browser`, `take_scripted_browser`,
  `DeviceCodePrompt`, `ScriptedDeviceCodeClock`, `ScriptedDeviceCodePresenter`,
  `install_scripted_device_code_clock`, `install_scripted_device_code_presenter`,
  `take_scripted_device_code_clock`, `take_scripted_device_code_presenter`,
  `ScriptedDiscoveryClock`, `install_scripted_discovery_clock`,
  `take_scripted_discovery_clock`, `DeviceAuthorizationMode`, `DiscoveryMode`,
  `HttpPolicy`, `ProxyPolicy`, `RecordedHttpPolicy`, `RecordedHttpRequest`,
  `RecordedProxyPolicy`, `RecordedTlsPolicy`, `ScriptedTransport`, `TlsPolicy`,
  `TokenMode`, `install_scripted_transport`, `take_scripted_transport`).
- The duplicate scanner names `Segment`, `scan_segment`,
  `connection_string_value`, and `connection_string_has_key` are absent from
  all non-test code under `sdk/src/odbc/`.
- `sdk/src/odbc/auth/echo.rs` references `ConnectionString` (it works on the
  parsed connection string).
- No file under `sdk/src/odbc/auth/` or `sdk/src/odbc/auth.rs` references
  `setup_engine`.

### 3. `platform` split

- `sdk/src/platform.rs` remains the module root and declares `mod imp;` with
  `#[cfg_attr(windows, path = "platform/windows.rs")]` and
  `#[cfg_attr(not(windows), path = "platform/fallback.rs")]`.
- `sdk/src/platform/{windows.rs, fallback.rs, token_store.rs, registry.rs}` all
  exist and are non-empty.
- `platform.rs` non-test code has no `windows_sys` reference and no
  `cfg(not(windows))` implementation block.
- `platform/windows.rs` contains the Windows implementations (`windows_sys`,
  `split_command_line`, `decode_ansi`, `Job`, `spawn_child`, `open_browser`,
  `device_prompt`).
- `platform/fallback.rs` contains the non-Windows fallbacks
  (`split_command_line`, `decode_ansi`, `open_browser`).
- `platform/token_store.rs` contains the token store (`DpapiTokenStore`).
- `platform/registry.rs` contains the registry implementation (`Root`, `Key`,
  `open`, `read_string`).
- `platform/winhttp.rs` and `platform/security.rs` still exist.
- `CLAUDE.md` and `docs/adr/0005-dsn-setup-dialog.md` still contain
  `sdk/src/platform.rs`.

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- Public paths preserved: `flex_odbc::setup_engine::dsn::{ConnectionString,
  quote_value, DsnError}`, `flex_odbc::setup_engine::schema::*`,
  `flex_odbc::odbc::connect::{HostConnectionTester, HostEnumerator}`,
  `flex_odbc::odbc::enumerate::enumerate`, and
  `flex_odbc::odbc::auth::*` all resolve.
- No `odbc` <-> `setup_engine` cycle: `connstr` is neutral, `setup_engine` has
  no `crate::odbc` reference, and `odbc/ffi/strings.rs` and `odbc/connect.rs`
  have no `setup_engine` reference.
- No duplicate connection-string scanner under `sdk/src/odbc/`.
- No new dependencies.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo test -q -p flex-odbc-test-harness --test module_boundaries -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo run -q -p flex-odbc-test-harness -- --library --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"
.\scripts\gate.ps1
```

All must be green. The unified golden run is the `cargo run` line (the same
command as `CLAUDE.md`).

## Test contract

`test-harness/tests/module_boundaries.rs` is the executable form of this spec.
It is a red structural assertion fixture: it fails on the current tree and
passes once the coder performs the moves. It adds no dependencies and reads
repository files relative to `CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments and string literals
(including raw strings) before scanning, and strips `#[cfg(test)]` items so
"non-test code" assertions ignore test modules and test-only helpers. It
tokenizes cleaned source for path and identifier checks, so formatting and
whitespace do not matter. Re-export assertions accept explicit `pub use` names
or a glob re-export from the named module.

| Test | Assertion |
| --- | --- |
| `connstr_module_is_neutral` | `sdk/src/connstr.rs` exists; `sdk/src/lib.rs` declares `pub mod connstr;`; `connstr.rs` defines `ConnectionString`, `quote_value`, `DsnError`, `Schema`, `Group`, `Property`, `PropertyType`, `PropertyValue`, `SchemaError`, `MAX_SCHEMA_BYTES`, `SQLSMALLINT`, and `SQL_NTS`; `connstr.rs` non-test code has no `crate::` path; `setup_engine/dsn.rs` re-exports `ConnectionString`, `quote_value`, and `DsnError` from `crate::connstr` and has no `crate::odbc` path; `setup_engine/schema.rs` re-exports `Schema`, `Group`, `Property`, `PropertyType`, `PropertyValue`, `SchemaError`, and `MAX_SCHEMA_BYTES` from `crate::connstr`; no file under `sdk/src/setup_engine/` has a `crate::odbc` path in non-test code |
| `odbc_setup_edges_are_broken` | `odbc/ffi/strings.rs` has no `setup_engine` identifier and uses `crate::connstr::quote_value`; `odbc/connect.rs` has no `setup_engine` identifier and re-exports `HostConnectionTester` and `HostEnumerator` from `setup_glue`; `odbc/setup_glue.rs` exists, is non-empty, and defines `HostConnectionTester`, `HostEnumerator`, and `plan_connect`; `odbc/enumerate.rs` exists, is declared in `odbc/mod.rs`, and defines `pub fn enumerate`; `setup_engine/enumerate.rs` defines `DEFAULT_MAX_ITEMS`, `DEFAULT_ENUMERATE_TIMEOUT`, `EnumerateScope`, `EnumerateLimits`, and `EnumerateOutcome`, has no `crate::odbc` path, and has no `pub fn enumerate` |
| `external_import_paths_are_preserved` | `test-harness/tests/setup_schema_enumeration.rs` imports `enumerate` from `flex_odbc::odbc::enumerate` (function or module form), imports `DEFAULT_MAX_ITEMS`, `EnumerateLimits`, `EnumerateOutcome`, and `EnumerateScope` from `flex_odbc::setup_engine::enumerate`, and does not import `enumerate` from `flex_odbc::setup_engine::enumerate`; `fuzz/fuzz_targets/config.rs` imports `ConnectionString` from `flex_odbc::setup_engine::dsn` and `Schema` from `flex_odbc::setup_engine::schema`; `setup/src/config_dsn.rs` imports `HostConnectionTester` and `HostEnumerator` from `flex_odbc::odbc::connect` |
| `auth_module_is_split_by_responsibility` | `odbc/auth.rs` is fewer than 600 lines and declares `mod infer;`, `mod material;`, `mod echo;`, `mod oauth_flow;`, and `mod seams;`; `odbc/auth/{infer.rs, material.rs, echo.rs, oauth_flow.rs, seams.rs}` exist and are non-empty; `auth.rs` re-exports every required public name (explicitly, by definition, or via a glob from a submodule); `odbc/auth/echo.rs` references `ConnectionString`; no file under `odbc/auth/` or `odbc/auth.rs` references `setup_engine` in non-test code |
| `duplicate_connection_string_scanner_is_removed` | none of `Segment`, `scan_segment`, `connection_string_value`, or `connection_string_has_key` appears as an identifier in non-test code under `sdk/src/odbc/` |
| `platform_module_is_split_by_responsibility` | `platform.rs` exists, declares `mod imp;`, and contains `#[cfg_attr(windows, path = "platform/windows.rs")]` and `#[cfg_attr(not(windows), path = "platform/fallback.rs")]`; `platform.rs` non-test code has no `windows_sys` identifier and no `cfg(not(windows))`; `platform/{windows.rs, fallback.rs, token_store.rs, registry.rs}` exist and are non-empty; `windows.rs` contains `windows_sys`, `split_command_line`, `decode_ansi`, `Job`, `spawn_child`, `open_browser`, and `device_prompt`; `fallback.rs` contains `split_command_line`, `decode_ansi`, and `open_browser`; `token_store.rs` contains `DpapiTokenStore`; `registry.rs` contains `Root`, `Key`, `open`, and `read_string`; `platform/winhttp.rs` and `platform/security.rs` exist; `CLAUDE.md` and `docs/adr/0005-dsn-setup-dialog.md` still contain `sdk/src/platform.rs` |

The test does not pin the exact span field names on `ConnectionString`, the
exact helper names inside `setup_glue.rs` beyond the three named items, or the
exact line count of any file other than the `auth.rs` root.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance,
  and golden suites in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `connstr_module_is_neutral` | host-only tooling | red: `connstr.rs` is absent, `lib.rs` lacks `pub mod connstr;`, `dsn.rs`/`schema.rs` do not re-export from `connstr`, and `setup_engine` references `crate::odbc` | **green** |
| `odbc_setup_edges_are_broken` | host-only tooling | red: `strings.rs` and `connect.rs` reference `setup_engine`, `odbc/enumerate.rs` and `odbc/setup_glue.rs` are absent, and `setup_engine/enumerate.rs` references `crate::odbc` and defines `pub fn enumerate` | **green** |
| `external_import_paths_are_preserved` | host-only tooling | red: `setup_schema_enumeration.rs` imports `enumerate` from `setup_engine::enumerate` | **green** |
| `auth_module_is_split_by_responsibility` | host-only tooling | red: `auth.rs` is 5,243 lines, declares no submodules, the submodule files are absent, and `auth.rs` references `setup_engine` | **green** |
| `duplicate_connection_string_scanner_is_removed` | host-only tooling | red: `Segment`, `scan_segment`, `connection_string_value`, and `connection_string_has_key` are present in `odbc/auth.rs` | **green** |
| `platform_module_is_split_by_responsibility` | host-only tooling | red: `platform.rs` has no `mod imp;` or path attributes, contains `windows_sys` and `cfg(not(windows))`, and the `platform/*.rs` files are absent | **green** |

## Conflicts / pending

- **`DsnError` in `connstr.rs` (resolved by the re-export requirement).** The
  brief lists `ConnectionString`, `quote_value`, and `Schema` as the `connstr`
  definitions and separately requires `setup_engine/dsn.rs` to re-export
  `DsnError` from `crate::connstr`. The test therefore asserts `DsnError` is
  defined in `connstr.rs` as well.
- **`MAX_SCHEMA_BYTES` re-export (resolved).** The brief lists
  `MAX_SCHEMA_BYTES` among the `connstr` definitions and says
  `setup_engine/schema.rs` re-exports `Schema` and supporting types. The test
  asserts `MAX_SCHEMA_BYTES` is re-exported from `crate::connstr` with the
  schema types.
- **`Property` listed twice in the brief.** The brief's schema-type list names
  `Property` twice; the test asserts it once.
- **`STATE_TRANSPORT` is private.** The brief's `STATE_*` re-export list is
  asserted for the five public constants (`STATE_CONFIG`, `STATE_PROTOCOL`,
  `STATE_CONNECTION`, `STATE_AUTHORIZATION`, `STATE_TIMEOUT`); the private
  `STATE_TRANSPORT` is not a public path and is not asserted.
- **Span field names not pinned.** The brief asks for a loose assertion that
  `ConnectionString` retains the original spans. The test asserts
  `odbc/auth/echo.rs` references `ConnectionString` and that the four duplicate
  scanner names are gone, without dictating the span field names.
- No ODBC reference or capture conflict applies; this is a tooling contract.
