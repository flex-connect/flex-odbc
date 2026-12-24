# SQLNumResultCols null ColumnCountPtr rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLNumResultCols` bullet.
- Status: proposed by task `sql-num-result-cols-null-output-policy` (reviewer
  finding); the lane cannot write `.claude/`.
- Contract: `docs/test-specs/phase-1/sql-num-result-cols.md` ("Null output
  pointer policy"). Host change: `sdk/src/odbc/ffi/statement/fetch.rs`
  (`SQLNumResultCols`); test: `test-harness/tests/statement_num_result_cols.rs`;
  scenario: `num_result_cols_null_output_direct` (flex/portable, origin `host`).

## How to apply

Replace the **Before** fragment with the **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines.

## Before (verbatim)

```markdown
  preserves a prepared count, while `SQLCloseCursor` reports `24000`. A null
  `ColumnCountPtr` is not dereferenced (the captured behavior is
  undefined/reference-only).
```

## After (verbatim replacement)

```markdown
  preserves a prepared count, while `SQLCloseCursor` reports `24000`. A null
  `ColumnCountPtr` is `SQL_ERROR`/`HY009` on direct FFI (the general ODBC
  null-output rule; the reference is silent and lists no `HY009`), checked
  after the state check so a never-executed statement with a null pointer is
  `HY010`; the Driver Manager/SQL Server capture returns `SQL_SUCCESS` with no
  write and stays a documented deviation (`num_result_cols_null_output`,
  flex/dm).
```

## Apply checklist (main session)

1. Apply the replacement to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: `SQLNumResultCols` is host-local; no wire or
   sidecar behavior moves.
3. The `docs/deferred/open.md` entry
   `DEF-2026-12-02-sqlnumresultcols-with-a-null-columncount` is already
   resolved by task `sql-num-result-cols-null-output-policy`.
