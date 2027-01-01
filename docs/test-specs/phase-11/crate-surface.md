# Crate surface (Phase 11, tooling)

Plan task: `11-crate-surface`. Findings: Grok 08 G8-3 (M3), G8-13 (S7), and
Grok 07 G7-24 (Low).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor and hygiene change with no ODBC reference. There is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec,
`test-harness/tests/crate_surface.rs`, and
`test-harness/tests/module_boundaries.rs`; the coder implements the manifests,
`sdk/src/lib.rs` and `sdk/src/api.rs`, the setup imports, the seam gating, the
repo-hygiene docs, and any lint-only changes in `samples/rust-sample` (or
another workspace member) required by the MSRV bump and `unreachable_pub`.

## Scope

In scope (behavior-neutral; no logic, SQLSTATE, wire-protocol, or baseline
change):

1. **Visibility facade, `sdk-internals` feature, `unreachable_pub`,
   `publish = false` (G8-3).**
   - `sdk/Cargo.toml`: add `publish = false`; add features
     `sdk-internals = []` and `test-seams = []`; keep
     `default = ["driver-exports"]`, `driver-exports = []`, and
     `test-trust-roots = []`.
   - `crates/flex-odbc-proto/Cargo.toml` and `tools/perf/Cargo.toml`: add
     `publish = false`.
   - Root `Cargo.toml`: add `unreachable_pub = "warn"` to
     `[workspace.lints.rust]`; set `rust-version = "1.100.1"` in
     `[workspace.package]`.
   - `sdk/src/lib.rs`: `pub mod api;` is the only unconditional public module.
     Internal modules (`config`, `connstr`, `error`, `ipc`, `launcher`,
     `oauth`, `odbc`, `platform`, `secret`, `session`, `setup_engine`,
     `sidecar`, `transport`, `test_certs`) are `pub(crate)` by default. Under
     the `sdk-internals` feature, the modules dependent test/tooling crates
     import (`config`, `error`, `ipc`, `odbc`, `platform`, `setup_engine`,
     `transport`) must be publicly reachable at their existing paths
     (`flex_odbc::odbc::...`, `flex_odbc::platform::...`, etc.) so dependent
     crates need only the feature flag, not import rewrites. The default
     (feature-off) build must be warning-free under `unreachable_pub`; the
     feature-on build must also be warning-free.
   - `sdk/src/api.rs` (or `sdk/src/api/mod.rs`): curated facade re-exporting
     exactly the surface setup uses: `config::DriverConfig`,
     `error::ConfigError`, `odbc::connect::{HostConnectionTester,
     HostEnumerator}`, `platform::{decode_ansi, encode_ansi, registry}`,
     `setup_engine::{dialog::Win32Dialog, dsn, engine::{...},
     registry::{...}}`, including the names setup's unit tests import
     (`platform::registry`, `setup_engine::engine::{DialogOutcome, NameField,
     ScriptedDialog}`, `setup_engine::registry::{ODBCINI_ROOT_ENV, Scope}`).
   - `setup/src/*.rs`: switch imports to `flex_odbc::api::...`;
     `setup/Cargo.toml` must NOT enable `sdk-internals` (and keeps
     `default-features = false`).
   - Dependent crates: `test-harness` enables `sdk-internals`, `test-seams`,
     `test-trust-roots`; `tools/perf` enables `sdk-internals`,
     `test-trust-roots`; `tools/client-simulator` enables `sdk-internals`;
     `fuzz` enables `sdk-internals`; `sdk/abi-tests` dev-dependency enables
     `sdk-internals` (keeping `default-features = false`).
   - Fix `unreachable_pub` fallout: narrow `pub` items not reachable through
     `api` or `sdk-internals` to `pub(crate)`; workspace clippy with
     `-D warnings` must be clean in both feature-off and feature-on builds.
     This includes lint-only changes in `samples/rust-sample` (and any other
     workspace member) required by the MSRV bump and `unreachable_pub` — for
     example `unreachable_pub` in
     `samples/rust-sample/src/backend/held_token.rs`,
     `samples/rust-sample/src/controller/*.rs`, and
     `samples/rust-sample/src/lib.rs`, and `manual_is_multiple_of` in
     `samples/rust-sample/src/data/value_parsers.rs:103` — with no behavior
     change.
   - Update the existing structural tests that encode the old public paths:
     `test-harness/tests/module_boundaries.rs` `connstr_module_is_neutral`
     (now asserts `mod connstr;` with any visibility) and
     `external_import_paths_are_preserved` (now asserts setup imports
     `HostConnectionTester`/`HostEnumerator` from `flex_odbc::api`).

