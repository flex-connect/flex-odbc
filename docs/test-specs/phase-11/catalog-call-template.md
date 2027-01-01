# Catalog call template (Phase 11, tooling)

Plan task: `11-catalog-call-template`. Findings: Grok 08 G8-14 (P1) and
G8-15 (P2).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/catalog_call_template.rs`; the coder implements the
`CatalogCall` trait and `run_catalog` runner, folds the ten catalog entry
points and `get_type_info` onto the template, folds the ten `*Filters::request`
methods, adds `StmtCtx::resolve`/`DbcCtx::resolve` and `finish()`, and replaces
the repeated FFI preamble ladders.

## Scope

In scope (behavior-neutral refactor; no logic, SQLSTATE, wire-protocol, or
baseline change):

1. **`CatalogCall` trait and `run_catalog` runner (G8-14).**
   - Add `trait CatalogCall` with:
     - `const NAME` (the request name used in diagnostics, e.g. `"get_tables"`);
     - `type Filters`;
     - `unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, SQLRETURN>`;
     - `fn body(...) -> request::Body`.
   - Add `run_catalog<C>(cx: StmtCtx, f: C::Filters) -> SQLRETURN` (generic over
     `C: CatalogCall`) that runs the shared catalog template: open-cursor gate,
     `begin_catalog_call`, `request_with_refresh` with the `CatalogCall::body`
     request, the success/error/unexpected-response/transport match, and
     `install_catalog_reply`/`handle_statement_operation`.
   - Keep the existing `SQLRETURN` return style; `11-odbc-error-model` converts
     the folded template once.

2. **Fold the ten catalog entry points and `get_type_info` (G8-14).**
   - Fold `tables`, `columns`, `primary_keys`, `statistics`, `special_columns`,
     `foreign_keys`, `procedures`, `table_privileges`, `column_privileges`, and
     `procedure_columns` onto `run_catalog`/`CatalogCall`: each resolves
     `StmtCtx`, reads its filters through `CatalogCall::read`, and calls
     `run_catalog`. The repeated per-function `request_with_refresh` /
     `install_catalog_reply` / `handle_request_failure` /
     `handle_statement_operation` match blocks are gone from the entry points.
   - Fold `get_type_info` (host-local, sends no request) onto the shared
     `StmtCtx::resolve`/`finish()` preamble and the open-cursor gate; it keeps
     its host-local catalog construction and sends no request.

3. **Fold the ten `*Filters::request` methods (G8-15).**
   - Remove the ten inherent `request` methods from `TableFilters`,
     `ColumnFilters`, `PrimaryKeyFilters`, `StatisticsFilters`,
     `SpecialColumnFilters`, `ProceduresFilters`, `ProcedureColumnFilters`,
     `TablePrivilegeFilters`, `ColumnPrivilegeFilters`, and
     `ForeignKeyFilters` in `sdk/src/odbc/handles/statement.rs`.
   - The request construction moves into the `CatalogCall::body` impls (or a
     shared helper they call); the filter structs themselves stay.

4. **`StmtCtx::resolve`, `DbcCtx::resolve`, and `finish()` (G8-14).**
   - Add `StmtCtx::resolve` and `DbcCtx::resolve` extractors returning
     `Result<_, SQLRETURN>` so the FFI entry points use `?` instead of the
     repeated `from_handle`/`get_stmt`/`get_dbc`/`is_connected`/`get_env`
     preamble ladders.
   - Add one `finish()` helper at the FFI edge.
   - Replace the repeated preamble ladders in `sdk/src/odbc/ffi/statement.rs`
     and `sdk/src/odbc/ffi/connection.rs` with the extractors and `finish()`.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. The existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle and
  must stay green; the catalog conformance tests must pass unchanged.
- No `11-odbc-error-model` conversion: keep the existing `SQLRETURN` return
  style.
- No change to `scripts/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `docs/archive/deferred.md`.
- No new dependencies (the test uses `std` only).

## Target layout

### 1. `CatalogCall` and `run_catalog`

- `trait CatalogCall` is defined under `sdk/src/odbc/ffi/` (in
  `ffi/common.rs`, `ffi/statement.rs`, or a new submodule under
  `sdk/src/odbc/ffi/`).
- The trait declares `const NAME`, `type Filters`,
  `unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, SQLRETURN>`,
  and `fn body(...) -> request::Body`.
- `OdbcText` and `RawArgs` are defined under `sdk/src/odbc/ffi/`.
- `run_catalog<C>` is a free function under `sdk/src/odbc/ffi/` generic over
  `C: CatalogCall`, taking `(StmtCtx, C::Filters)` and returning `SQLRETURN`;
  its body uses `C::NAME`/`C::body`.
- At least ten `impl CatalogCall for ...` blocks exist under
  `sdk/src/odbc/ffi/`, each defining `const NAME`, `type Filters`, `fn read`,
  and `fn body`.

### 2. Folded catalog entry points

- `tables`, `columns`, `primary_keys`, `statistics`, `special_columns`,
  `foreign_keys`, `procedures`, `table_privileges`, `column_privileges`, and
  `procedure_columns` exist under `sdk/src/odbc/ffi/` (in `ffi/statement.rs` or
  a new submodule under `sdk/src/odbc/ffi/`).
