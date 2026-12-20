# Input-conversion rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLExecDirect` conversion
  sentence and the `SQLBindParameter` C-target sentence.
- Status: applied 2026-12-20 by the main session (`docs/rules-sweep`), with
  the `SQLExecDirect` fragment reconciled: `SQL_C_NUMERIC`, the date/time SQL
  targets, binary values, and character-to-binary are now implemented, so the
  rule lists only the conversions still unimplemented. The `SQLBindParameter`
  date/time C-target addition was applied as written.
- Contract: the `SQLBindParameter` reference
  (https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
  and its C-to-SQL conversion tables. Spec:
  `docs/test-specs/phase-3/sql-bind-parameter.md` ("Frozen C-to-SQL
  input-conversion matrix"). Host change:
  `sdk/src/odbc/convert/parameter.rs`, task
  `3-sql-bind-parameter-input-conversion`.

## How to apply

Replace each **Before** fragment with its **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines. The two
fragments do not overlap.

## SQLExecDirect — Before (verbatim)

```markdown
  PAGE_SIZE`, and the current APD bindings as `repeated Parameter`; a bound C
  value that cannot be converted to its SQL type fails before the round trip:
  `HYC00` for a conversion this driver does not implement yet (data-at-execution,
  the date/time SQL targets, approximate-to-decimal, and binary values), `07006`
  for a pair with no defined conversion, `22018` for a non-numeric literal, `22001` for
  fractional or whole-digit truncation of character data (including data longer
  than the bound `ColumnSize`), `22003` for an out-of-range numeric value, `07S01`
  for `SQL_DEFAULT_PARAM`, and `HY090` for an invalid length. An approximate
  value converts to an exact numeric target by truncating fractional digits.
```

## SQLExecDirect — After (verbatim replacement)

```markdown
  PAGE_SIZE`, and the current APD bindings as `repeated Parameter`; a bound C
  value that cannot be converted to its SQL type fails before the round trip.
  The C-to-SQL family check runs first: `07006` for a pair the reference's
  conversion tables do not define, and `HYC00` for a defined pair this driver
  does not implement (`SQL_C_NUMERIC`, `SQL_C_GUID`'s six character and GUID
  targets, `SQL_C_DEFAULT`, the interval C and SQL types, exact-numeric to a
  single-field interval SQL type, and character-to-binary). An exact numeric
  source to a multi-field interval SQL type, and an interval C source to an
  approximate or,
  when the C interval is multi-field, to an exact numeric target, are `07006`.
  A character source reports `22018` for a
  non-numeric or invalid datetime literal, `22001` for fractional or
  whole-digit truncation to a numeric target and for data longer than the
  bound `ColumnSize` on the numeric, character, and datetime targets; a valid
  time literal is accepted whatever its fraction, and a timestamp literal
  whose fraction it drops is `22008` (to a time target with a nonzero
  fraction, or to a timestamp target beyond the bound precision). A temporal source
  reports `22007` for an invalid structure a datetime target preserves and
  `22008` for an invalid structure rendered to character or a truncated
  datetime field (timestamp-to-date with a nonzero time, timestamp-to-time
  with a nonzero fraction, timestamp fraction beyond the bound precision);
  an over-length rendered value is `22001`. A binary source reports `22003`
  when its byte count differs from the fixed target's SQL data length and
  `22001` when it is longer than a character or binary column. An approximate
  value converts to an exact numeric target by truncating fractional digits
  (silently, or with `01S07`); a whole-digit loss or out-of-range value is
  `22003`. `SQL_DEFAULT_PARAM` is `07S01` and an invalid length is `HY090`.
```

## SQLBindParameter — Before (verbatim)

```markdown
  (`HYC00`), and any other value is `HY105`. An unknown `ValueType` is `HY003`
  (the C targets above bind successfully) and an invalid `ParameterType` is
  `HY004`; a null
```

## SQLBindParameter — After (verbatim replacement)

```markdown
  (`HYC00`), and any other value is `HY105`. An unknown `ValueType` is `HY003`
  (the C targets above, and the date/time C targets including the ODBC 2.x
  `SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP` identifiers 9/10/11, bind
  successfully) and an invalid `ParameterType` is `HY004`; a null
```

## Apply checklist (main session)

1. Apply both replacements to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: this is host-local parameter conversion; no
   wire or sidecar behavior moves.
3. The `docs/deferred.md` entry (2026-12-03, "Parameter conversion covers a
   subset of the reference matrix") is already marked resolved by the task.
