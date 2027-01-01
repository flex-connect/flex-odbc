# Mechanical sweeps (Phase 11, tooling)

Plan task: `11-mechanical-sweeps`. Findings: Grok 08 G8-27 (A7), G8-28 (A8),
and G8-32 (E4).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/mechanical_sweeps.rs`; the coder implements the generic
`OdbcText` trait, `crate::sync::MutexExt`, and the `crate::trace` facade.

## Scope

In scope (behavior-neutral refactor; no logic, SQLSTATE, wire-protocol, or
baseline change):

1. **Generic `OdbcText` (G8-27, A7).**
   - Add `trait OdbcText { type Unit; unsafe fn read(...); unsafe fn write(...); }`
     with `struct Ansi` and `struct Wide` implementing it.
   - Replace the `wide: bool` parameters in `sdk/src/odbc/ffi/statement.rs`
     (12), `sdk/src/odbc/ffi/connection.rs` (3), and
     `sdk/src/odbc/ffi/common.rs` `write_attribute_output` (1) with a generic
     parameter bounded by `OdbcText`.
   - The ANSI and wide entrypoints pass `Ansi` and `Wide` at the call sites.
   - The existing `OdbcText` trait in `sdk/src/odbc/ffi/catalog.rs` (used by
     `CatalogCall::read`) is extended or renamed so no `OdbcText` trait under
     `sdk/src` lacks `type Unit`, `unsafe fn read`, and `unsafe fn write`.

2. **`MutexExt` and the `Mutex::lock` guard (G8-28, A8).**
   - Add `pub(crate) trait MutexExt<T> { fn lock_recover(&self) -> MutexGuard<'_, T>; }`
     in `crate::sync` (new `sdk/src/sync.rs`, declared in `sdk/src/lib.rs`),
     implemented for `Mutex<T>`.
   - Replace the inline `.unwrap_or_else(|poisoned| poisoned.into_inner())`
     sites across `sdk/src` (113 occurrences in 22 files today, including the
     12 `Condvar::wait`/`wait_timeout` sites and the existing `lock` helpers)
     so the pattern remains only in `sdk/src/sync.rs`.
   - Add a `clippy.toml` `disallowed-methods` entry for
     `std::sync::Mutex::lock`, allow `clippy::disallowed_methods` on the sync
     module/trait implementation, and enable the lint (workspace lints
     `disallowed_methods = "warn"` or a crate-level `warn`/`deny`).

3. **`crate::trace` facade (G8-32, E4).**
   - Add a tiny `crate::trace` facade (`sdk/src/trace.rs` or
     `sdk/src/trace/mod.rs`, declared in `sdk/src/lib.rs`) with
     `pub(crate) fn warn(args: std::fmt::Arguments<'_>)`.
   - Contract: read `FLEX_ODBC_TRACE_FILE`; when set to a non-empty path,
     append the formatted message plus a newline to that file (best-effort;
     open/create/append; a failure is ignored and must not panic or recurse);
     when unset or empty, write the formatted message plus a newline to stderr
     (preserving the current `eprintln!` behavior). Use `std` only (no new
     dependencies). The facade writes only the formatted message and must not
     read or format secret material; callers keep their existing messages,
     which contain no credentials.
   - Replace all 12 `eprintln!` sites in the 7 files below with
     `trace::warn(format_args!(...))`; `sdk/src` non-test code has zero
     `eprintln!`.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. The existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle and
  must stay green.
- No change to `scripts/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `docs/archive/deferred.md`.
- No new dependencies (the test uses `std` only).
- The two `wide: bool` occurrences in `sdk/src/odbc/ffi/catalog.rs` (the
  `RawArgs` field and `RawArgs::new` parameter) are not required to be removed:
  the goal names only `statement.rs`, `connection.rs`, and `common.rs`. The
  coder may migrate them to the new trait or leave them; the test does not
  assert their removal.

## Measured current tree

### 1. `wide: bool` parameters

| File | Count | Functions |
| --- | ---: | --- |
| `sdk/src/odbc/ffi/statement.rs` | 12 | `col_attribute`, `tables`, `columns`, `primary_keys`, `statistics`, `special_columns`, `foreign_keys`, `procedures`, `table_privileges`, `column_privileges`, `procedure_columns`, `get_desc_rec` |
| `sdk/src/odbc/ffi/connection.rs` | 3 | `get_info`, `set_connect_attr`, `get_connect_attr` |
| `sdk/src/odbc/ffi/common.rs` | 1 | `write_attribute_output` |
| `sdk/src/odbc/ffi/catalog.rs` | 2 | `RawArgs` field and `RawArgs::new` parameter (out of scope) |

The current tree already has `pub(super) trait OdbcText` in
`sdk/src/odbc/ffi/catalog.rs` with `unsafe fn read` only, and
`struct AnsiText`/`struct WideText`. It has no `type Unit`, no `write`, and no
`struct Ansi`/`struct Wide`.

### 2. Inline poison recovery

113 occurrences of `.unwrap_or_else(|poisoned| poisoned.into_inner())` across
22 files (the goal says 20 files; the tree moved):

| File | Count |
| --- | ---: |
| `sdk/src/ipc/grpc.rs` | 1 |
| `sdk/src/ipc/trust_roots.rs` | 2 |
| `sdk/src/launcher.rs` | 4 |
| `sdk/src/oauth/browser.rs` | 5 |
| `sdk/src/oauth/cache.rs` | 8 |
| `sdk/src/oauth/device.rs` | 12 |
| `sdk/src/oauth/discovery.rs` | 14 |
| `sdk/src/oauth/http.rs` | 9 |
| `sdk/src/oauth/mod.rs` | 2 |
| `sdk/src/oauth/protected_store.rs` | 1 |
| `sdk/src/odbc/auth/oauth_flow.rs` | 4 |
| `sdk/src/odbc/auth/seams.rs` | 6 |
| `sdk/src/odbc/diag.rs` | 1 |
| `sdk/src/odbc/ffi/cancel.rs` | 9 |
| `sdk/src/odbc/handles/channel.rs` | 6 |
| `sdk/src/odbc/handles/connection.rs` | 13 |
| `sdk/src/odbc/handles/mod.rs` | 1 |
| `sdk/src/odbc/handles/registry.rs` | 2 |
| `sdk/src/platform/token_store.rs` | 3 |
| `sdk/src/platform/windows.rs` | 5 |
| `sdk/src/session.rs` | 3 |
| `sdk/src/setup_engine/engine.rs` | 2 |

Of these, 12 are `Condvar::wait`/`wait_timeout` sites (`launcher.rs` 2,
`oauth/mod.rs` 1, `odbc/handles/channel.rs` 6, `session.rs` 2,
`oauth/discovery.rs` 1) and 101 are `Mutex::lock` sites. The existing helpers
`handles::lock` (`odbc/handles/mod.rs:47`), `session::lock` (`session.rs:848`),
`ipc::grpc::lock` (`ipc/grpc.rs:768`), and `launcher::lock`
(`launcher.rs:372`), plus the inherent `lock` methods in `launcher.rs:280`,
`oauth/mod.rs:74`, `oauth/protected_store.rs:356`, and `odbc/diag.rs:344`,
contain the pattern. They either delegate to `MutexExt::lock_recover` or are
replaced by it; the test allows the inline pattern only in `sdk/src/sync.rs`.

### 3. `eprintln!` sites

12 sites across 7 files (the goal's list names `channel.rs`, `allocation.rs`,
`launcher.rs` (3), and `provider.rs` (3); the tree has 12 total):

| File | Lines |
| --- | --- |
| `sdk/src/launcher.rs` | 314, 324, 692, 712 |
| `sdk/src/setup_engine/provider.rs` | 279, 290, 295 |
| `sdk/src/odbc/ffi/allocation.rs` | 90 |
| `sdk/src/odbc/handles/channel.rs` | 513 |
| `sdk/src/odbc/handles/env.rs` | 569 |
| `sdk/src/odbc/ffi/test_trust.rs` | 29 |
| `sdk/src/sidecar.rs` | 470 |

## Target layout

### 1. Generic `OdbcText`

- `trait OdbcText` is defined under `sdk/src` with `type Unit`, `unsafe fn read`,
  and `unsafe fn write`; every `trait OdbcText` definition under `sdk/src` has
  all three.
- `struct Ansi` and `struct Wide` are defined under `sdk/src` and each
  implements `OdbcText`.
- `sdk/src/odbc/ffi/statement.rs`, `sdk/src/odbc/ffi/connection.rs`, and
  `sdk/src/odbc/ffi/common.rs` non-test code has no `wide: bool` parameter and
  uses `OdbcText` as a generic parameter in a function signature.
- `statement.rs` and `connection.rs` non-test code use `Ansi` and `Wide` at the
  ANSI/wide call sites.

Not pinned: the file location of the trait and structs (anywhere under
`sdk/src`), the exact `read`/`write` parameter lists, the `Unit` associated
type, the helper names, and whether `catalog.rs`'s `RawArgs.wide` is migrated.

### 2. `MutexExt`

- `sdk/src/sync.rs` exists and `sdk/src/lib.rs` declares `mod sync`.
- `sdk/src/sync.rs` defines `trait MutexExt` with `fn lock_recover` returning
  `MutexGuard`, implements `MutexExt` for `Mutex`, and allows
  `clippy::disallowed_methods`.
- `clippy.toml` has a `disallowed-methods` entry whose `path` ends in
  `Mutex::lock` (for example `std::sync::Mutex::lock`).
- `clippy::disallowed_methods` is enabled in `[workspace.lints.clippy]` at
  `"warn"`/`"deny"` or as a crate-level `#![warn(clippy::disallowed_methods)]`/
  `#![deny(...)]` in `sdk/src/lib.rs`.
- No inline `.unwrap_or_else(...into_inner...)` poison recovery remains in
  `sdk/src` outside `sdk/src/sync.rs` (all code, including `#[cfg(test)]`
  modules).

Not pinned: the helper used for the 12 `Condvar` wait sites (for example a
`CondvarExt` or a free function in `crate::sync`), the exact `lock_recover`
body, and whether the existing `lock` helpers delegate or are removed.

### 3. `crate::trace`

- `sdk/src/trace.rs` (or `sdk/src/trace/mod.rs`) exists and `sdk/src/lib.rs`
  declares `mod trace`.
- The module defines `pub(crate) fn warn(args: std::fmt::Arguments<'_>)`.
- The module reads `FLEX_ODBC_TRACE_FILE`, writes to the env-configured file,
  and falls back to `stderr` when it is unset or empty.
- The module uses `std` only (no new dependencies) and does not reference
  secret/oauth/password/credential material.
- `sdk/src` non-test code has zero `eprintln!`.
- Each of the 7 files that had `eprintln!` sites references `trace` and calls
  `warn(...)`.

Not pinned: the exact file-writing API (`OpenOptions`, `File`, or `fs`), the
exact fallback write call, and the exact message text (the existing messages
stay).

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- The existing ANSI/wide, catalog, descriptor, attribute, OAuth, launcher,
  setup-provider, and sidecar tests pass unchanged.
- No new dependencies.
- The generic `OdbcText` trait replaces the `wide: bool` parameters in the
  three named files; the ANSI and wide entrypoints pass `Ansi` and `Wide`.
- `crate::sync::MutexExt::lock_recover` is the single poison-recovery helper;
  `Mutex::lock` is disallowed outside `crate::sync`.
- `crate::trace::warn` is the single diagnostic channel; no `eprintln!` remains
  in `sdk/src` non-test code.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q -p flex-odbc-test-harness --test mechanical_sweeps -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in these commands are the behavior oracle.

## Test contract

`test-harness/tests/mechanical_sweeps.rs` is the executable form of this spec.
It is a red structural assertion fixture: it fails on the current tree and
passes once the coder implements the three items. It adds no dependencies and
reads repository files relative to `CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments while preserving string
literals, and strips `#[cfg(test)]` items for non-test assertions. It tokenizes
cleaned source for trait, struct, impl, signature, attribute, macro, and
method checks, so formatting and whitespace do not matter.

| Test | Assertion |
| --- | --- |
| `odbc_text_is_generic` | every `trait OdbcText` under `sdk/src` declares `type Unit`, `unsafe fn read`, and `unsafe fn write`; `struct Ansi` and `struct Wide` exist and implement `OdbcText`; `ffi/statement.rs`, `ffi/connection.rs`, and `ffi/common.rs` non-test code has no `wide: bool` parameter and uses `OdbcText` in a function signature; `statement.rs` and `connection.rs` use `Ansi` and `Wide` |
| `mutex_ext_replaces_inline_poison_recovery` | `sdk/src/sync.rs` exists and `lib.rs` declares `mod sync`; `trait MutexExt` declares `fn lock_recover` returning `MutexGuard`, is implemented for `Mutex`, and allows `clippy::disallowed_methods`; `clippy.toml` has a `disallowed-methods` entry with a `path` ending in `Mutex::lock`; the lint is enabled in workspace lints or crate-level; no inline `.unwrap_or_else(...into_inner...)` remains in `sdk/src` outside `sync.rs` |
| `trace_facade_replaces_eprintln` | `sdk/src/trace.rs` (or `trace/mod.rs`) exists and `lib.rs` declares `mod trace`; `pub(crate) fn warn` takes `fmt::Arguments`; the module reads `FLEX_ODBC_TRACE_FILE`, writes to the file, falls back to `stderr`, uses `std` only, and references no secret/oauth/password/credential material; `sdk/src` non-test code has zero `eprintln!`; the 7 former `eprintln!` files reference `trace` and call `warn(...)` |

The test does not pin the trait/struct file locations, the exact `read`/`write`
signatures, the `Unit` type, the helper names, the `Condvar` helper, the
file-writing API, or the message text.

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
| `odbc_text_is_generic` | host-only tooling | red: `OdbcText` lacks `Unit`/`write`; `Ansi`/`Wide` are undefined; `wide: bool` is present in the three files; `OdbcText` is not used in their signatures | **green** |
| `mutex_ext_replaces_inline_poison_recovery` | host-only tooling | red: `sdk/src/sync.rs` and `MutexExt` are absent; `clippy.toml` has no `disallowed-methods` entry; the inline pattern is present in 22 files | **green** |
| `trace_facade_replaces_eprintln` | host-only tooling | red: `sdk/src/trace.rs` is absent; 12 `eprintln!` sites remain in 7 files | **green** |

## Conflicts / pending

- **Goal counts differ from the current tree.** The goal says 20 files for the
  poison-recovery pattern; the measured tree has 113 occurrences across 22
  files. The goal's `eprintln!` list names `channel.rs`, `allocation.rs`,
  `launcher.rs` (3), and `provider.rs` (3); the measured tree has 12 sites
  across 7 files (`launcher.rs` has 4, plus `env.rs`, `test_trust.rs`, and
  `sidecar.rs`). The test uses the measured tree.
- **`catalog.rs` `wide: bool`.** The goal names only `statement.rs`,
  `connection.rs`, and `common.rs`. The two `wide: bool` occurrences in
  `sdk/src/odbc/ffi/catalog.rs` (`RawArgs` field and `RawArgs::new` parameter)
  are out of scope for the removal assertion. The existing `OdbcText` trait in
  `catalog.rs` must be extended or renamed so no `OdbcText` trait lacks
  `Unit`/`read`/`write`.
- **`Condvar` waits.** 12 of the 113 poison-recovery sites are
  `Condvar::wait`/`wait_timeout`, not `Mutex::lock`. The test requires the
  inline pattern to be gone outside `sdk/src/sync.rs`; the coder may add a
  `Condvar` helper in `crate::sync` or use another `sync` helper. The test does
  not pin its name.
- **Existing `lock` helpers.** `handles::lock`, `session::lock`,
  `ipc::grpc::lock`, `launcher::lock`, and the inherent `lock` methods contain
  the pattern. They must delegate to `MutexExt::lock_recover` or be replaced;
  the test allows the pattern only in `sdk/src/sync.rs`.
- **Trace env var name.** The finding says "ODBC tracing or an env-configured
  file" without naming the variable. This spec pins `FLEX_ODBC_TRACE_FILE` and
  the stderr fallback; the test asserts both.
- No ODBC reference or capture conflict applies; this is a tooling contract.