2. **Test-seams feature gate (G8-13).**
   - Gate the 7 `SCRIPTED_*` statics and the `install_scripted_*` /
     `take_scripted_*` functions (and `clear_token_cache`) behind
     `#[cfg(any(test, feature = "test-seams"))]`:
     `sdk/src/oauth/browser.rs` (`SCRIPTED_BROWSER`),
     `sdk/src/oauth/device.rs` (`SCRIPTED_PRESENTER`, `SCRIPTED_CLOCK`),
     `sdk/src/oauth/discovery.rs` (`SCRIPTED_DISCOVERY_CLOCK`),
     `sdk/src/oauth/http.rs` (`SCRIPTED_TRANSPORT`),
     `sdk/src/odbc/auth/seams.rs` (`SCRIPTED_TOKEN_CLOCK`,
     `clear_token_cache`), and `sdk/src/setup_engine/engine.rs`
     (`SCRIPTED_DIALOG`).
   - Add a `Seams` value held by `Environment`. Production `Seams` uses the
     system implementations. Under `cfg(any(test, feature = "test-seams"))`,
     `Seams` resolves the installed scripted OAuth seams at construction or at
     use time (not a one-time snapshot at `Environment::new()`), so tests that
     install a new scripted transport after `alloc_env()` and reconnect on the
     same environment keep working (see `test-harness/tests/oauth_flows.rs`
     `token_transport_failure_refetches_discovery_but_surfaces_08001` and
     `invalid_grant_deletes_the_persisted_entry_before_reacquiring`). Build
     `AcquisitionSeams` at the connect call site (`odbc/connect.rs` /
     `oauth2_material`) from the environment's `Seams`; `refresh_oauth2` uses
     the `Seams` stored in `RefreshContext`; production code must not read the
     statics when `test-seams` is off. The dialog seam is read at prompt time
     in `odbc/setup_glue.rs` under `cfg(any(test, feature = "test-seams"))`
     because tests install it after `alloc_env()` (see
     `test-harness/tests/connection_driver_connect_prompt.rs`).
   - Tests that install seams: `test-harness` enables `test-seams`; sdk unit
     tests are covered by `cfg(test)`; `tools/perf` does not install seams.
   - Behavior-neutral: all existing test-harness and sdk tests must still pass
     unchanged.

3. **Repo hygiene (G7-24).**
   - `AGENTS.md` at repo root: short pointer to `CLAUDE.md`.
   - `CONTRIBUTING.md`: update to the real gate — PowerShell 7 (`pwsh`),
     `.\scripts\gate.ps1`, the worktree rule (`.worktrees/lane<N>`, never
     local `main`), remove the bash-style `cargo test --workspace` flow; keep
     accurate build/test commands.
   - `.gitattributes`: scoped to `*.ps1 text eol=lf` only (no other patterns;
     comments allowed).
   - Root `Cargo.toml`: `rust-version = "1.100.1"`.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. Existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle.
- No change to `scripts/`, `proto/`, or `test-data/`. Lint-only changes in
  `samples/rust-sample` (and any other workspace member) required by the MSRV
  bump and `unreachable_pub` are allowed; no behavior change.
- No change to `docs/archive/deferred.md` or `docs/archive/deferred/open.md`; the full-repo
  `.gitattributes` normalization stays deferred
  (`DEF-2026-12-18-gitattributes-normalize`).
- No new dependencies (the test uses `std` only).

## Target layout

### 1. Visibility facade and features

- `sdk/Cargo.toml` `[package]` has `publish = false`.
- `sdk/Cargo.toml` `[features]` has `default = ["driver-exports"]`,
  `driver-exports = []`, `test-trust-roots = []`, `sdk-internals = []`, and
  `test-seams = []`.
- `crates/flex-odbc-proto/Cargo.toml` and `tools/perf/Cargo.toml` have
  `publish = false`.
