# Host module production dependency cycles (Phase 0, tooling)

Plan task: `refactor-f30-host-module-cycles`. Finding: accepted module-boundary
finding F30 (medium) in `docs/audits/architecture/agreed-findings.md` (`:358-402`,
"F30 — medium — module dependency cycles inside the host crate") and
`docs/tracking/items/2026-12/F30.md`.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
module-boundary refactor with no ODBC behavior, SQLSTATE, or wire-protocol
change. There is no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, and no
`docs/archive/deferred/open.md` change (F30 is not a DEF entry). No `docs/tracking`
change. Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`,
`proto/`, `samples/`, `scripts/`, or `docs/archive/deferred/open.md` changes. The tester
changes only this spec and `test-harness/tests/host_module_cycles.rs`; the coder
implements the refactor and updates the F30 status in
`docs/audits/architecture/agreed-findings.md` only.

## Base state (re-verified at `origin/main` `2c6cb2e0`)

The seven owning modules are `sdk/src/oauth/` (`mod.rs`),
`sdk/src/odbc/` (`mod.rs`), `sdk/src/platform.rs` + `sdk/src/platform/`,
`sdk/src/launcher.rs`, `sdk/src/config.rs`, `sdk/src/setup_engine/` (`mod.rs`),
and `sdk/src/trace.rs`. Production `crate::<module>` references among them at
base:

| From | To | Evidence |
| --- | --- | --- |
| `platform` | `oauth` | `platform/token_store.rs:18-19` (`oauth::cache::{CacheEntry, CacheKey}`, `oauth::protected_store::{MAX_AGE_SECONDS, MAX_ENTRIES, MAX_ENTRY_BYTES, Plaintext, ProtectedTokenStore, self}`), `platform/winhttp.rs:37` (`oauth::http::{ExchangeCancel, HttpPolicy, ProxyPolicy}`) |
| `oauth` | `setup_engine` | `oauth/config.rs:20` (`setup_engine::dsn::ConnectionString`; `connstr::ConnectionString` already exists and `setup_engine::dsn` re-exports it) |
| `oauth` | `platform` | allowed downward direction: `oauth/browser.rs:30`, `oauth/cache.rs:228`, `oauth/device.rs:98,105`, `oauth/http.rs:1034,1067` |
| `setup_engine` | `config` | `setup_engine/engine.rs:23`, `setup_engine/provider.rs:20` |
| `setup_engine` | `platform` | `setup_engine/provider.rs:22,299,302`, `setup_engine/registry.rs:19` |
| `setup_engine` | `trace` | `setup_engine/provider.rs:325,338,345` |
| `config` | `platform` | `config.rs:27,783,802,814,818` |
| `config` | `trace` | `config.rs:215,241,736` |
| `launcher` | `platform`, `trace`, `config` | `launcher.rs:28,729,741,1310,1323,1333,1378` |
| `odbc` | `oauth`, `platform`, `config`, `launcher`, `setup_engine`, `trace` | one-way; `odbc` is the top layer |

- `trace -> platform` (`trace.rs:31`) is **test-only**: the import sits under
  `#[cfg(test)]` at `trace.rs:30`. In production, `trace` has no outgoing edge
  to the seven modules at base.
- The remaining production cycles are `platform <-> oauth` and
  `oauth -> setup_engine -> config -> trace <- ...` / `platform -> oauth ->
  setup_engine -> config -> platform`. The scanner's base edges are:
  `config -> [platform, trace]`, `launcher -> [config, platform, trace]`,
  `oauth -> [platform, setup_engine]`,
  `odbc -> [config, launcher, oauth, platform, setup_engine, trace]`,
  `platform -> [oauth]`, `setup_engine -> [config, platform, trace]`,
  `trace -> []`.
- Already broken at base (production): `oauth -> odbc`, `config -> odbc`,
  `trace -> odbc`, `launcher -> odbc` (`launcher` uses the `LauncherChannel`
  trait instead of `odbc::handles::Channel`), `setup_engine -> odbc`, and
  `config -> setup_engine`.
- Neutral modules at base: `sdk/src/auth_error.rs`, `sdk/src/connstr.rs`,
  `sdk/src/sql_dialect.rs`, `sdk/src/odbc_info.rs`, `sdk/src/odbc_types.rs`.
  None references the seven modules in production code (regression pin).

## Scope

In scope (behavior-preserving module-boundary refactor; no wire, server, or
ODBC behavior change):

1. **Break `platform -> oauth` (token cache).** Move the shared token-cache
   types — `Flow`, `CacheKey`, `CacheEntry`, `ProtectedTokenStore`,
   `Plaintext`, the `MAX_*` constants, and payload parse/serialize — into a
   neutral module (for example `sdk/src/token_cache.rs`) that both `oauth` and
   `platform` depend on. `platform/token_store.rs` imports the moved items from
   that neutral module instead of `crate::oauth`.
2. **Break `platform -> oauth` (HTTP policy).** Move the HTTP policy types —
   `TlsPolicy`, `ProxyPolicy`, `HttpPolicy`, `ExchangeCancel` — into a neutral
   module (for example `sdk/src/http_policy.rs`) that both `oauth` and
   `platform` depend on. `platform/winhttp.rs` imports them from the neutral
   module instead of `crate::oauth::http`.
3. **Break `oauth -> setup_engine`.** `sdk/src/oauth/config.rs` imports
   `ConnectionString` from `crate::connstr` directly (`connstr::ConnectionString`
   already exists; `setup_engine::dsn` re-exports it). No other production
   `crate::setup_engine` reference exists under `sdk/src/oauth/`.
