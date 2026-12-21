# Wire-protocol `ColumnDetail` rule — applyable proposal

- Target: `.claude/rules/wire-protocol.md` (the path-scoped wire-protocol rule)
- Status: proposed 2026-12-21 by `column-detail-metadata` (ADR 0029); the lane
  cannot write `.claude/`, so the operator applies it.
- Scope: one inserted bullet. No other rule text changes; do not reflow or
  renumber the surrounding bullets.

## Apply step

In `.claude/rules/wire-protocol.md`, find the bullet that begins
"- `Column` carries an optional ODBC nullability: `optional int32 nullability =
6`" and ends "`nullable = false` as the legacy best effort." Insert the bullet
below immediately after that bullet, before the bullet that begins
"- Output parameters, bookmarks, and positioned updates are additive".

## Exact text to insert

```markdown
- `Column` carries optional per-column detail metadata in `ColumnDetail detail = 7`:
  the thirteen proto3 `optional` fields `type_name = 1`, `local_type_name = 2`,
  `base_catalog_name = 3`, `base_schema_name = 4`, `base_table_name = 5`,
  `base_column_name = 6`, `updatable = 7`, `searchable = 8`,
  `case_sensitive = 9`, `auto_unique_value = 10`, `fixed_prec_scale = 11`,
  `unsigned = 12`, and `num_prec_radix = 13` (ADR 0029). The message and every
  field are additive with no `PROTOCOL_VERSION` bump: an absent `detail` or an
  absent field takes the host's current derived fallback, a present value is
  reported verbatim by `SQLColAttribute`/`SQLGetDescField` (no cross-validation
  against `type_code`), and a present empty string is a value, not an absence.
  `base_table_name` supplies both `SQL_DESC_TABLE_NAME` and
  `SQL_DESC_BASE_TABLE_NAME`; `local_type_name` falls back to the supplied
  `type_name`, then the host `type_name(type_code)`. A present `updatable`
  outside 0/1/2, `searchable` outside 0/1/2/3, or `num_prec_radix` outside
  0/2/10 is a malformed reply (`HY000`) that rejects the whole result; strings
  and booleans have no malformed case. `SQLDescribeCol`/`SQLGetDescRec` do not
  expose detail fields. The mock sidecar's default replies omit `detail`.
```

## Before (verbatim, for context)

The bullet above the insertion point ends:

```markdown
  `nullable` consistent (`true` iff the value is 1), so an older host never
  reports a nullable column as not nullable; for `SQL_NULLABLE_UNKNOWN` it sets
  `nullable = false` as the legacy best effort.
```

## Verification

- `proto/result.proto` carries `ColumnDetail detail = 7` with the thirteen
  `optional` fields; `crates/flex-odbc-proto/tests/schema_compat.rs` passes with
  no `PROTOCOL_VERSION` change.
- `sdk/src/odbc/descriptor/record.rs` resolves supplied values verbatim with the
  phase-10 spec Part 3 fallbacks and rejects malformed `updatable`/`searchable`/
  `num_prec_radix` with `MaterializeError::Detail` (`HY000`).
- `test-harness/tests/statement_column_detail.rs` and the host/ABI tests pin the
  behavior; `docs/developer/sidecar-guide.md` §7 documents it for sidecars.
- No code, spec, or baseline change is part of this proposal.