- Root `Cargo.toml` `[workspace.lints.rust]` has `unreachable_pub = "warn"`;
  `[workspace.package]` has `rust-version = "1.100.1"`.
- `sdk/src/lib.rs` declares an unconditional `pub mod api;`. Every internal
  module is declared with non-`pub` visibility by default (for example
  `pub(crate) mod odbc;` or a `#[cfg(not(feature = "sdk-internals"))]
  pub(crate) mod odbc;` pair). No internal module has an unconditional
  `pub mod` declaration, and no unconditional top-level `pub use` re-exports
  an internal module.
- Under `feature = "sdk-internals"`, `config`, `error`, `ipc`, `odbc`,
  `platform`, `setup_engine`, and `transport` are publicly reachable at their
  existing paths. Either form is accepted:
  - `#[cfg(feature = "sdk-internals")] pub mod <name>;` (with a non-`pub`
    declaration for the feature-off build), or
  - `pub(crate) mod <name>;` plus
    `#[cfg(feature = "sdk-internals")] pub use crate::<name>;`.
- `sdk/src/api.rs` (or `sdk/src/api/mod.rs`) exists and re-exports each
  curated name from its internal module path (`crate::config::DriverConfig`,
  `crate::error::ConfigError`, `crate::odbc::connect::{HostConnectionTester,
  HostEnumerator}`, `crate::platform::{decode_ansi, encode_ansi, registry}`,
  `crate::setup_engine::dialog::Win32Dialog`, `crate::setup_engine::dsn`,
  `crate::setup_engine::engine::{Confirmation, DialogOutcome, EngineError,
  Mode, NameField, Outcome, PWD_KEY, RunOptions, ScriptedDialog,
  SetupConfirm, SetupDialog, SetupEngine}`, and
  `crate::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope}`).
  Explicit `pub use` names or a glob from the named module are accepted; the
  nested module structure of `api.rs` is not pinned.
- Every `flex_odbc::` path in `setup/src/*.rs` starts with `flex_odbc::api`;
  no internal path (`flex_odbc::config`, `flex_odbc::error`,
  `flex_odbc::odbc`, `flex_odbc::platform`, `flex_odbc::setup_engine`, etc.)
  remains. All 24 curated names are imported from `flex_odbc::api`.
- `setup/Cargo.toml` does not enable `sdk-internals` or `test-seams` and keeps
  `default-features = false`.
- `test-harness/Cargo.toml` enables `sdk-internals`, `test-seams`, and
  `test-trust-roots`; `tools/perf/Cargo.toml` enables `sdk-internals` and
  `test-trust-roots` and not `test-seams`; `tools/client-simulator/Cargo.toml`
  and `fuzz/Cargo.toml` enable `sdk-internals`; `sdk/abi-tests/Cargo.toml`
  dev-dependency enables `sdk-internals` and keeps `default-features = false`.
- `tools/perf` does not reference `install_scripted_*`, `take_scripted_*`, or
  `clear_token_cache`.
- Workspace clippy is clean under the new MSRV and `unreachable_pub`; any
  lint-only changes in `samples/rust-sample` (or another workspace member)
  required by those lints change no behavior.

### 2. Test-seams gate

- The 7 statics (`SCRIPTED_BROWSER`, `SCRIPTED_PRESENTER`, `SCRIPTED_CLOCK`,
  `SCRIPTED_DISCOVERY_CLOCK`, `SCRIPTED_TRANSPORT`, `SCRIPTED_TOKEN_CLOCK`,
  `SCRIPTED_DIALOG`) and the `install_scripted_*` / `take_scripted_*`
  functions plus `clear_token_cache` are gated with
  `#[cfg(any(test, feature = "test-seams"))]` (directly or via an enclosing
  cfg-gated module).
- `sdk/src` defines a `Seams` type. `Environment` holds a `Seams` value and
  `Environment::new` initializes it. Production `Seams` uses the system
  implementations; under `cfg(any(test, feature = "test-seams"))` it resolves
  the installed scripted OAuth seams at construction or at use time, so a seam
  installed after `alloc_env()` is observed on a later connect/refresh on the
  same environment. `sdk/src/odbc/connect.rs` uses the environment's `Seams`
  and calls `oauth2_material`. `oauth2_material` takes a `Seams` parameter and
  builds `AcquisitionSeams` from it. `RefreshContext` stores the `Seams` value
  and `refresh_oauth2` uses it.
