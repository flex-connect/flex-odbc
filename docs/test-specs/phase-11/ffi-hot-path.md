# FFI hot path (Phase 11, tooling)

Plan task: `11-ffi-hot-path`. Findings: Grok 08 G8-25 (A5) and G8-24 (A4).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/ffi_hot_path.rs`; the coder implements the cursor
ownership move, the long-function extraction, the `FetchPlan`/`BindTarget`
structs, and the `too_many_lines` lint and ratchet.

## Scope

In scope (behavior-neutral refactor; no logic, SQLSTATE, wire-protocol, or
baseline change):

1. **Cursor ownership (G8-25, A5).**
   - Move the cursor rules (absolute position, `MAX_ROWS` clamp, page
     continuation) out of `ffi/statement.rs` `fetch_static`,
     `fetch_forward_only`, and `set_pos` into
     `result_set::Cursor::{next_rowset, needs_page, absorb}`.
   - The FFI copies a `RowsetStep` into bound buffers.
   - `Statement::cursor_row_count` in `sdk/src/odbc/handles/statement.rs` must
     stop reaching into `result_set.cursor.last_result_row`; it uses a `Cursor`
     method instead.
   - `ffi/statement.rs` must not access `cursor.last_result_row` directly.

2. **Long-function extraction (G8-24, A4).**
   - Extract named steps from `set_pos`, `fetch_static`, `fetch_forward_only`,
     `SQLBindParameter`, `get_desc_field`, `write_bound_row`, `get_data`,
     `connect_forwarded_with_deadline`, and `acquire_oauth2` so each is at or
     under the 120-line threshold.
   - Replace argument lists with structs `FetchPlan` and `BindTarget`.
   - Reduce the `#[allow(clippy::too_many_arguments)]` count in `sdk/src` and
     `ffi/statement.rs`.

3. **Lint and ratchet.**
   - Add `too_many_lines = "warn"` to `[workspace.lints.clippy]` in the root
     `Cargo.toml`.
   - Add `too-many-lines-threshold = 120` to the root `clippy.toml`.
   - Add a ratchet for the remaining long functions: every non-test function
     over 120 clippy-equivalent lines in `sdk/src` carries
     `#[allow(clippy::too_many_lines)]` on the function itself, the total
     non-test allow count in `sdk/src` is at most 14, no crate-level
     `#![allow(clippy::too_many_lines)]` is added in `sdk/src`, and the nine
     named functions do not carry the allow.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. The existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle and
  must stay green.
- No change to `scripts/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `docs/archive/deferred.md`.
- No new dependencies (the test uses `std` only).
- No extraction of `set_with_all_cursor_capabilities` (stale goal item; see
  Conflicts / pending).

## Measured current tree

The goal's line counts are raw spans from an older tree. The test uses the
clippy-equivalent count (non-blank, non-comment lines strictly between the
function body's opening and closing braces, including `#[cfg(test)]` statements
inside a non-test function), which is what `clippy::too_many_lines` counts.

| Named function | File | Clippy lines | Raw span |
| --- | --- | ---: | --- |
| `set_pos` | `sdk/src/odbc/ffi/statement.rs` | 322 | 2749-3121 (373) |
| `fetch_static` | `sdk/src/odbc/ffi/statement.rs` | 305 | 3723-4074 (352) |
| `fetch_forward_only` | `sdk/src/odbc/ffi/statement.rs` | 225 | 3179-3471 (293) |
| `SQLBindParameter` | `sdk/src/odbc/ffi/statement.rs` | 144 | 1895-2096 (202) |
| `get_desc_field` | `sdk/src/odbc/ffi/statement.rs` | 171 | 7043-7253 (211) |
| `write_bound_row` | `sdk/src/odbc/result_set.rs` | 231 | 1190-1472 (283) |
| `get_data` | `sdk/src/odbc/result_set.rs` | 205 | 756-1019 (264) |
| `connect_forwarded_with_deadline` | `sdk/src/odbc/connect.rs` | 244 | 316-598 (283) |
| `acquire_oauth2` | `sdk/src/odbc/auth/oauth_flow.rs` | 197 | 174-399 (226) |
| `set_with_all_cursor_capabilities` | absent | — | — |

