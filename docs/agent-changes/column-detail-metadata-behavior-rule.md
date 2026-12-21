# `SQLColAttribute` column detail fields rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLColAttribute` bullet
  (currently lines 335-365; the replaced sentence is lines 352-356)
- Status: proposed 2026-12-21 by `column-detail-metadata` (ADR 0029); the lane
  cannot write `.claude/`, so the operator applies it.
- Scope: one sentence of the ANSI half of the bullet. The wide half and the
  rest of the bullet are unchanged. Do not reflow or renumber the rest of the
  bullet.

## Apply step

In `.claude/rules/odbc-behavior.md`, replace the four-line sentence identified
below with the replacement. The bullet opening "`SQLColAttribute` is
host-local ..." and the following "Null output pointers are guarded. The wide
form, `SQLColAttributeW`, ..." text are unchanged.

## Before (verbatim, lines 352-356)

```markdown
  `CharacterAttributePtr` writes no text but still sets the length. Derived
  fields (`TYPE_NAME`, `DISPLAY_SIZE`, `OCTET_LENGTH`, the `SQL_COLUMN_*`
  aliases, and the informational fields) follow the captured table in
  `docs/test-specs/phase-1/sql-col-attribute.md`; BIT is treated as exact
  numeric. Null output pointers are guarded.
```

## After (verbatim replacement)

```markdown
  `CharacterAttributePtr` writes no text but still sets the length. Derived
  fields (`DISPLAY_SIZE`, `OCTET_LENGTH`, the `SQL_COLUMN_*` aliases, and the
  informational fields) follow the captured table in
  `docs/test-specs/phase-1/sql-col-attribute.md`; BIT is treated as exact
  numeric. The detail fields (`SQL_DESC_TYPE_NAME`, `SQL_DESC_LOCAL_TYPE_NAME`,
  the base catalog/schema/table/column names, `SQL_DESC_UPDATABLE`,
  `SQL_DESC_SEARCHABLE`, `SQL_DESC_CASE_SENSITIVE`,
  `SQL_DESC_AUTO_UNIQUE_VALUE`, `SQL_DESC_FIXED_PREC_SCALE`,
  `SQL_DESC_UNSIGNED`, `SQL_DESC_NUM_PREC_RADIX`) report the supplied
  `Column.detail` value when present, else the derived fallback
  (`docs/test-specs/phase-10/column-detail-metadata.md` Part 3); a present
  malformed numeric detail value rejects the result with `HY000`. Null output
  pointers are guarded.
```

## Verification

- `sdk/src/odbc/descriptor/record.rs` reads the resolved detail values for all
  fourteen descriptor fields; `SQL_DESC_TYPE_NAME` and
  `SQL_DESC_LOCAL_TYPE_NAME` no longer always use `type_name(type_code)` when
  `Column.detail` supplies them (including GUID and TIMESTAMP).
- `docs/test-specs/phase-10/column-detail-metadata.md` Part 3 pins the fallback
  table; `test-harness/tests/statement_column_detail.rs` and the ABI tests pin
  the supplied and fallback paths.
- No code, spec, or baseline change is part of this proposal.
