# Workspace lint guardrails (Phase 11, tooling)

Plan task: `11-workspace-lint-guardrails`. Findings: Grok 07 G7-7 (H6) and
Grok 08 G8-31 (E3).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL, no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, and no `PENDING_REPLAY` work.
Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`, or
`docs/archive/deferred.md` changes. The tester changes only this spec and
`test-harness/tests/workspace_lints.rs`; the coder changes the manifests
(including the three standalone crates in W31), `clippy.toml`, and the source
fallout.

## Scope

In scope:

- Add `[lints] workspace = true` to the six member manifests that lack it:
  `crates/flex-odbc-server`, `crates/flex-odbc-test-support`,
  `samples/rust-sample`, `sdk/abi-tests`, `test-harness`,
  `tools/client-simulator`.
- Add the three server lints as crate-level attributes in
  `crates/flex-odbc-server/src/lib.rs` (see "Server crate" for why they are
  attributes rather than manifest tables).
- Add eleven clippy lints at `"warn"` to the root
  `[workspace.lints.clippy]`; keep the two existing `"deny"` lints.
- Add root `clippy.toml` with the three test allowances.
- Fix the non-test fallout (unwrap/expect/panic and the other new lints) or add
  a reasoned crate-level allow; handle `undocumented_unsafe_blocks` and
  `unsafe_op_in_unsafe_fn` fallout in `sdk/abi-tests` and `test-harness`; fix
  or ratchet the server crate's `missing_docs`, `fn_params_excessive_bools`,
  and `wildcard_enum_match_arm` fallout.

### Standalone crates (W31)

`fuzz`, `installer/custom-action`, and `tools/dm-proxy` are outside the
workspace: root `Cargo.toml` excludes `fuzz`, and the other two declare their
own `[workspace]`. Because `[lints] workspace = true` cannot reach the root
`[workspace.lints]` tables from a separate workspace, these three manifests
mirror the root tables directly as `[lints.rust]` and `[lints.clippy]`, with
the same keys and levels as root `[workspace.lints.rust]` and
`[workspace.lints.clippy]` at the time of implementation, and a comment
explaining why the tables are mirrored. Adding the lints to those crates
requires fixing the resulting source fallout (the coder's scope):

- Add `SAFETY:` comments for the undocumented unsafe blocks in
  `installer/custom-action` and `tools/dm-proxy`.
- Replace `let _ =` on must-use results in the fuzz targets and `dm-proxy`
  with `drop(...)` (or equivalent handling) to satisfy
  `let_underscore_must_use` / `let_underscore_future`.

Out of scope:

- `unreachable_pub` (owned by `11-visibility-facade`) and `too_many_lines`
  (owned by `11-long-function-extraction`). Do not add them; the test does not
  assert their absence.
- No ODBC behavior, entrypoint, SQLSTATE, wire-protocol, or baseline change.
- No new dependencies (the test parses the manifests with `std` only).
- No change to `scripts/gate.ps1`; it already runs clippy with `-D warnings`,
  so warn-level lints are enforced.

## Normative sources

- Cargo lints:
  https://doc.rust-lang.org/cargo/reference/manifest.html#the-lints-section and
  https://doc.rust-lang.org/cargo/reference/workspaces.html#the-lints-table
- Clippy lint list: https://rust-lang.github.io/rust-clippy/master/index.html,
  including `let_underscore_must_use` and `let_underscore_future`. On the
  pinned toolchain (Rust 1.100.1) these two are Clippy lints; the bare rustc
  names are deprecated (`renamed_and_removed_lints`) and have no effect.
- Clippy configuration (`allow-unwrap-in-tests`, `allow-expect-in-tests`,
  `allow-panic-in-tests`): https://doc.rust-lang.org/clippy/configuration.html
- rustc lints:
  https://doc.rust-lang.org/rustc/lints/listing/deny-by-default.html
  (`unsafe_op_in_unsafe_fn`)
- `missing_docs`:
  https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#missing-docs
- The task brief and the architect's decisions for
  `11-workspace-lint-guardrails`.

### Lint reference

| Lint | Tool / table | Level | What it catches |
| --- | --- | --- | --- |
| `unsafe_op_in_unsafe_fn` | rustc, `[workspace.lints.rust]` | `deny` (existing) | unsafe operations inside an `unsafe fn` without an inner `unsafe` block |
| `let_underscore_must_use` | clippy, `[workspace.lints.clippy]` | `warn` | `let _ =` discarding a `#[must_use]` value |
| `let_underscore_future` | clippy, `[workspace.lints.clippy]` | `warn` | `let _ =` dropping a future without awaiting it |
| `undocumented_unsafe_blocks` | clippy, `[workspace.lints.clippy]` | `deny` (existing) | an `unsafe` block without a `SAFETY:` comment |
| `unwrap_used` | clippy, `[workspace.lints.clippy]` | `warn` | `.unwrap()` / `.unwrap_err()` |
| `expect_used` | clippy, `[workspace.lints.clippy]` | `warn` | `.expect()` |
| `panic` | clippy, `[workspace.lints.clippy]` | `warn` | `panic!` |
| `todo` | clippy, `[workspace.lints.clippy]` | `warn` | `todo!` / `unimplemented!` |
| `dbg_macro` | clippy, `[workspace.lints.clippy]` | `warn` | `dbg!` |
| `mem_forget` | clippy, `[workspace.lints.clippy]` | `warn` | `std::mem::forget` |
| `redundant_clone` | clippy, `[workspace.lints.clippy]` | `warn` | a clone whose result is never used |
| `needless_pass_by_value` | clippy, `[workspace.lints.clippy]` | `warn` | a by-value parameter that is only borrowed |
| `large_futures` | clippy, `[workspace.lints.clippy]` | `warn` | a future whose size exceeds the configured threshold |
| `missing_docs` | rustc, server `[lints.rust]` | `warn` | a public item without documentation |
| `fn_params_excessive_bools` | clippy, server `[lints.clippy]` | `warn` | a function with more than the configured number of `bool` parameters |
| `wildcard_enum_match_arm` | clippy, server `[lints.clippy]` | `warn` | a `_` arm in a match on an enum |