4. **Behavior preservation.** The moved types and functions keep their behavior,
   re-exports, and tests. All existing unit tests in `oauth`, `platform`, and
   `setup_engine` stay green. `sdk/src/lib.rs` declares the new neutral modules.
5. **Docs.** The coder updates the F30 status in
   `docs/audits/architecture/agreed-findings.md` only: the F30 `- Status:` line and the
   matching summary-table row, following the F33/F34 status-update pattern.

Out of scope:

- No behavior, SQLSTATE, wire-protocol, baseline, test-data, or conformance
  change.
- No new dependency and no `Cargo.toml`/`Cargo.lock` change.
- No change to `proto/`, `samples/`, `scripts/`, `tools/sqlserver-baseline/`,
  `test-data/expected/`, `docs/archive/deferred/open.md`, or `docs/tracking`.
- No `.claude/` writes.
- No requirement to remove the allowed downward edges (`oauth -> platform`) or
  the one-way edges from `odbc` or to `platform`/`trace`; only acyclicity and
  the absent edges below are pinned.
- New neutral module names and exact file layout are the coder's choice; the
  test does not pin them.

## Target contract

- **Acyclic production graph.** The direct `crate::<module>` dependency graph
  among `{oauth, odbc, platform, launcher, config, setup_engine, trace}` built
  from non-test code is acyclic. Any cycle path is reported on failure. Each
  of the seven modules must still have production source files (no vacuous
  pass).
- **Removed edges absent.** `platform` production code does not reference
  `crate::oauth`; `oauth` production code does not reference
  `crate::setup_engine`.
- **Already-broken edges stay absent.** `oauth`, `config`, `trace`,
  `setup_engine`, and `launcher` production code do not reference `crate::odbc`;
  `config` production code does not reference `crate::setup_engine`.
- **Neutral modules stay neutral.** `auth_error`, `sql_dialect`, `odbc_info`,
  `odbc_types`, and `connstr` production code does not reference any of the
  seven modules, and each exists.
- **New neutral modules.** The shared modules that receive the moved token-cache
  and HTTP-policy types must not depend on the seven owning modules either; the
  test does not name them, per the plan.
- **No behavior change otherwise.** All existing `oauth`, `platform`,
  `setup_engine`, `config`, `trace`, `launcher`, and `odbc` tests stay green.

## Required coder tests

No new behavior test is required: the refactor moves types between modules and
re-exports them. The coder keeps the existing unit tests green (moving a test
with its type when the type moves, or keeping it through the re-export), and
the structural test in `test-harness/tests/host_module_cycles.rs` is the red
fixture.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib oauth:: -- --test-threads=1
cargo test -q -p flex-odbc --lib platform:: -- --test-threads=1
cargo test -q -p flex-odbc --lib setup_engine:: -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test host_module_cycles -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/host_module_cycles.rs` is the executable form of this spec.
It compiles on the current tree and is a red structural assertion fixture. It
reads `sdk/src/**/*.rs` relative to `CARGO_MANIFEST_DIR`'s parent, normalizes
CRLF to LF, strips Rust comments and string-literal contents, tokenizes the
source, removes inline `#[cfg(test)]` items, and excludes external module files
declared only under `#[cfg(test)] mod <name>;`. It assigns each file to its
owning module by the first path component under `sdk/src` (or the file stem for
`<module>.rs`), extracts crate-root module references from `crate::<name>` and
`crate::{<name>, ...}`, ignores self-references, and builds the production edge
set. It does not pin neutral module names, file layout, formatting, or re-export
shapes.

| Test | Assertion | Base |
| --- | --- | --- |
| `host_module_production_graph_is_acyclic` | Every host module has production files; the production graph among the seven modules is acyclic (DFS reports the cycle path and the edge set) | red: `platform -> oauth -> platform` (also `oauth -> setup_engine`) |
| `removed_module_cycle_edges_stay_absent` | No production references for `platform -> oauth`, `oauth -> setup_engine`, `oauth/config/trace/setup_engine/launcher -> odbc`, or `config -> setup_engine`, reporting offending files | red: `platform/token_store.rs:18-19`, `platform/winhttp.rs:37`, `oauth/config.rs:20` |
| `neutral_modules_do_not_reference_host_modules` | `auth_error`, `connstr`, `odbc_info`, `odbc_types`, `sql_dialect` each exist and have no production reference to any of the seven modules | green (regression pin) |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `host_module_production_graph_is_acyclic` | host-only tooling | red: `platform -> oauth -> platform` cycle | **green** |
| `removed_module_cycle_edges_stay_absent` | host-only tooling | red: `platform -> oauth` and `oauth -> setup_engine` present | **green** |
| `neutral_modules_do_not_reference_host_modules` | host-only tooling | green (regression pin) | **green** |

## Conflicts / pending

- None. The F30 fix is a behavior-preserving module-boundary refactor with no
  reference conflict and no capture dependency.
- Base-state note: the plan listed `trace -> platform` (`trace.rs:31`), but
  that import is under `#[cfg(test)]` (`trace.rs:30`), so production `trace`
  has no edge to the seven modules at `2c6cb2e0`. This does not change the
  target contract (only acyclicity and the absent edges above are pinned).
- `oauth -> platform` is the allowed downward direction and is not asserted
  absent. `odbc` remains the top layer; its one-way edges are allowed as long
  as the graph is acyclic.
- The coder may name the new neutral modules differently and choose file or
  directory layouts; the test discovers modules from `sdk/src` paths and checks
  only the graph and the absent edges.