- The feature-off build (`cargo clippy -p flex-odbc --all-targets -- -D
  warnings`) proves production code does not read the gated statics.

### 3. Repo hygiene

- `AGENTS.md` exists at the repo root, points to `CLAUDE.md`, and is at most
  20 lines.
- `CONTRIBUTING.md` mentions `pwsh`, `gate.ps1`, and the worktree rule
  (`worktree` / `.worktrees`), and does not contain `cargo test --workspace`.
- `.gitattributes` exists at the repo root and contains only the pattern
  `*.ps1 text eol=lf` (comments and blank lines allowed).
- Root `Cargo.toml` has `rust-version = "1.100.1"`.

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- `setup` depends only on the curated `flex_odbc::api` facade and does not
  enable `sdk-internals`.
- The default (feature-off) and feature-on builds are warning-free under
  `unreachable_pub`; `pub mod api;` is the only unconditional public module.
- Production code does not read the test-seam statics when `test-seams` is
  off; `tools/perf` does not install seams.
- No new dependencies.
- Lint-only changes in `samples/rust-sample` (and any other workspace member)
  required by the MSRV bump and `unreachable_pub` are allowed; no behavior
  change.
- `.gitattributes` is scoped to `*.ps1 text eol=lf` only; full-repo
  normalization stays deferred.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo clippy -p flex-odbc --all-targets -- -D warnings
cargo clippy -p flex-odbc --all-targets --features sdk-internals,test-seams -- -D warnings
cargo test -q -p flex-odbc-test-harness --test crate_surface -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo build -q -p flex-odbc-setup
cargo test -q -p flex-odbc-setup -- --test-threads=1
cargo build -q -p flex-odbc-perf
cargo test -q -p flex-odbc-perf -- --test-threads=1
cargo check -q --manifest-path fuzz/Cargo.toml
.\scripts\gate.ps1
```

All must be green. The two `cargo clippy -p flex-odbc` lines prove the
feature-off and feature-on builds are warning-free; the workspace clippy line
is the gate's command. `gate.ps1` skips `flex-odbc-perf`, so the perf build and
test lines are explicit.

## Test contract

`test-harness/tests/crate_surface.rs` is the executable form of this spec. It
is a red structural assertion fixture: it fails on the current tree and passes
once the coder implements the changes. It adds no dependencies and reads
repository files relative to `CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments and string literals
(including raw strings) before scanning identifiers and paths, and strips
`#[cfg(test)]` items for "non-test code" assertions. It parses TOML sections,
`key = value` pairs, arrays, and inline tables rather than matching raw text or
comments. It tokenizes cleaned Rust source for path, identifier, struct-field,
function-signature, and attribute checks, so formatting and whitespace do not
matter. Re-export assertions accept explicit `pub use` names or a glob from the
named module.

