# Proto-boundary visibility for cursor and result metadata (Phase 0, tooling)

Plan task: `refactor-f34-proto-boundary`. Finding: accepted encapsulation
finding F34 (low) in `docs/audits/architecture/agreed-findings.md` (`:509-527`,
"F34 — low — public cursor and result fields expose proto types").

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
visibility refactor with no ODBC behavior, SQLSTATE, or wire-protocol change.
There is no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, and no
`docs/archive/deferred/open.md` change (F34 is not a DEF entry; closes is empty). No
`docs/tracking` change. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `proto/`, `samples/`, `scripts/`, or
`docs/archive/deferred/open.md` changes. The tester changes only this spec and
`test-harness/tests/proto_boundary.rs`; the coder implements the visibility
refactor and unit tests in `sdk/src/odbc/result_set.rs`,
`sdk/src/odbc/type_info.rs`, `sdk/src/odbc/ffi/statement/catalog.rs`,
`sdk/src/odbc/ffi/statement/fetch.rs`, `sdk/src/odbc/ffi/statement/mod.rs`, and
`sdk/src/odbc/handles/statement.rs`, and updates the F34 status in
`docs/audits/architecture/agreed-findings.md` only.

## Base state (re-verified at `origin/main` `a43cac88`)

- `sdk/src/odbc/result_set.rs:408-410` `Cursor { page: Page, ... }` — `page` is
  **already private** at base. The finding's first evidence (`pub page`) is
  stale; the test pins `Cursor.page` as a green regression assertion, not a red
  assertion.
- `sdk/src/odbc/result_set.rs:1002-1031` `ResultSet { pub result: ResultMeta, ... }`
  — `result` is public. `ResultSet`'s other public fields (`cursor`,
  `cursor_type`, `bookmark_mode`, `fetch_mode`, `host_local`, `catalog`,
  `catalog_map`) are host types and stay public.
- `sdk/src/odbc/type_info.rs:41-44` `TypeInfo { pub result: ResultMeta, pub page: Page }`
  — both public.
- Callers that reach into these fields:
  - `sdk/src/odbc/ffi/statement/catalog.rs:69,86,93,94` (`TypeInfo`);
  - `sdk/src/odbc/ffi/statement/fetch.rs:1683,2450,2810` (`ResultSet`);
  - `sdk/src/odbc/ffi/statement/mod.rs:366` (`ResultSet`);
  - `sdk/src/odbc/handles/statement.rs:2166` (`ResultSet`).
- Tests inside `result_set.rs` and `type_info.rs` are child modules and may keep
  accessing private fields.

## Scope

In scope (behavior-preserving visibility refactor; no wire, server, or ODBC
behavior change):

1. **Private proto fields.** Make `ResultSet.result` private and
   `TypeInfo.result`/`TypeInfo.page` private. `Cursor.page` stays private. No
   `pub` proto-typed fields remain on `Cursor`, `ResultSet`, or `TypeInfo`;
   `TypeInfo` has no public fields. No `pub`/`pub(crate)`/`pub(super)`/
   `pub(in ...)` visibility on those fields.
2. **Intent methods.** Add:
   - `ResultSet::columns(&self) -> Vec<domain::Column>` — host domain columns
     (replaces the direct `result.columns` conversion in
     `handles/statement.rs` and `ffi/statement/mod.rs`);
   - `ResultSet::column_names(&self) -> impl Iterator<Item = &str>` — column
     names in order (for `map_catalog_page`);
   - `ResultSet::column_type_code(&self, index: usize) -> Option<i32>` — SQL
     type code of the 0-based column (for `fetch.rs:2810`);
   - `TypeInfo::columns(&self) -> Vec<domain::Column>` — host domain columns;
   - `TypeInfo::is_empty(&self) -> bool` — true when
     `page.rows.is_empty() && !page.has_more` (the catalog row-count rule in
     `catalog.rs:69`);
   - `TypeInfo::into_result_set(self, limit: usize, cursor_type: CursorType) -> Result<ResultSet, PageError>`
     — builds the `ResultSet` via `ResultSet::from_page`.
