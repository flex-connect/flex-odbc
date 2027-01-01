# Statement state (Phase 11, tooling)

Plan task: `11-stmt-state`. Findings: Grok 08 S1 (design debt) follow-up from
the 2026-12-18 OOB discussion.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes this spec,
`test-harness/tests/stmt_state.rs`, and
`test-harness/tests/handle_encapsulation.rs`; the coder implements the
`StmtState` sum type, replaces the ad-hoc statement flags, and updates the
`Statement` unit tests and call sites that use the old accessors.

## Fixture revision

The earlier `11-handle-encapsulation` fixture in
`test-harness/tests/handle_encapsulation.rs` carried two assertions that this
spec supersedes:

- It required `Statement::with_cursor` to exist. This spec requires the old
  closure-based `with_cursor` accessor to be gone, so the requirement is
  removed; `ensure_no_open_cursor` remains required.
- It asserted that `StmtState` was absent from `sdk/src/odbc/`. This spec
  requires `enum StmtState` under `sdk/src`, so the absence assertion is
  removed.

No new red assertion is added to `handle_encapsulation.rs`; the `StmtState`
contract is covered by `test-harness/tests/stmt_state.rs`.

## Scope

In scope (behavior-neutral refactor; no logic, SQLSTATE, wire-protocol, or
baseline change):

1. **One `StmtState` sum type mirroring ODBC Appendix B.**
   - Replace the ad-hoc statement flags (prepared/executed/row_count/cursor/
     need-data overlay) with one `Mutex<StmtState>` sum type:
     - `Allocated` (S1);
     - `Prepared { query, columns }` (S2/S3);
     - `Executed { origin: Direct | Prepared | Catalog, row_count: Known |
       ZeroRowSearchedDml, cursor: Option<ResultSet> }` (S4/S5);
     - `NeedData { prior: Box<StmtState>, dae }` (S8/S9/S10).
   - S6/S7 live in `Cursor`, S11/S12 in the cancel registry, and S0 is the
     absence of a handle.
   - The state lock is never held across I/O: take the `ResultSet` out, do
     I/O, put it back.

2. **`Statement` holds one state mutex.**
   - `Statement` holds one `Mutex<StmtState>` and no longer has the ad-hoc
     state fields: `result: Mutex<Option<ResultSet>>`, `executed: AtomicBool`,
     `row_count: AtomicIsize`, `zero_row_searched_dml: AtomicBool`,
     `prepared: AtomicBool`, `prepared_query: Mutex<Option<String>>`,
     `direct_executed_query: Mutex<Option<String>>`,
     `prepared_columns: Mutex<Vec<Column>>`, and
     `data_at_execution: Mutex<Option<DataAtExecutionState>>`.

3. **No state lock across I/O.**
   - The old closure-based `lock_result`/`with_cursor` accessors are gone.
   - `sdk/src/odbc/ffi/statement.rs` uses take/restore accessors around I/O:
     it takes the `ResultSet` out, does the sidecar round trip, and puts it
     back.
   - No state-lock guard is live across an IPC call, and no closure-based
     state accessor contains an IPC call in its closure.

4. **Behavior-preserving refactor.**
   - Every existing SQLSTATE and test stays unchanged. The existing unit, ABI,
     SDK conformance, and golden suites are the behavior oracle and must stay
     green.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. The existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle and
  must stay green.
- The divergences found in the OOB discussion are fixed in the follow-up
  `11-stmt-state-conformance`, not here: need-data gate coverage,
  `SQLFreeStmt(SQL_DROP)`/`SQLDisconnect` in need-data, `SQLParamData` twice,
  `SQLCancel` in need-data, `SQLMoreResults` `NO_DATA`, `SQL_DIAG_ROW_COUNT`,
  `release_cursor` fatal failure, `SQLFetch` `fetch_mode` ordering,
  `SQLParamData` take-before-validate, `SQLGetStmtAttr(ROW_NUMBER)` S7,
  catalog/`SQLDescribeParam` timeout, `SQLGetTypeInfo` duplication,
  `SQLGetDiagField` header `rec_number`, and `SQLSetPos` `SQL_POSITION`
  `RowsetPosition`.