| Test | Assertion |
| --- | --- |
| `root_manifest_declares_unreachable_pub_and_msrv` | root `Cargo.toml` has `[workspace.lints.rust] unreachable_pub = "warn"` and `[workspace.package] rust-version = "1.100.1"` |
| `sdk_manifest_declares_publish_and_features` | `sdk/Cargo.toml` has `[package] publish = false`; `[features]` has `default = ["driver-exports"]`, `driver-exports = []`, `test-trust-roots = []`, `sdk-internals = []`, and `test-seams = []` |
| `proto_and_perf_manifests_are_unpublishable` | `crates/flex-odbc-proto/Cargo.toml` and `tools/perf/Cargo.toml` have `[package] publish = false` |
| `dependent_crates_enable_required_features` | `test-harness` enables `sdk-internals`, `test-seams`, `test-trust-roots`; `tools/perf` enables `sdk-internals`, `test-trust-roots` and not `test-seams`; `tools/client-simulator` and `fuzz` enable `sdk-internals`; `sdk/abi-tests` dev-dependency enables `sdk-internals` and keeps `default-features = false`; `setup` does not enable `sdk-internals` or `test-seams` and keeps `default-features = false`; `tools/perf` does not reference `install_scripted_*`, `take_scripted_*`, or `clear_token_cache` |
| `sdk_lib_exposes_only_api_publicly` | `sdk/src/lib.rs` declares an unconditional `pub mod api;`; every internal module is declared and has no unconditional `pub mod`; no unconditional top-level `pub use` re-exports an internal module; each of `config`, `error`, `ipc`, `odbc`, `platform`, `setup_engine`, `transport` is publicly reachable under `feature = "sdk-internals"` (a feature-gated `pub mod` or a feature-gated `pub use crate::<name>`) and has a non-`pub` declaration for the default build |
| `api_facade_reexports_curated_surface` | `sdk/src/api.rs` (or `sdk/src/api/mod.rs`) exists and is non-empty; each of the 24 curated names is re-exported from its internal module path (`crate::config::DriverConfig`, `crate::error::ConfigError`, `crate::odbc::connect::{HostConnectionTester, HostEnumerator}`, `crate::platform::{decode_ansi, encode_ansi, registry}`, `crate::setup_engine::dialog::Win32Dialog`, `crate::setup_engine::dsn`, `crate::setup_engine::engine::{Confirmation, DialogOutcome, EngineError, Mode, NameField, Outcome, PWD_KEY, RunOptions, ScriptedDialog, SetupConfirm, SetupDialog, SetupEngine}`, `crate::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope}`) explicitly or via a glob from the named module |
| `setup_imports_use_api_facade` | every `flex_odbc::` path in `setup/src/*.rs` starts with `flex_odbc::api`; no internal path remains; all 24 curated names are imported from `flex_odbc::api` |
| `test_seams_are_cfg_gated` | the 7 `SCRIPTED_*` statics, the `install_scripted_*` / `take_scripted_*` functions, and `clear_token_cache` in `oauth/{browser,device,discovery,http}.rs`, `odbc/auth/seams.rs`, and `setup_engine/engine.rs` are gated with `#[cfg(any(test, feature = "test-seams"))]` (directly or via an enclosing cfg-gated module) |
| `environment_holds_seams_and_connect_uses_them` | `sdk/src` defines a `Seams` type; `Environment` holds a `Seams` value and `Environment::new` initializes it; production `Seams` uses the system implementations and under `cfg(any(test, feature = "test-seams"))` resolves the installed scripted OAuth seams at construction or use time (the test does not pin snapshot timing); `odbc/connect.rs` uses `Seams` and calls `oauth2_material`; `oauth2_material` takes a `Seams` parameter and builds `AcquisitionSeams` from it; `RefreshContext` stores `Seams`; `refresh_oauth2` uses the stored `Seams` |
| `repo_hygiene_docs_and_gitattributes` | `AGENTS.md` exists, points to `CLAUDE.md`, and is at most 20 lines; `CONTRIBUTING.md` mentions `pwsh`, `gate.ps1`, and `worktree`/`.worktrees`, and does not contain `cargo test --workspace`; `.gitattributes` contains only `*.ps1 text eol=lf` (comments and blank lines allowed) |

`test-harness/tests/module_boundaries.rs` is updated in the same fixture
commit so the existing suite stays consistent with the new layout:

- `connstr_module_is_neutral` asserts `sdk/src/lib.rs` declares `mod connstr;`
  (any visibility) instead of `pub mod connstr;`.
- `external_import_paths_are_preserved` asserts `setup/src/config_dsn.rs`
  imports `HostConnectionTester` and `HostEnumerator` from `flex_odbc::api`
  (any `flex_odbc::api::...` path) instead of `flex_odbc::odbc::connect`.
- The now-unused `declares_pub_mod` helper is removed.