- Each is folded onto the template: its body references
  `run_catalog`/`CatalogCall`/`StmtCtx`, and does not keep the repeated
  `request_with_refresh`, `install_catalog_reply`, `handle_request_failure`, or
  `handle_statement_operation` blocks, nor the `from_handle`/`get_stmt`/
  `get_dbc`/`get_env`/`is_connected` preamble ladder.
- `get_type_info` exists under `sdk/src/odbc/ffi/`, uses `StmtCtx::resolve`
  and `finish()` (or `run_catalog`), keeps no preamble ladder, and sends no
  request (`request_with_refresh` absent).
- The ten wire request types (`GetTablesRequest`, `GetColumnsRequest`,
  `GetPrimaryKeysRequest`, `GetStatisticsRequest`, `GetSpecialColumnsRequest`,
  `GetForeignKeysRequest`, `GetProceduresRequest`, `GetTablePrivilegesRequest`,
  `GetColumnPrivilegesRequest`, `GetProcedureColumnsRequest`) are still built
  in non-test code under `sdk/src/odbc/ffi/`.

### 3. Folded `*Filters::request` methods

- `sdk/src/odbc/handles/statement.rs` non-test code has no `fn request`.
- The ten filter structs (`TableFilters`, `ColumnFilters`, `PrimaryKeyFilters`,
  `StatisticsFilters`, `SpecialColumnFilters`, `ProceduresFilters`,
  `ProcedureColumnFilters`, `TablePrivilegeFilters`, `ColumnPrivilegeFilters`,
  `ForeignKeyFilters`) still exist under `sdk/src/odbc/`, and none has an
  inherent `request` method.

### 4. `StmtCtx::resolve`, `DbcCtx::resolve`, and `finish()`

- `struct StmtCtx` and `struct DbcCtx` are defined under `sdk/src/odbc/ffi/`.
- `StmtCtx::resolve` and `DbcCtx::resolve` each take one handle parameter and
  return `Result<_, SQLRETURN>`.
- A `finish()` helper is defined under `sdk/src/odbc/ffi/` (free function or
  method).
- `sdk/src/odbc/ffi/statement.rs` calls `StmtCtx::resolve(...)?` and
  `finish()`, has no
  `handles::from_handle(statement_handle) else { return SQL_INVALID_HANDLE; }`
  ladder, and has at most one `handles::from_handle(statement_handle)` (the
  extractor itself if it lives there).
- `sdk/src/odbc/ffi/connection.rs` calls `DbcCtx::resolve(...)?` and
  `finish()`, has no
  `handles::from_handle(connection_handle) else { return SQL_INVALID_HANDLE; }`
  ladder, and has at most one `handles::from_handle(connection_handle)` (the
  extractor itself if it lives there).

Not pinned: the file holding `StmtCtx`, `DbcCtx`, `CatalogCall`, or
`run_catalog` beyond the allowed locations above; the `CatalogCall` impl type
names; the `body` parameter list; the `StmtCtx`/`DbcCtx` field names; the
`finish` signature (free function or method); the `OdbcText`/`RawArgs`
representation; and helper names beyond `CatalogCall`, `run_catalog`,
`StmtCtx::resolve`, `DbcCtx::resolve`, `finish`, `OdbcText`, `RawArgs`, and the
ten entry-point function names.

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green; the catalog conformance tests pass unchanged.
- No wire/proto change: the ten catalog request types are still built.
- No SQLSTATE change and no baseline change.
- `CatalogCall` has `const NAME`, `type Filters`, the `unsafe fn read<E: OdbcText>`
  signature, and `fn body(...) -> request::Body`; `run_catalog<C>` takes
  `(StmtCtx, C::Filters)` and returns `SQLRETURN`.
- The ten catalog entry points and `get_type_info` are folded onto the
  template; the repeated per-function request/response match blocks and
  preamble ladders are gone.
- The ten `*Filters::request` methods are gone; the filter structs remain.
- `StmtCtx::resolve` and `DbcCtx::resolve` return `Result<_, SQLRETURN>` and
  are called with `?`; `finish()` exists at the FFI edge; the repeated preamble
  ladders in `ffi/statement.rs` and `ffi/connection.rs` are replaced.
- Keep the existing `SQLRETURN` return style; `11-odbc-error-model` converts
  the folded template once.
- No new dependencies.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q -p flex-odbc-test-harness --test catalog_call_template -- --test-threads=1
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

`test-harness/tests/catalog_call_template.rs` is the executable form of this
spec. It is a red structural assertion fixture: it fails on the current tree and
passes once the coder implements the refactor. It adds no dependencies and
reads repository files relative to `CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments and string literals
(including raw strings) before scanning, and strips `#[cfg(test)]` items for
"non-test code" assertions. It tokenizes cleaned source for path, identifier,
function-signature, trait-item, and impl-block checks, so formatting and
whitespace do not matter.