3. **Callers route through the intent methods.** `catalog.rs` calls
   `catalog.is_empty()`, `catalog.columns()`, and `catalog.into_result_set(...)`;
   `fetch.rs` calls `result_set.column_names()` and
   `result_set.column_type_code(...)`; `mod.rs` and `handles/statement.rs` call
   `result_set.columns()`. None of the caller files accesses `catalog.result`,
   `catalog.page`, `result_set.result`, or `result_set.cursor.page` directly.
   `map_catalog_page` (`ffi/statement/mod.rs:98`) may change to take column
   names instead of `&[Column]` so `fetch.rs` can pass
   `result_set.column_names()`; that is expected. Its exact signature is not
   pinned beyond the caller calls.
4. **Docs.** The coder updates the F34 status in
   `docs/audits/architecture/agreed-findings.md` only: the `- Status: open (low).` line
   in the F34 section and the `| Minor 4 | F34 | low | ... | open |` row in the
   Grok-only table (`:1695`), following the F33 status-update pattern
   (`fixed` plus the task reference).

Out of scope:

- No behavior, SQLSTATE, wire-protocol, baseline, test-data, or conformance
  change. Same cursor, result, and type-info behavior.
- No new dependency and no `Cargo.toml`/`Cargo.lock` change.
- No change to `sdk/src/odbc/domain.rs`, `sdk/src/odbc/descriptor/`, or any
  other file outside the listed coder files.
- No change to `docs/tracking` or `docs/archive/deferred/open.md` (no DEF entries; the
  runner/operator closes the tracking item separately).
- No `.claude/` writes.

## Target contract

- **Private fields.** `ResultSet.result`, `TypeInfo.result`, and `TypeInfo.page`
  are declared without any visibility modifier. `Cursor.page` stays private.
  No public fields remain on `TypeInfo`; no proto-typed public field remains on
  `Cursor` or `ResultSet`.
- **`ResultSet::columns`.** Returns the host `domain::Column` values converted
  from the result metadata, in column order. Equivalent to cloning
  `result.columns` and mapping `Into::into`.
- **`ResultSet::column_names`.** Yields each column's `name` in order, as
  `&str`. Equivalent to iterating `result.columns` and reading `.name`.
- **`ResultSet::column_type_code`.** Returns `Some(column.type_code)` for a
  0-based index within the result columns and `None` when `index` is out of
  range (including `index == columns.len()`). Equivalent to
  `result.columns.get(index).map(|column| column.type_code)`.
- **`TypeInfo::columns`.** Returns the host `domain::Column` values for the 19
  catalog columns, in reference order. Equivalent to converting
  `result.columns`.
- **`TypeInfo::is_empty`.** Returns `page.rows.is_empty() && !page.has_more`.
  `SQL_ALL_TYPES` and a supported single type are non-empty; a valid supported
  type outside the basic table (for example `SQL_FLOAT`, 6) is empty.
- **`TypeInfo::into_result_set`.** Consumes the `TypeInfo` and returns
  `ResultSet::from_page(result, page, limit, cursor_type)`. On success the
  result set has the same column count, column type codes, and snapshotted
  `cursor_type`; a malformed page returns the same `PageError` as
  `ResultSet::from_page`.
- **No behavior change otherwise.** All existing fetch, catalog, type-info, and
  result-set behavior and tests stay green.

## Required coder unit tests

The coder writes unit tests in the `mod tests` blocks of
`sdk/src/odbc/result_set.rs` and `sdk/src/odbc/type_info.rs` covering:

- **`ResultSet::columns`** returns the host domain columns in order (name and
  type code at least) matching the proto columns supplied to the result set.
- **`ResultSet::column_names`** yields the names in order and the same count as
  the result columns.
- **`ResultSet::column_type_code`** returns the code for each valid 0-based
  index and `None` for out-of-range indices (at and past `columns.len()`).
- **`TypeInfo::columns`** returns the 19 host domain catalog columns in
  reference order (for example the `TYPE_NAME`/`DATA_TYPE` names and codes).
- **`TypeInfo::is_empty`** is false for `SQL_ALL_TYPES` (non-empty) and for a
  supported single type, and true for a valid ODBC SQL type the driver does not
  support (for example `SQL_FLOAT`, 6, or the existing empty-result types
  `[2, 6, 101, 144, -80, -92]`).