On Rust 1.100.1, `let_underscore_must_use` and `let_underscore_future` are
Clippy lints; the bare rustc names are deprecated and have no effect. They
belong in `[workspace.lints.clippy]`, not `[workspace.lints.rust]`.

## Exact manifest and lint changes

### Root `Cargo.toml`

`[workspace.lints.rust]`:

```toml
[workspace.lints.rust]
# Every operation inside an `unsafe fn` needs its own `unsafe` block, so each
# one carries an auditable SAFETY comment.
unsafe_op_in_unsafe_fn = "deny"
```

`[workspace.lints.clippy]`:

```toml
[workspace.lints.clippy]
undocumented_unsafe_blocks = "deny"
unwrap_used = "warn"
expect_used = "warn"
panic = "warn"
todo = "warn"
dbg_macro = "warn"
mem_forget = "warn"
redundant_clone = "warn"
needless_pass_by_value = "warn"
large_futures = "warn"
let_underscore_must_use = "warn"
let_underscore_future = "warn"
```

Keep the existing `unsafe_op_in_unsafe_fn = "deny"` and
`undocumented_unsafe_blocks = "deny"` entries and their comments. Do not add
`unreachable_pub` or `too_many_lines`.

### Root `clippy.toml`

Create `clippy.toml` at the repository root:

```toml
allow-unwrap-in-tests = true
allow-expect-in-tests = true
allow-panic-in-tests = true
```

These exempt test functions/modules from `unwrap_used`, `expect_used`, and
`panic`; non-test code in the same crate is still linted.

### Member manifests

Add `[lints] workspace = true` to these six manifests (replacing the empty
`[lints]` table and its stale "does not inherit the host lints" comment):

- `crates/flex-odbc-server/Cargo.toml`
- `crates/flex-odbc-test-support/Cargo.toml`
- `samples/rust-sample/Cargo.toml`
- `sdk/abi-tests/Cargo.toml`
- `test-harness/Cargo.toml`
- `tools/client-simulator/Cargo.toml`

### Server crate (`crates/flex-odbc-server/Cargo.toml` and `src/lib.rs`)

