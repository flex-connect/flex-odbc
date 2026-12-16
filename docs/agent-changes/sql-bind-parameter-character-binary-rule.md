# SQLBindParameter character-to-binary rule — applicable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLExecDirect` bullet's list of
  conversions the driver does not implement yet.
- Status: proposal only; not applied. The task brief forbids writes under
  `.claude/`, so a main session applies this file.
- Contract: character C data (`SQL_C_CHAR`/`SQL_C_WCHAR`) to `SQL_BINARY`,
  `SQL_VARBINARY`, and `SQL_LONGVARBINARY` is now implemented. Spec:
  `docs/test-specs/phase-3/sql-bind-parameter-character-binary.md`. Host change:
  `sdk/src/odbc/convert/parameter.rs`, task
  `3-sql-bind-parameter-character-binary`. Character-to-interval stays
  deferred (`HYC00`).

## Before (verbatim)

```markdown
  `HYC00` for a conversion this driver does not implement yet (data-at-execution,
  the date/time SQL targets, approximate-to-decimal, and binary values), `07006`
```

## After (verbatim replacement)

```markdown
  `HYC00` for a conversion this driver does not implement yet (data-at-execution,
  the date/time SQL targets, and approximate-to-decimal), `07006`
```
