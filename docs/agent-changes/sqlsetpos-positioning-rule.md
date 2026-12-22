# SQLSetPos positioning rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLSetPos` bullet.
- Status: proposed 2026-12-22 by task `sqlsetpos-positioning`.
- Contract: ADR 0010 decisions 13 and 15 and the SQLSetPos/SQLGetData
  references. Spec: `docs/test-specs/phase-9/sqlsetpos-positioning.md`. Host
  change: `sdk/src/odbc/ffi/statement/fetch.rs` and
  `sdk/src/odbc/result_set.rs`, task `sqlsetpos-positioning`.

## How to apply

Replace the **Before** fragment with the **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines.

## SQLSetPos — Before (verbatim)

```markdown
  positions the cursor on `RowNumber` (ADR 0010 decision 13); UPDATE/DELETE
  positioning is currently open in `docs/deferred/open.md`
  (`DEF-2026-12-20-sqlsetpos-update-delete-do-not-position-the-row`). A
```

## SQLSetPos — After (verbatim replacement)

```markdown
  positions the cursor on `RowNumber` (ADR 0010 decision 13), and UPDATE
  refreshes the buffered row from the updated rowset element. A
```

## Apply checklist (main session)

1. Apply the replacement to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: this is host-local `SQLSetPos` behavior; no wire
   or sidecar behavior moves.
3. The `docs/deferred/open.md` entry
   `DEF-2026-12-22-claude-rules-odbc-behavior-sqlsetpos-positioning` is removed
   once applied.