Cargo rejects a manifest that combines `[lints] workspace = true` with local
`[lints.rust]`/`[lints.clippy]` tables. The exact error from the pinned
toolchain is:

```text
cannot override `workspace.lints` in `lints`, either remove the overrides or `lints.workspace = true` and manually specify the lints
```

The server crate therefore keeps `[lints] workspace = true` in its manifest
(like the other five members) and declares its three extra lints as crate-level
attributes at the top of `crates/flex-odbc-server/src/lib.rs`:

```rust
// Cargo rejects combining `[lints] workspace = true` with local
// `[lints.rust]`/`[lints.clippy]` tables, so the server-only lints are
// crate-level attributes.
#![warn(missing_docs)]
#![warn(clippy::fn_params_excessive_bools)]
#![warn(clippy::wildcard_enum_match_arm)]
```

The three attributes may be written one per line or combined in one
`#![warn(...)]` attribute. The server manifest does not declare the workspace
lint set explicitly; inheritance keeps the crate opted into future workspace
lints automatically.

## Allow policy

- Fix non-test `unwrap`/`expect`/`panic` sites (and the other new lint sites)
  in code. A crate-level `#![allow(...)]` is acceptable only when the crate
  cannot meet the lint yet, and must carry a reasoned comment on the allow
  explaining why and what would remove it. Prefer a targeted `#[allow(...)]`
  with a reason over a crate-level allow.
- Test code is exempt from `unwrap_used`, `expect_used`, and `panic` through
  `clippy.toml`. The exemption covers test functions and `#[cfg(test)]`
  modules, not library or binary code.
- `undocumented_unsafe_blocks` in `sdk/abi-tests` (about 1,483 unsafe blocks)
  and `test-harness` (about 351): either add a `SAFETY:` comment to every
  unsafe block or add a reasoned crate-level
  `#![allow(clippy::undocumented_unsafe_blocks)]` with a comment explaining why
  the crate cannot meet the lint yet. Either is accepted; the reason is
  required.
- `unsafe_op_in_unsafe_fn` fallout is handled the same way: add the inner
  `unsafe` block with a `SAFETY:` comment, or a reasoned crate-level allow
  where the crate cannot meet it yet.
- Server crate `missing_docs`: document the public items; a reasoned allow is
  acceptable only where the crate cannot meet the lint yet.
  `fn_params_excessive_bools` and `wildcard_enum_match_arm`: fix the code or
  add a reasoned allow. The three lints are enabled by the crate-level
  attributes in `crates/flex-odbc-server/src/lib.rs`.
- No lint may be disabled silently. The gate runs clippy with `-D warnings`, so
  every `warn`-level lint is enforced.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -p flex-odbc-test-harness --test workspace_lints -- --test-threads=1
.\scripts\gate.ps1
```

All four must be green. The clippy command is the gate's command; `-D warnings`
turns every new `warn` lint into a failure. `cargo fmt --all -- --check` covers
the new test file and the source fallout.

## Test contract

`test-harness/tests/workspace_lints.rs` is the executable form of this spec. It
is a red config-assertion fixture: it fails on the current tree and passes once
the coder implements the manifest and `clippy.toml` changes. It adds no
dependencies and reads the repository files relative to `CARGO_MANIFEST_DIR`'s
parent.

The test normalizes CRLF to LF before parsing, strips comments outside
double-quoted strings, and parses TOML sections and `key = value` pairs rather
than matching raw text or comments. For `crates/flex-odbc-server/src/lib.rs` it
strips Rust comments and string literals and parses crate-level `#![warn(...)]`
attributes.