- **`TypeInfo::into_result_set`** builds a `ResultSet` with the same columns and
  the requested `CursorType` for both `CursorType::ForwardOnly` and
  `CursorType::Static` (and respects the `limit` argument, for example a
  one-row limit over `SQL_ALL_TYPES`), using `get_type_info(SQL_ALL_TYPES)`.
- **Existing unit tests stay green.** `result_set::tests` and `type_info::tests`
  remain green without edits; the existing in-module tests may keep accessing
  private fields because they are child modules.

The structural test in `test-harness/tests/proto_boundary.rs` is the red
fixture; the coder's tests are the behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib result_set::tests -- --test-threads=1
cargo test -q -p flex-odbc --lib type_info::tests -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test proto_boundary -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/proto_boundary.rs` is the executable form of this spec. It
is a red structural assertion fixture: it compiles on the current tree, reads
`sdk/src/odbc/result_set.rs`, `sdk/src/odbc/type_info.rs`, and the four caller
files relative to `CARGO_MANIFEST_DIR`'s parent, normalizes CRLF to LF, strips
Rust comments and string-literal contents, tokenizes the source, and ignores
inline `mod tests` blocks. It does not reference private fields at compile
time. It does not pin formatting, helper names, or the exact
`map_catalog_page` signature; for method signatures it checks only `pub fn`
existence, `self`, an explicit return type, and the named parameter/return
types (`Vec`/`Column`, `Iterator`/`str`, `usize`/`Option`/`i32`, `bool`,
`usize`/`CursorType`/`Result`/`PageError`).

| Test | Assertion | Base |
| --- | --- | --- |
| `cursor_page_stays_private` | `Cursor.page` is declared without visibility modifiers and `Cursor` has no proto-typed public field | green (regression pin; finding evidence is stale) |
| `result_set_result_is_private` | `ResultSet.result` is declared without visibility modifiers and `ResultSet` has no proto-typed public field | red: `pub result: ResultMeta` |
| `type_info_has_no_public_fields` | `TypeInfo.result` and `TypeInfo.page` are declared without visibility modifiers and `TypeInfo` has no public field | red: both fields are `pub` |
| `result_set_intent_methods_are_public` | `impl ResultSet` defines `pub fn columns`, `pub fn column_names`, and `pub fn column_type_code` with the contract types | red: none exist |
| `type_info_intent_methods_are_public` | `impl TypeInfo` defines `pub fn columns`, `pub fn is_empty`, and `pub fn into_result_set` with the contract types | red: none exist |
| `callers_use_intent_methods` | The four caller files have no `catalog.result`, `catalog.page`, `result_set.result`, or `result_set.cursor.page` access, and call `catalog.is_empty()`, `catalog.columns()`, `catalog.into_result_set(...)` (catalog.rs), `result_set.column_names()` and `result_set.column_type_code(...)` (fetch.rs), and `result_set.columns()` (mod.rs, handles/statement.rs) | red: catalog.rs uses `catalog.page`/`catalog.result`; fetch.rs, mod.rs, handles/statement.rs use `result_set.result`; none call the intent methods |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by `result_set::tests`, `type_info::tests`,
  and the full suite in the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `cursor_page_stays_private` | host-only tooling | green (regression pin) | **green** |
| `result_set_result_is_private` | host-only tooling | red: `ResultSet.result` is `pub` | **green** |
| `type_info_has_no_public_fields` | host-only tooling | red: `TypeInfo.result`/`page` are `pub` | **green** |
| `result_set_intent_methods_are_public` | host-only tooling | red: methods absent | **green** |
| `type_info_intent_methods_are_public` | host-only tooling | red: methods absent | **green** |
| `callers_use_intent_methods` | host-only tooling | red: direct field access and no intent calls | **green** |

## Conflicts / pending

- None. The F34 fix is a behavior-preserving visibility refactor with no
  reference conflict and no capture dependency.
- The finding's evidence for `Cursor.page` (`result_set.rs:407-409`) is stale:
  the field is already private at `a43cac88`. No code change is needed for
  `Cursor`; the test pins it against regression.
- `TypeInfo`'s in-module tests and `result_set.rs`'s in-module tests access
  private fields as child modules; they need no edits. If a coder moves a test
  out of its module it must switch to the intent methods.
