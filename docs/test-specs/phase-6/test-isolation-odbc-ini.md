# Test isolation: `FLEX_ODBC_ODBCINI_ROOT` in the shared fixture (Phase 6)

Task: `6-test-isolation-odbc-ini`. Branch: `feat/test-isolation-odbc-ini`.
Test-only: no driver behavior change, no baseline change.

Scope: `DriverConfigFixture` (`crates/flex-odbc-test-support/src/driver_config.rs`)
sets only `FLEX_ODBC_ODBCINST_ROOT` today. `OdbcIni::from_env()`
(`sdk/src/setup/registry.rs`) therefore falls back to the developer's real
`HKCU\SOFTWARE\ODBC\ODBC.INI` and `HKLM\SOFTWARE\ODBC\ODBC.INI` for every ABI
and mock-conformance connect. A machine with a user DSN named `mock`, `café`,
`😀`, or `{a;b}}}` resolves and merges that entry instead of echoing the raw
connection string, so the raw-echo assertions are not hermetic. The fixture must
also inject a fresh, empty `FLEX_ODBC_ODBCINI_ROOT`.

This spec is a test-infrastructure change. **There is no ODBC entrypoint under
test, no Microsoft reference call, and no SQL Server capture.** The
Reference/Reference-digest and capture-oracle sections are not applicable and
are recorded as such below. The fixture commit is this spec; the coder's
test-support and regression-test change follows as the implementation commit.
`test-data/expected/*`,
`function-baselines.json`, `query-baselines.json`, and `REQUIRED_SCENARIOS` are
untouched.

## Reference

- None. No ODBC function semantics change. The contract is the existing
  test-only override documented at `sdk/src/setup/registry.rs`
  (`ODBCINI_ROOT_ENV`, both scopes mapped beneath the injected `HKCU` root) and
  the deferred item `docs/deferred.md` § "2026-12-06 — Direct-FFI and
  conformance connect tests read the real ODBC.INI — open".

## Reference digest

Not applicable: no ODBC entrypoint is added or changed and no capture exists.
There is no Returns/SQLSTATE/argument table to freeze.

## Frozen contract

1. `crates/flex-odbc-test-support/src/driver_config.rs` defines and the crate
   root (`crates/flex-odbc-test-support/src/lib.rs`) re-exports
   `pub const ODBCINI_ROOT_ENV: &str = "FLEX_ODBC_ODBCINI_ROOT";`. Its value must
   equal `flex_odbc::setup::registry::ODBCINI_ROOT_ENV`.
2. Every `DriverConfigFixture` (all constructors: `new`, `empty`, `unusable`,
   `with_sidecar`, `with_sidecar_and_timeout`, `with_sidecar_command`,
   `with_sidecar_command_and_timeout`) sets `FLEX_ODBC_ODBCINI_ROOT` in the same
   `EnvGuard` that sets `FLEX_ODBC_ODBCINST_ROOT`. The value is a fresh,
   empty registry root under `HKCU\SOFTWARE\FlexOdbcTests\...`, unique per
   fixture (process id plus a monotonic counter, the ODBCINST pattern). The
   fixture creates the empty base key; it does not create `\user` or `\system`.
3. `Drop` deletes the injected ODBC.INI root tree. `EnvGuard::drop` restores the
   prior `FLEX_ODBC_ODBCINI_ROOT` (including "was unset").
4. Nested fixtures keep last-fixture-wins (the existing `LOCK_DEPTH` behavior);
   the environment is restored to the outermost prior value.
5. No production/driver code changes. `sdk/`, `proto/`, the mock, `samples/`,
   and `scripts/` keep their behavior.

Because every ABI test uses `DriverConfigFixture` directly and every harness
fixture (`SidecarConfig`, the gRPC conformance and setup tests) wraps it, this
one helper covers both tiers.

## Regression test (frozen)

File: `test-harness/tests/test_isolation.rs`, whole file `#![cfg(windows)]`.
Function: `driver_config_fixture_isolates_odbc_ini`. One test.

It uses `flex_odbc_test_support::{DriverConfigFixture, ODBCINI_ROOT_ENV}` and
`flex_odbc::setup::registry::{OdbcIni, Scope}` and
`flex_odbc::platform::registry::{self, Root}`. It never seeds the real
`HKCU`/`HKLM` ODBC.INI.

Assertions, in order:

1. `assert_eq!(flex_odbc_test_support::ODBCINI_ROOT_ENV, flex_odbc::setup::registry::ODBCINI_ROOT_ENV);`
2. Capture `prior = std::env::var_os(ODBCINI_ROOT_ENV)`.
3. `let fixture = DriverConfigFixture::new();`
4. `let root = std::env::var(ODBCINI_ROOT_ENV).expect("the fixture sets the ODBC.INI root");`
5. `assert!(!root.trim().is_empty());`
6. `assert!(root.starts_with(r"SOFTWARE\FlexOdbcTests\"));`
7. `assert!(registry::open(Root::CurrentUser, &root).expect("open the injected root").is_some());`
   (the empty base key exists while the fixture is live).
