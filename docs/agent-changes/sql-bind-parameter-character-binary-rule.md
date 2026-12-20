# SQLBindParameter character-to-binary rule — applicable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLExecDirect` bullet's list of
  conversions the driver does not implement yet.
- Status: superseded and applied 2026-12-20 by the main session
  (`docs/rules-sweep`): the `SQLExecDirect` conversion sentence now lists only
  the conversions still unimplemented, and character-to-binary is implemented.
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