| Test | Assertion |
| --- | --- |
| `catalog_call_trait_and_runner_shape` | `OdbcText` and `RawArgs` are defined under `sdk/src/odbc/ffi/`; `trait CatalogCall` declares `const NAME`, `type Filters`, `unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, SQLRETURN>`, and `fn body(...) -> request::Body`; `fn run_catalog<C>` is generic over `C: CatalogCall`, takes `(StmtCtx, C::Filters)`, returns `SQLRETURN`, and uses `C::` in its body |
| `catalog_entry_points_fold_onto_template` | The ten catalog entry points exist under `sdk/src/odbc/ffi/`, each references `run_catalog`/`CatalogCall`/`StmtCtx`, and none keeps the repeated `request_with_refresh`/`install_catalog_reply`/`handle_request_failure`/`handle_statement_operation` blocks or the `from_handle`/`get_stmt`/`get_dbc`/`get_env`/`is_connected` preamble ladder; `get_type_info` uses `StmtCtx` and `finish`/`run_catalog`, keeps no preamble ladder, and sends no request; at least ten `impl CatalogCall for ...` blocks exist, each defining `const NAME`, `type Filters`, `fn read`, and `fn body` |
| `filters_request_methods_folded` | The ten filter structs still exist under `sdk/src/odbc/`, and none has an inherent `request` method (the ten per-struct `fn request` methods are gone) |
| `ctx_resolve_and_finish_replace_preamble_ladders` | `StmtCtx` and `DbcCtx` exist under `sdk/src/odbc/ffi/`; `StmtCtx::resolve` and `DbcCtx::resolve` take one handle parameter and return `Result<_, SQLRETURN>`; a `finish()` helper exists under `sdk/src/odbc/ffi/`; `ffi/statement.rs` calls `StmtCtx::resolve(...)?` and `finish()`, has no `from_handle(statement_handle) else { return SQL_INVALID_HANDLE; }` ladder, and has at most one `handles::from_handle(statement_handle)`; `ffi/connection.rs` calls `DbcCtx::resolve(...)?` and `finish()`, has no `from_handle(connection_handle) else { return SQL_INVALID_HANDLE; }` ladder, and has at most one `handles::from_handle(connection_handle)` |
| `catalog_wire_request_types_unchanged` | The ten catalog request types (`GetTablesRequest` through `GetProcedureColumnsRequest`) are still referenced in non-test code under `sdk/src/odbc/ffi/` |

The test does not pin the file holding `StmtCtx`, `DbcCtx`, `CatalogCall`, or
`run_catalog` beyond `ffi/common.rs`, `ffi/statement.rs`, or a new submodule
under `sdk/src/odbc/ffi/`; the `CatalogCall` impl type names; the `body`
parameter list; the `StmtCtx`/`DbcCtx` field names; the `finish` signature; the
`OdbcText`/`RawArgs` representation; or helper names beyond the listed ones.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance, and
  golden suites in the acceptance commands, which must stay green; the catalog
  conformance tests pass unchanged.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `catalog_call_trait_and_runner_shape` | host-only tooling | red: `OdbcText`, `RawArgs`, `CatalogCall`, and `run_catalog` are undefined | **green** |
| `catalog_entry_points_fold_onto_template` | host-only tooling | red: the ten entry points and `get_type_info` keep the repeated request/response match blocks and preamble ladders; no `CatalogCall` impls exist | **green** |
| `filters_request_methods_folded` | host-only tooling | red: `handles/statement.rs` defines ten `fn request` methods on the filter structs | **green** |
| `ctx_resolve_and_finish_replace_preamble_ladders` | host-only tooling | red: `StmtCtx`/`DbcCtx`/`finish` are undefined; `ffi/statement.rs` has 38 and `ffi/connection.rs` has 11 `from_handle(...) else { return SQL_INVALID_HANDLE; }` ladders | **green** |
| `catalog_wire_request_types_unchanged` | host-only tooling | red: the ten request types are built in the `*Filters::request` methods in `handles/statement.rs`, not in `ffi/`; the test fails until the folded `CatalogCall::body` impls exist | **green** |

## Conflicts / pending

- **Combined findings.** The agreed-findings list G8-14 (P1) and G8-15 (P2) are
  combined into `11-catalog-call-template`; this spec and test cover both.
- **`get_type_info` is host-local.** It sends no request, so it folds onto the
  shared `StmtCtx::resolve`/`finish()` preamble and open-cursor gate rather
  than `run_catalog`; the test accepts `finish` or `run_catalog` in its body.
- **Location and names not pinned.** `StmtCtx`, `DbcCtx`, `CatalogCall`, and
  `run_catalog` may live in `ffi/common.rs`, `ffi/statement.rs`, or a new
  submodule under `sdk/src/odbc/ffi/`. The `CatalogCall` impl type names, the
  `body` parameter list, the `StmtCtx`/`DbcCtx` field names, the `finish`
  signature, and the `OdbcText`/`RawArgs` representation are not pinned.
- **`11-odbc-error-model` follow-up.** This task keeps the existing `SQLRETURN`
  return style; the error-model task converts the folded template once.
- **No ODBC reference or capture conflict applies.** This is a tooling
  contract; the existing catalog conformance tests are the behavior oracle.
