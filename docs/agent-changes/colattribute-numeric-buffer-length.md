# `SQLColAttribute` numeric-field `BufferLength` rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLColAttribute` bullet
  (currently lines 260-288; the replaced sentence is lines 268-269)
- Status: proposal only; not applied. The queue brief and the harness forbid
  writes under `.claude/`, so a main session applies it.
- Scope: one sentence of the ANSI half of the bullet. The wide half
  (lines 279-288) already qualifies its `HY090` with "on a character field",
  and the bullet's later sentence ("Character fields use ...
  numeric fields use ...; the unused arguments are ignored") is unchanged.
  Do not reflow or renumber the rest of the bullet.

## Apply step

In `.claude/rules/odbc-behavior.md`, replace the two-line sentence identified
below with the replacement. The bullet opening "`SQLColAttribute` is
host-local ..." and the following "Character fields use
`CharacterAttributePtr`/..." sentence are unchanged.

## Before (verbatim, lines 268-269)

```markdown
  `07009`; an unknown field identifier is `HY091`; a negative `BufferLength` is
  `HY090`; a stale handle or disconnected connection is `SQL_INVALID_HANDLE`.
```

## After (verbatim replacement)

```markdown
  `07009`; an unknown field identifier is `HY091`; a negative `BufferLength` on
  a character field is `HY090` and a numeric field ignores it; a stale handle
  or disconnected connection is `SQL_INVALID_HANDLE`.
```

## Verification

- The claim holds: the ANSI and wide forms are one shared implementation.
  `sdk/src/odbc/ffi/statement.rs:2984-2991` rejects a negative (or, for the
  wide form, odd) `BufferLength` only when `numeric.is_none()`, so a numeric
  field ignores it in both forms; `:2899-2903` states the same contract.
- `test-harness/tests/statement_col_attribute.rs:9-11` pins "a negative buffer
  is `HY090` for a character field but ignored for a numeric field".
  `sdk/abi-tests/tests/statement.rs:1769-1783` pins the ANSI numeric-field
  negative buffer succeeding, and `:2257-2271` pins the same for the wide
  form.
- `docs/test-specs/phase-1/sql-col-attribute.md:415-420` already carries the
  qualified rule ("A negative `BufferLength` on a character field is
  `SQL_ERROR`/`HY090` ... Numeric fields ignore the character arguments, so a
  negative `BufferLength` there succeeds"), and its reference digest at
  `:92` quotes the `HY090` row as applying only when `CharacterAttributePtr`
  is a character string. Only the rule bullet lags the spec and the
  implementation.
- No code, spec, or baseline change is part of this proposal.