- No change to `scripts/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `docs/archive/deferred.md`.
- No new dependencies (the test uses `std` only).

## Target layout

### 1. `StmtState`

- `enum StmtState` is defined under `sdk/src` with variants `Allocated`,
  `Prepared`, `Executed`, and `NeedData`.
- `Allocated` is a unit variant.
- `Prepared` is a named-field variant carrying `query` and `columns`.
- `Executed` is a named-field variant carrying `origin`, `row_count`, and
  `cursor`:
  - `cursor` has type `Option<ResultSet>`;
  - `origin`'s type is an enum with variants `Direct`, `Prepared`, and
    `Catalog`;
  - `row_count`'s type is an enum with variants `Known` and
    `ZeroRowSearchedDml`.
- `NeedData` is a named-field variant carrying `prior` and `dae`:
  - `prior` has type `Box<StmtState>`;
  - `dae` is present (its type is not pinned).

### 2. `Statement`

- `struct Statement` is defined under `sdk/src`.
- It has exactly one field whose type is `Mutex<StmtState>` (a path-qualified
  `std::sync::Mutex<StmtState>` is accepted).
- It has none of the old ad-hoc state fields: `result`, `executed`,
  `row_count`, `zero_row_searched_dml`, `prepared`, `prepared_query`,
  `direct_executed_query`, `prepared_columns`, and `data_at_execution`.
- It has no field of type `Mutex<Option<ResultSet>>` or
  `Mutex<Option<DataAtExecutionState>>`.

### 3. State lock and I/O

- `Statement` non-test code has no `lock_result` or `with_cursor` methods.
- `sdk/src/odbc/ffi/statement.rs` non-test code has no calls to `lock_result`
  or `with_cursor`.
- No `Statement` method returning `MutexGuard` is bound with `let` and live
  across an IPC call in `sdk/src/odbc/ffi/statement.rs` non-test code, and no
  function taking a `MutexGuard` parameter calls IPC there. The IPC calls are
  the environment request methods (`request`, `request_with_connection`,
  `request_with_connection_then`, `notify`, and `request_with_refresh`).
- No call to a closure-taking `Statement` method in
  `sdk/src/odbc/ffi/statement.rs` non-test code contains an IPC call in its
  argument tokens.
- `sdk/src/odbc/ffi/statement.rs` non-test code calls at least one `Statement`
  take accessor (a method returning `ResultSet` or `StmtState`) and at least
  one `Statement` restore accessor (a method taking `ResultSet` or
  `StmtState`).

Not pinned: the file holding `StmtState`; the names of the `origin` and
`row_count` enums; the names of the take/restore accessors; whether `Statement`
has a `lock_state` guard for short in-memory updates; the `dae` field type; the
`query`/`columns` field types beyond the field names; and the helper names
extracted from the FFI.

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- The existing `Statement` unit tests are updated only for the new accessors;
  their assertions stay unchanged.
- No new dependencies.
- `StmtState` mirrors the Appendix B states; `Statement` has one state mutex
  and no ad-hoc state fields.
- The state lock is never held across I/O: the FFI takes the `ResultSet` out,
  does I/O, and puts it back.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q -p flex-odbc-test-harness --test stmt_state -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo test -q -p flex-odbc-setup -- --test-threads=1
cargo build -q -p flex-odbc-perf
cargo test -q -p flex-odbc-perf -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. `gate.ps1` skips `flex-odbc-perf`, so the perf build and
test lines are explicit. The existing unit, ABI, SDK conformance, and golden
suites in these commands are the behavior oracle.

## Test contract

`test-harness/tests/stmt_state.rs` is the executable form of this spec. It is
a red structural assertion fixture: it fails on the current tree and passes
once the coder implements the `StmtState` sum type and the take/restore
accessors. It adds no dependencies and reads repository files relative to
`CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments and string literals
(including raw strings) before scanning identifiers and paths, and strips
`#[cfg(test)]` items for "non-test code" assertions. It tokenizes cleaned
source for path, identifier, struct-field, enum-variant, function-signature,
and method-call checks, so formatting and whitespace do not matter. The
state-lock check resolves `Statement` methods returning `MutexGuard` and
closure-taking methods from the source, then scans `ffi/statement.rs` tokens
for a guard binding live across an IPC call, a guard-typed function parameter
whose body calls IPC, or an IPC call inside a closure argument.

