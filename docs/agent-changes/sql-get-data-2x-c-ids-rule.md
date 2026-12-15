# ODBC 2.x datetime C identifiers rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLGetData` supported-target
  sentence.
- Status: proposal only; not applied. The task brief forbids writes under
  `.claude/`, so a main session applies this file.
- Contract: the SQL-to-C Date/Time/Timestamp appendix tables and the C Data
  Types footnote that names the ODBC 2.x C types. Spec:
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`, section "ODBC 2.x
  datetime C identifiers (SQL_C_DATE/TIME/TIMESTAMP) (Phase 2, host-local)".
  Host change: `sdk/src/odbc/convert/to_c.rs`, task
  `2-sql-get-data-2x-c-ids`.

## How to apply

Replace the **Before** fragment with its **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines.

## SQLGetData — Before (verbatim)

```markdown
  `UBIGINT`), `SQL_C_FLOAT`, `SQL_C_DOUBLE`, `SQL_C_BIT`, and
  `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP`. Fixed targets ignore `BufferLength`,
```

## SQLGetData — After (verbatim replacement)

```markdown
  `UBIGINT`), `SQL_C_FLOAT`, `SQL_C_DOUBLE`, `SQL_C_BIT`, and
  `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP` (with the ODBC 2.x `SQL_C_DATE`/
  `SQL_C_TIME`/`SQL_C_TIMESTAMP` identifiers 9/10/11 selecting the same
  structures). Fixed targets ignore `BufferLength`,
```

## Apply checklist (main session)

1. Apply the replacement to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: the `SQLBindCol` bullet already refers to the
   spec's C-target list, and no wire or sidecar behavior moves.
3. The `docs/deferred.md` entry (2026-12-15, "ODBC 2.x C identifiers bind but
   the SQL-to-C output path does not alias them") is marked resolved by the
   task.
