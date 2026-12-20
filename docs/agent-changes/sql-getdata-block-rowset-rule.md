# SQLGetData block-rowset rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLGetInfo` and `SQLGetData`
  bullets.
- Status: proposal only; not applied. The task brief forbids writes under
  `.claude/`, so a main session applies this file.
- Contract: ADR 0010 decision 15 and the SQLGetData reference. Spec:
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`, section "Block rowset
  SQLGetData (Phase 9, host-local)". Host change: `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/result_set.rs`, and `sdk/src/odbc/ffi/statement/fetch.rs`,
  task `block-cursor-sqlgetdata`.

## How to apply

Replace each **Before** fragment with its **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines. The two
fragments do not overlap.

## SQLGetInfo — Before (verbatim)

```markdown
  and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER`,
  `SQLUINTEGER` 3) are host-local; `SQL_DBMS_NAME` and `SQL_DBMS_VER` are
```

## SQLGetInfo — After (verbatim replacement)

```markdown
  and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER |
  SQL_GD_BLOCK`, `SQLUINTEGER` 7) are host-local; `SQL_DBMS_NAME` and
  `SQL_DBMS_VER` are
```

## SQLGetData — Before (verbatim)

```markdown
  executed statement without a fetched row (nothing
  fetched, or the cursor ran past the end) is `24000`; a column outside
  `1..=result.columns.len()` is `07009`. The ANSI entrypoint supports the C
  targets in `docs/test-specs/phase-2/sql-get-data-c-data-types.md`:
```

## SQLGetData — After (verbatim replacement)

```markdown
  executed statement without a fetched row (nothing
  fetched, or the cursor ran past the end) is `24000`; a column outside
  `1..=result.columns.len()` is `07009`. A forward-only cursor with a rowset
  size greater than 1 is `HY109`; a scrollable block rowset reads the
  positioned row (the first row of the rowset after a fetch, or the row named
  by `SQLSetPos(SQL_POSITION)`), and a positioned row that was deleted or
  could not be fetched is `HY109` (ADR 0010 decision 15). The ANSI entrypoint
  supports the C targets in
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`:
```

## Apply checklist (main session)

1. Apply both replacements to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: this is host-local `SQLGetInfo` and
   `SQLGetData` behavior; no wire or sidecar behavior moves.
3. The `docs/deferred/open.md` entry
   `DEF-2026-12-20-claude-rules-odbc-behavior-sql-getdata-extensions` is
   removed once applied.