8. `let ini = OdbcIni::from_env();`
9. For `scope` in `[Scope::User, Scope::System]`:
   `assert!(ini.data_sources(scope).expect("data sources").is_empty());`
10. For `name` in `["mock", "café", "😀", "{a;b}}}"]`, for both scopes:
    `assert!(ini.read_dsn_in(scope, name).expect("read").is_none());`
    and `assert!(ini.read_dsn(name).expect("read").is_none());`
11. `assert_eq!(ini.resolve("DSN=mock;"), None);` — the connect path has no DSN
    to merge, so the driver echoes the raw string.
12. `drop(fixture);`
13. `assert_eq!(std::env::var_os(ODBCINI_ROOT_ENV), prior);` — the existing
    `EnvGuard` restored the process environment.
14. `assert!(registry::open(Root::CurrentUser, &root).expect("open").is_none());`
    — the injected root tree was deleted.

## Affected tests (acceptance set; stay green, no edits)

Every test below reaches `OdbcIni::from_env()` through a `DriverConfigFixture`
and must pass unchanged after the fixture sets the empty root.

ABI tier, `sdk/abi-tests/tests/exports.rs`:

- `connect_w_through_the_dll` (`fn` line 2254) — the four raw-echo report-line
  assertions:
  - line 2326 `assert_eq!(last_report_line(), "DSN=mock;");`
  - line 2377 `assert_eq!(last_report_line(), "DSN=café;");`
  - line 2394 `assert_eq!(last_report_line(), "DSN=😀;");`
  - line 2411 `assert_eq!(last_report_line(), "DSN={a;b}}};");`
  (and the second `"DSN=mock;"` at line 2522).
- `driver_connect_w_through_the_dll` (`fn` line 1958) — raw echo of
  `DSN=mock;` (lines 2017-2019) and `DSN=café;` (lines 2037-2038); same
  exposure, also covered.
- Every other ABI test that calls `with_mock` (line 745) or constructs
  `DriverConfigFixture::with_sidecar` directly.

Harness tier:

- `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock`
  (`fn` line 14; `SidecarConfig` line 15) and
  `::explicit_pending_entries_still_fail_replay` (`fn` line 54;
  `SidecarConfig` line 55).
- All harness integration tests that construct `SidecarConfig` (40 files under
  `test-harness/tests/`, including the gRPC conformance and setup tests). The
  four DSN-seeding tests below override the value afterwards and are excluded
  from the "no edits" rule's effect on them.

## Tests that must NOT change

These seed a DSN deliberately and override `FLEX_ODBC_ODBCINI_ROOT` with their
own `EnvGuard`/fixture after the shared fixture, so the shared empty root is
only the prior value they restore:

- `test-harness/tests/setup_config_dsn.rs` (`build_fixture`: `DriverConfigFixture::new()`
  at line 134, then `EnvGuard::set(ODBCINI_ROOT_ENV, ...)` at line 148).
- `test-harness/tests/setup_connection_tester.rs` (`SidecarConfig` line 130,
  then `EnvGuard::set(ODBCINI_ROOT_ENV, ...)` at line 132, repeated at
  153/179/204/226).
- `test-harness/tests/connection_driver_connect_prompt.rs`
  (`EnvGuard::set(ODBCINI_ROOT_ENV, ...)` at line 159; the bad-root case at
  line 1024).
- `test-harness/src/function_baseline_replay.rs` `mod dsn_fixture` (lines
  67-117), installed per scenario after `SidecarConfig` for
  `driver_connect_registered_dsn_truncated_output` only.
- `test-harness/tests/setup_engine.rs` — does not use `DriverConfigFixture`; its
  own `EnvGuard` + `TestRoot` (`fixture()` at lines 107-110) stays as is.

Why: these tests need a *populated* ODBC.INI. Removing or reordering their
override would break the scenario, and the shared fixture's fresh root is
exactly the "prior value" their guard restores. `setup/src/config_dsn.rs` and
`sdk/src/setup/engine.rs` unit tests also use private `EnvGuard`/`TestRoot`
helpers and are untouched.

## Baseline (before the change, from this worktree)

- `cargo build -q --release -p flex-odbc` — ok.
- `cargo test -q -p flex-odbc-abi-tests --test exports -- --test-threads=1`
  — 94 passed, 0 failed.
- `cargo test -q -p flex-odbc-test-harness --test function_baseline_replay -- --test-threads=1`
  — 2 passed, 0 failed.

The developer machine used for this baseline had no colliding user DSN, so the
gap is latent here; the regression test proves it closed without needing a
poisoned registry.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no capture, no
  `PENDING_REPLAY` change. This is not a function-replay slice.
- Assertions: the regression test above is an ordinary `cargo test` unit of the
  harness tier, not `step_matches`.
- Acceptance: the ABI `exports` binary and the harness `function_baseline_replay`
  binary stay green, plus `test_isolation.rs::driver_config_fixture_isolates_odbc_ini`.

## Conflicts / pending

- None. No reference/capture conflict: there is no reference call and no
  capture. The change closes the open deferred item "2026-12-06 — Direct-FFI
  and conformance connect tests read the real ODBC.INI"; the architect updates
  `docs/deferred.md`, not the tester.
