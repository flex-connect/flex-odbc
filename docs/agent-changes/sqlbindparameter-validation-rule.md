# SQLBindParameter validation-scope rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLBindParameter` bullet
  (lines 330-350; the sentence to replace is lines 338-340).
- Status: proposal only; not applied. The task brief forbids writes under
  `.claude/`, so a main session applies this file.
- Contract: the `SQLBindParameter` reference
  (https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  maps `ColumnSize` only to the character/binary/datetime/interval length and
  the exact/approximate numeric precision, and `DecimalDigits` only to the
  `SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP`/interval-second precision or the
  `SQL_NUMERIC`/`SQL_DECIMAL` scale; "for all other data types" both arguments
  are ignored. Spec: `docs/test-specs/phase-3/sql-bind-parameter.md`
  ("Validation scope" and the replay-plan note). Host change:
  `sdk/src/odbc/ffi/statement.rs` validation, task
  `3-sql-bind-parameter-validation-scope`.

## How to apply

Replace the **Before** fragment with the **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines.

## Before (verbatim, lines 338-340)

```markdown
  `StrLen_or_IndPtr` is `HY009`; a negative `BufferLength` is `HY090`; a
  `ColumnSize` that does not fit the descriptor's `SQLLEN`, or a negative
  `DecimalDigits`, is `HY104`. A null
```

## After (verbatim replacement)

```markdown
  `StrLen_or_IndPtr` is `HY009`; a negative `BufferLength` is `HY090`; the
  `ColumnSize` and `DecimalDigits` arguments are validated only for the SQL
  types the reference maps: `ColumnSize` as the character/binary/datetime/
  interval length or the exact/approximate numeric precision, and
  `DecimalDigits` as the `SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP`/interval-second
  precision or the `SQL_NUMERIC`/`SQL_DECIMAL` scale. A mapped value outside
  the descriptor's range is `HY104`; for every other type both arguments are
  ignored and do not fail the bind, and an unrepresentable ignored
  `ColumnSize` records a representable APD placeholder (the value is unused). A
  null
```

## Apply checklist (main session)

1. Apply the replacement above to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: the wire contract and the SQLSTATE list do not
   move (this is host-local APD validation; `HY104` remains the mapped-family
   code).
3. The matching `docs/deferred.md` entry (2026-12-11, "SQLBindParameter
   validates DecimalDigits/ColumnSize where the reference ignores them") is
   already marked resolved by the task and names this proposal; no further
   deferred edit is needed.