| Test | Assertion |
| --- | --- |
| `stmt_state_enum_mirrors_appendix_b` | `enum StmtState` is defined under `sdk/src` with variants `Allocated`, `Prepared`, `Executed`, and `NeedData`; `Allocated` is unit; `Prepared` has named fields `query` and `columns`; `Executed` has named fields `origin`, `row_count`, and `cursor`; `cursor` is `Option<ResultSet>`; `origin`'s type is an enum with variants `Direct`, `Prepared`, and `Catalog`; `row_count`'s type is an enum with variants `Known` and `ZeroRowSearchedDml`; `NeedData` has named fields `prior` and `dae`; `prior` is `Box<StmtState>` |
| `statement_holds_one_state_mutex_and_no_ad_hoc_fields` | `struct Statement` is defined under `sdk/src`; it has exactly one field of type `Mutex<StmtState>`; it has none of the old ad-hoc fields `result`, `executed`, `row_count`, `zero_row_searched_dml`, `prepared`, `prepared_query`, `direct_executed_query`, `prepared_columns`, and `data_at_execution`; it has no field of type `Mutex<Option<ResultSet>>` or `Mutex<Option<DataAtExecutionState>>` |
| `state_lock_is_not_held_across_io` | `Statement` non-test code has no `lock_result` or `with_cursor` methods; `ffi/statement.rs` non-test code has no calls to `lock_result` or `with_cursor`; no `Statement` method returning `MutexGuard` is bound with `let` and live across an IPC call in `ffi/statement.rs` non-test code; no function taking a `MutexGuard` parameter calls IPC there; no call to a closure-taking `Statement` method in `ffi/statement.rs` non-test code contains an IPC call in its argument tokens; `ffi/statement.rs` non-test code calls at least one `Statement` take accessor returning `ResultSet` or `StmtState` and at least one restore accessor taking `ResultSet` or `StmtState` |

The test does not pin the file holding `StmtState`, the names of the `origin`
and `row_count` enums, the names of the take/restore accessors, whether
`Statement` has a `lock_state` guard for short in-memory updates, the `dae`
field type, or the `query`/`columns` field types beyond the field names.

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
| `stmt_state_enum_mirrors_appendix_b` | host-only tooling | red: `StmtState` is undefined | **green** |
| `statement_holds_one_state_mutex_and_no_ad_hoc_fields` | host-only tooling | red: `Statement` has the nine ad-hoc state fields and no `Mutex<StmtState>` | **green** |
| `state_lock_is_not_held_across_io` | host-only tooling | red: `Statement` defines `lock_result`/`with_cursor`, `ffi/statement.rs` calls `lock_result`, and no take/restore accessors exist | **green** |

## Conflicts / pending

- **Deferred divergences.** The OOB divergences listed under Out of scope are
  fixed in the follow-up `11-stmt-state-conformance`, not in this
  behavior-preserving refactor. The test does not assert any of them.
- **`StmtState` location and helper names not pinned.** The test accepts
  `StmtState` in any file under `sdk/src` and does not pin the names of the
  `origin`/`row_count` enums or the take/restore accessors.
- **`origin`/`row_count` enum names not pinned.** The test resolves the enum
  type from the `Executed` field types and checks the required variant names.
- **`dae` and `Prepared` field types not pinned.** The test checks the field
  names `dae`, `query`, and `columns`; it pins only the `cursor` and `prior`
  field types named by the goal.
- **Take/restore accessor names not pinned.** The test identifies them by
  signature: a `Statement` method returning `ResultSet` or `StmtState`, and a
  `Statement` method taking `ResultSet` or `StmtState`.
- No ODBC reference or capture conflict applies; this is a tooling contract.