`acquire_oauth2` also has a 14-line wrapper in `sdk/src/odbc/connect.rs`; the
long definition is in `auth/oauth_flow.rs`. `set_with_all_cursor_capabilities`
no longer exists: `11-domain-types` replaced the telescoping setters with
`StatementAttributes::set(attr, value, caps: CursorCapabilities, cursor)` in
`sdk/src/odbc/attributes.rs` (186 clippy lines, raw 485-700).

`#[allow(clippy::too_many_arguments)]` in non-test code: 14 in `sdk/src` (16
including two in `#[cfg(test)]` code) and 9 in `ffi/statement.rs`. The goal's
14 and 9 match the non-test counts.

Non-test functions over 120 clippy lines in `sdk/src` today: 23. Removing the
nine named functions leaves 14, which is the ratchet bound:

| Remaining long function | File | Clippy lines |
| --- | --- | ---: |
| `validate_property` | `sdk/src/connstr.rs` | 164 |
| `StatementAttributes::set` | `sdk/src/odbc/attributes.rs` | 186 |
| `RefreshRequest::run` | `sdk/src/odbc/auth/oauth_flow.rs` | 159 |
| `read_input` | `sdk/src/odbc/convert/parameter/mod.rs` | 125 |
| `write_output_parameters` | `sdk/src/odbc/convert/parameter/mod.rs` | 133 |
| `SQLGetDiagField` | `sdk/src/odbc/ffi/diagnostics.rs` | 123 |
| `fetch_rowset` | `sdk/src/odbc/ffi/statement.rs` | 151 |
| `get_desc_rec` | `sdk/src/odbc/ffi/statement.rs` | 137 |
| `resolve_orientation` | `sdk/src/odbc/result_set.rs` | 125 |
| `plan_connect` | `sdk/src/odbc/setup_glue.rs` | 126 |
| `https_request` | `sdk/src/platform/winhttp.rs` | 126 |
| `Dialog::run` | `sdk/src/setup_engine/dialog.rs` | 121 |
| `Engine::run_inner` | `sdk/src/setup_engine/engine.rs` | 180 |
| `Provider::invoke` | `sdk/src/setup_engine/provider.rs` | 145 |

## Target layout

### 1. Cursor ownership

- `result_set::Cursor` has inherent methods `next_rowset`, `needs_page`, and
  `absorb`.
- A `RowsetStep` type (struct or enum) is defined under `sdk/src`.
- `sdk/src/odbc/ffi/statement.rs` non-test code calls each of
  `Cursor::next_rowset`, `Cursor::needs_page`, and `Cursor::absorb`, and
  references `RowsetStep`.
- `sdk/src/odbc/ffi/statement.rs` non-test code has no direct
  `cursor.last_result_row` field access (a method call named
  `last_result_row()` is allowed).
- `Statement::cursor_row_count` in `sdk/src/odbc/handles/statement.rs` has no
  direct `cursor.last_result_row` field access and calls a `Cursor` method.

### 2. Long-function extraction

- Each of the nine named functions exists under `sdk/src` and is at or under
  120 clippy-equivalent lines. Every definition named `acquire_oauth2` is
  checked.
- `struct FetchPlan` and `struct BindTarget` are defined under `sdk/src`, and
  each is used in a function signature (parameter or return type) in non-test
  code.
- The non-test `#[allow(clippy::too_many_arguments)]` count in `sdk/src` is
  below 14, and in `ffi/statement.rs` is below 9.

### 3. Lint and ratchet

- Root `Cargo.toml` `[workspace.lints.clippy]` has `too_many_lines = "warn"`;
  `[workspace.lints.rust]` does not contain `too_many_lines`.