| Test | Assertion |
| --- | --- |
| `member_manifests_inherit_workspace_lints` | all six member manifests each have `[lints] workspace = true` |
| `root_manifest_declares_workspace_lints` | root `Cargo.toml` has the eleven clippy lints at `"warn"`, keeps `undocumented_unsafe_blocks = "deny"` and `unsafe_op_in_unsafe_fn = "deny"`, and does not place `let_underscore_must_use` or `let_underscore_future` in `[workspace.lints.rust]` |
| `clippy_toml_allows_test_panics` | root `clippy.toml` exists and sets `allow-unwrap-in-tests = true`, `allow-expect-in-tests = true`, and `allow-panic-in-tests = true` |
| `server_manifest_declares_workspace_and_server_lints` | `crates/flex-odbc-server/Cargo.toml` has `[lints] workspace = true` and no explicit `[lints.rust]`/`[lints.clippy]` tables; `crates/flex-odbc-server/src/lib.rs` declares `missing_docs`, `clippy::fn_params_excessive_bools`, and `clippy::wildcard_enum_match_arm` at `warn` level as crate-level attributes (one per line or combined in one `#![warn(...)]`; comments ignored) |
| `standalone_manifests_mirror_workspace_lints` | root `Cargo.toml` `[workspace.lints.rust]` and `[workspace.lints.clippy]` are non-empty; `fuzz/Cargo.toml`, `installer/custom-action/Cargo.toml`, and `tools/dm-proxy/Cargo.toml` each declare `[lints.rust]` and `[lints.clippy]` equal to the root tables by key and level (missing, extra, and mismatched entries are reported) |

The test does not assert the absence of `unreachable_pub` or `too_many_lines`;
later tasks add them.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Regression is frozen by
  `cargo test -p flex-odbc-test-harness --test workspace_lints -- --test-threads=1`
  plus the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `member_manifests_inherit_workspace_lints` | host-only tooling | red: six manifests have an empty `[lints]` table | **green** |
| `root_manifest_declares_workspace_lints` | host-only tooling | red: root `Cargo.toml` lacks the new clippy lints | **green** |
| `clippy_toml_allows_test_panics` | host-only tooling | red: `clippy.toml` is absent | **green** |
| `server_manifest_declares_workspace_and_server_lints` | host-only tooling | red: server manifest has an empty `[lints]` table and `src/lib.rs` lacks the three crate-level attributes | **green** |
| `standalone_manifests_mirror_workspace_lints` | host-only tooling | red: `fuzz`, `installer/custom-action`, and `tools/dm-proxy` have no `[lints.rust]`/`[lints.clippy]` tables | **green** |

W31's test is `standalone_manifests_mirror_workspace_lints`. It is host-only
tooling (`replay: none`, `portability: host`): red before the coder mirrors the
root lint tables into the three standalone manifests, green after.

## Conflicts / pending

- **Server crate `workspace = true` conflict (resolved).** The brief asks for
  `[lints] workspace = true` on all six manifests and for the three server
  lints in `crates/flex-odbc-server/Cargo.toml`. Cargo rejects combining
  `[lints] workspace = true` with local `[lints.rust]`/`[lints.clippy]` tables:

  ```text
  cannot override `workspace.lints` in `lints`, either remove the overrides or `lints.workspace = true` and manually specify the lints
  ```

  The architect confirmed the resolution: all six manifests, including
  `crates/flex-odbc-server/Cargo.toml`, use `[lints] workspace = true`; the
  three server lints are crate-level attributes in
  `crates/flex-odbc-server/src/lib.rs` (`#![warn(missing_docs)]`,
  `#![warn(clippy::fn_params_excessive_bools)]`,
  `#![warn(clippy::wildcard_enum_match_arm)]`), with a comment noting the Cargo
  restriction. This keeps the server crate opted into future workspace lints
  automatically. The test pins that form.
- **`let_underscore_*` lint table placement (resolved).** On the pinned
  toolchain (Rust 1.100.1), `let_underscore_must_use` and
  `let_underscore_future` are Clippy lints, not rustc lints. Placing them in
  `[workspace.lints.rust]` emits `renamed_and_removed_lints` deprecation
  warnings on every crate and does not enforce them (verified:
  `cargo clippy -p flex-odbc --lib -- -W clippy::let_underscore_must_use`
  fires 57 warnings; the rust-table placement fires none). The task goal's
  table placement is stale for this toolchain. The architect confirmed the
  resolution: both lints live in `[workspace.lints.clippy]` at `"warn"`, and
  the test asserts `[workspace.lints.rust]` does not contain them.
- No ODBC reference or capture conflict applies; this is a tooling contract.