The test does not pin the exact `Seams` field or accessor names, the nested
module structure of `api.rs`, or the exact visibility syntax used to make the
seven modules reachable under `sdk-internals`.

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
| `root_manifest_declares_unreachable_pub_and_msrv` | host-only tooling | red: root `Cargo.toml` lacks `unreachable_pub` and has `rust-version = "1.85"` | **green** |
| `sdk_manifest_declares_publish_and_features` | host-only tooling | red: `sdk/Cargo.toml` lacks `publish = false`, `sdk-internals`, and `test-seams` | **green** |
| `proto_and_perf_manifests_are_unpublishable` | host-only tooling | red: proto and perf manifests lack `publish = false` | **green** |
| `dependent_crates_enable_required_features` | host-only tooling | red: dependent crates do not enable the required features | **green** |
| `sdk_lib_exposes_only_api_publicly` | host-only tooling | red: `sdk/src/lib.rs` has no `pub mod api;` and declares the internal modules `pub mod` unconditionally | **green** |
| `api_facade_reexports_curated_surface` | host-only tooling | red: `sdk/src/api.rs` is absent | **green** |
| `setup_imports_use_api_facade` | host-only tooling | red: `setup/src` imports the internal `flex_odbc::*` paths | **green** |
| `test_seams_are_cfg_gated` | host-only tooling | red: the 7 statics and seam functions are ungated | **green** |
| `environment_holds_seams_and_connect_uses_them` | host-only tooling | red: `Seams` is undefined, `Environment` holds no `Seams`, and the connect path reads the statics | **green** |
| `repo_hygiene_docs_and_gitattributes` | host-only tooling | red: `AGENTS.md` and `.gitattributes` are absent, and `CONTRIBUTING.md` lacks `pwsh`/`gate.ps1`/worktree and contains `cargo test --workspace` | **green** |

## Conflicts / pending

- **`.ps1` LF observation.** `git ls-files --eol '*.ps1'` shows every tracked
  `.ps1` file is already LF in this worktree (`i/lf w/lf`), so adding
  `.gitattributes` with `*.ps1 text eol=lf` is a no-op for renormalization.
  The test still asserts the file contains only that pattern.
- **Full-repo normalization stays deferred.** `docs/archive/deferred/open.md`
  `DEF-2026-12-18-gitattributes-normalize` (detail in
  `docs/archive/deferred/archive/2026-12.md`) records the 343 CRLF files including 18
  under `.claude/`; the lane cannot write `.claude/`, so the operator applies
  full-repo normalization. This task does not change `docs/archive/deferred.md` or
  `docs/archive/deferred/open.md`.
- **`unreachable_pub` and the internal module container.** The brief suggests
  `#[cfg_attr(not(feature = "sdk-internals"), allow(unreachable_pub))]` on the
  internal module container as one way to keep the feature-off build
  warning-free, but the test contract requires no unconditional `pub mod` for
  the internal modules. The coder must use a visibility design that is
  `pub(crate)` by default and publicly reachable under `sdk-internals` (for
  example `#[cfg(feature = "sdk-internals")] pub mod odbc;` plus
  `#[cfg(not(feature = "sdk-internals"))] pub(crate) mod odbc;`, or
  `pub(crate) mod odbc;` plus
  `#[cfg(feature = "sdk-internals")] pub use crate::odbc;`). The test accepts
  either form.
- **`Seams` location and names not pinned.** The test checks that `Seams` is
  defined in `sdk/src`, `Environment` holds it, `oauth2_material` takes it and
  builds `AcquisitionSeams` from it, `RefreshContext` stores it, and
  `refresh_oauth2` uses it; the field and accessor names are the coder's
  choice.
- **`Seams` capture timing not pinned.** The spec requires `Environment` to
  hold a `Seams` value and the connect/refresh paths to use it, but does not
  require a one-time snapshot at `Environment::new()`. Two existing tests
  (`test-harness/tests/oauth_flows.rs`
  `token_transport_failure_refetches_discovery_but_surfaces_08001` and
  `invalid_grant_deletes_the_persisted_entry_before_reacquiring`) install a new
  scripted transport after `alloc_env()` and reconnect on the same environment,
  so under `cfg(any(test, feature = "test-seams"))` the seams must resolve the
  installed scripted seams at construction or at use time. The test checks only
  that `Environment` holds `Seams` and the connect/refresh paths use it.
- **`api.rs` nested structure not pinned.** The test checks that each curated
  name is re-exported from its internal module path and that setup imports
  only from `flex_odbc::api`; the coder may nest `pub mod` blocks or re-export
  at the top level.
- **`AGENTS.md` length bound.** The test requires at most 20 lines for the
  "short pointer" requirement.
- No ODBC reference or capture conflict applies; this is a tooling contract.