- Root `clippy.toml` has top-level `too-many-lines-threshold = 120`.
- No crate-level `#![allow(clippy::too_many_lines)]` in `sdk/src` non-test code.
- Every non-test function over 120 clippy-equivalent lines in `sdk/src` carries
  `#[allow(clippy::too_many_lines)]` on the function itself.
- The total non-test `#[allow(clippy::too_many_lines)]` count in `sdk/src` is at
  most 14.
- The nine named functions do not carry `#[allow(clippy::too_many_lines)]`.

Not pinned: the helper names extracted from the long functions; the field names
of `FetchPlan` and `BindTarget`; file locations beyond the named ones (the test
searches all of `sdk/src` for the named functions, `RowsetStep`, `FetchPlan`,
`BindTarget`, and `impl Cursor`); whether `RowsetStep` is a struct or enum; the
exact `Cursor` method `cursor_row_count` calls; the exact allow count below the
bound; and whether `StatementAttributes::set` is extracted.

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- The existing fetch, set-position, static-cursor, row-count, bind-parameter,
  descriptor, and `SQLGetData` tests pass unchanged.
- No new dependencies.
- Cursor rules live in `result_set::Cursor`; the FFI copies a `RowsetStep` into
  bound buffers and does not reach into `cursor.last_result_row`.
- The nine named functions are at or under 120 clippy-equivalent lines;
  `FetchPlan` and `BindTarget` replace argument lists; the
  `too_many_arguments` allow count drops.
- `too_many_lines` is a workspace clippy warning at threshold 120; the
  `sdk/src` non-test ratchet is at most 14 per-function allows and no
  unallowed long function.
- Performance: no phase's p95 regresses beyond the shared default 200% p95
  tolerance (ADR 0016 §4, with per-phase override). The architect captured the
  before report at
  `.local/perf/ffi-hot-path-before.json` (26 phases, 30 iterations, 5 warmup,
  debug profile, machine-tagged). The coder runs the after benchmark and
  compares; the architect records the before/after result.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q -p flex-odbc-test-harness --test ffi_hot_path -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo run -q -p flex-odbc-test-harness -- --library --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"
.\scripts\gate.ps1
.\scripts\perf.ps1 -Out .local\perf\ffi-hot-path-after.json -Compare .local\perf\ffi-hot-path-before.json -Enforce -RequireMatch
```

All must be green. `gate.ps1` skips `flex-odbc-perf`, so the perf script line is
explicit. `scripts/perf.ps1` is report-only by default; `-Enforce` exits 3 on a
p95 regression beyond the baseline tolerance and `-RequireMatch` exits 4 on a
machine-tag mismatch. The before report is local and gitignored (`.local/`).
The existing unit, ABI, SDK conformance, and golden suites in these commands
are the behavior oracle.

## Test contract

`test-harness/tests/ffi_hot_path.rs` is the executable form of this spec. It is
a red structural assertion fixture: it fails on the current tree and passes
once the coder implements the three items. It adds no dependencies and reads
repository files relative to `CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments while preserving string
literals, and strips `#[cfg(test)]` items for "non-test code" assertions. For
line counting it scans the comment-stripped source and skips functions whose
`fn` token is inside a removed `#[cfg(test)]` item, so a non-test function's
count includes any `#[cfg(test)]` statements inside it, matching clippy. It
tokenizes cleaned source for method, field-access, type, signature, and
attribute checks, so formatting and whitespace do not matter.

| Test | Assertion |
| --- | --- |
| `cursor_owns_rowset_rules` | `result_set::Cursor` defines `next_rowset`, `needs_page`, and `absorb`; `RowsetStep` is defined (struct or enum) under `sdk/src`; `ffi/statement.rs` non-test code calls each of the three `Cursor` methods, references `RowsetStep`, and has no direct `cursor.last_result_row` field access; `Statement::cursor_row_count` has no direct `cursor.last_result_row` field access and calls a `Cursor` method |
| `long_functions_are_extracted` | each of the nine named functions exists under `sdk/src` and is at or under 120 clippy-equivalent lines; `struct FetchPlan` and `struct BindTarget` exist under `sdk/src` and each is used in a function signature; non-test `#[allow(clippy::too_many_arguments)]` count in `sdk/src` is below 14 and in `ffi/statement.rs` is below 9 |
| `lint_config_and_ratchet` | root `Cargo.toml` `[workspace.lints.clippy]` has `too_many_lines = "warn"` and `[workspace.lints.rust]` does not; root `clippy.toml` has `too-many-lines-threshold = 120`; no crate-level `#![allow(clippy::too_many_lines)]` in `sdk/src` non-test code; every non-test function over 120 clippy-equivalent lines in `sdk/src` has `#[allow(clippy::too_many_lines)]` on the function; the non-test allow count in `sdk/src` is at most 14; the nine named functions do not carry the allow |

The test does not pin the helper names, the `FetchPlan`/`BindTarget` field
names, file locations beyond the named ones, whether `RowsetStep` is a struct
or enum, the exact `Cursor` method `cursor_row_count` calls, the exact allow
count below the bound, or whether `StatementAttributes::set` is extracted.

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
| `cursor_owns_rowset_rules` | host-only tooling | red: `Cursor` lacks `next_rowset`/`needs_page`/`absorb`; `RowsetStep` is undefined; `ffi/statement.rs` does not call the methods or use `RowsetStep` and accesses `cursor.last_result_row`; `cursor_row_count` accesses `cursor.last_result_row` | **green** |
| `long_functions_are_extracted` | host-only tooling | red: the nine named functions are 144-322 clippy lines; `FetchPlan` and `BindTarget` are undefined; `too_many_arguments` allows are 14 in `sdk/src` and 9 in `ffi/statement.rs` | **green** |
| `lint_config_and_ratchet` | host-only tooling | red: `too_many_lines` and `too-many-lines-threshold` are absent; 23 non-test functions over 120 lines in `sdk/src` lack the allow | **green** |

## Conflicts / pending

- **Stale goal item: `set_with_all_cursor_capabilities`.** The goal lists it as
  a 218-line function to extract. It no longer exists: `11-domain-types`
  replaced the telescoping setters with
  `StatementAttributes::set(attr, value, caps: CursorCapabilities, cursor)` in
  `sdk/src/odbc/attributes.rs`. The test does not assert its extraction.
  `StatementAttributes::set` is 186 clippy lines and is one of the 14 remaining
  long functions; it may carry an allow.
- **`acquire_oauth2` location.** The goal places it in `connect.rs`; the long
  definition is in `sdk/src/odbc/auth/oauth_flow.rs` (197 clippy lines), and
  `sdk/src/odbc/connect.rs` has a 14-line wrapper of the same name. The test
  checks every definition named `acquire_oauth2` is at or under 120 lines.
- **Goal line counts differ from the current tree.** The goal cites raw line
  counts from an older tree (for example `set_pos` 379, `fetch_static` 352,
  `fetch_forward_only` 291, `SQLBindParameter` 211, `get_desc_field` 195,
  `write_bound_row` 312, `get_data` 257, `connect_forwarded_with_deadline` 298,
  `acquire_oauth2` 247). The measured clippy-equivalent counts are in the table
  above; the test uses those against the 120 threshold.
- **`too_many_arguments` counts.** The goal's 14 in `sdk/src` and 9 in
  `ffi/statement.rs` match the non-test counts (16 in `sdk/src` including two
  in `#[cfg(test)]` code). `SQLBindParameter` is an exported C ABI entrypoint
  with 10 parameters; its allow cannot be removed without changing the ABI.
  The test asserts the total count drops, not that every allow is gone.
- **Workspace-wide `too_many_lines`.** The gate runs
  `cargo clippy --workspace --all-targets -- -D warnings`, so the lint also
  applies to other crates and test targets. The ratchet test pins the host
  library (`sdk/src`) non-test inventory; the coder must also make the rest of
  the workspace gate green (for example per-function allows or crate-level
  allows in test crates). The test does not pin the other crates' ratchet
  mechanism.
- No ODBC reference or capture conflict applies; this is a tooling contract.
