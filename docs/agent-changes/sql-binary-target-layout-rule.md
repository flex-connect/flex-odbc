# SQL_C_BINARY target layout rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLGetData` error-precedence
  sentence and the `SQLBindCol` C-target sentence.
- Status: proposal only; not applied. The task brief forbids writes under
  `.claude/`, so a main session applies this file.
- Contract: the SQL-to-C appendix pages (Character, Numeric, Bit, Date, Time,
  Timestamp, Year-Month Intervals, Day-Time Intervals) and the driver's
  canonical-image decision. Spec:
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`, section "SQL_C_BINARY
  from non-binary sources (Phase 2, host-local)". Host change:
  `sdk/src/odbc/convert/to_c.rs`, task `2-sql-binary-target-layout`.

## How to apply

Replace each **Before** fragment with its **After** fragment verbatim. The rest
of the bullet is unchanged; do not reflow the surrounding lines. The two
fragments do not overlap.

## SQLGetData — Before (verbatim)

```markdown
  the column's fractional digits. Error precedence: an unknown C identifier is
  `HY003`; `SQL_C_BINARY` on a non-binary source is `HYC00` (the appendix
  defines the pair but this driver implements no byte layout); a source/target
  pair the appendix does not define is `07006`;
```

## SQLGetData — After (verbatim replacement)

```markdown
  the column's fractional digits. Error precedence: an unknown C identifier is
  `HY003`; `SQL_C_BINARY` converts every representable source family to the
  canonical little-endian image (character ANSI/UTF-16LE text bytes with the
  entrypoint's `01004` part read, exact numeric at its natural width or exact
  decimal text, approximate IEEE-754 LE, one bit byte, and the temporal
  `SQL_C_TYPE_*` struct bytes), and the non-character families reject an
  undersized buffer with `22003`; a source/target
  pair the appendix does not define is `07006`;
```

## SQLBindCol — Before (verbatim)

```markdown
  the column check is deferred. `SQL_C_DEFAULT`, `SQL_C_NUMERIC`,
  `SQL_C_BINARY`, `SQL_C_GUID`, and the interval C targets bind successfully
  and their fetch conversion is implemented; `SQL_C_BINARY` accepts a binary
  source only and reports `HYC00` for another source family. A failed bind
```

## SQLBindCol — After (verbatim replacement)

```markdown
  the column check is deferred. `SQL_C_DEFAULT`, `SQL_C_NUMERIC`,
  `SQL_C_BINARY`, `SQL_C_GUID`, and the interval C targets bind successfully
  and their fetch conversion is implemented; `SQL_C_BINARY` converts every
  representable source family to the canonical little-endian image (character
  text bytes with the entrypoint's `01004` part read, exact numeric at its
  natural width or exact decimal text, approximate IEEE-754 LE, one bit byte,
  and the temporal `SQL_C_TYPE_*` struct bytes), and the non-character
  families reject an undersized buffer with `22003`. A failed bind
```

## Apply checklist (main session)

1. Apply both replacements to `.claude/rules/odbc-behavior.md`.
2. No other rule file changes: this is host-local result conversion; no wire
   or sidecar behavior moves.
3. The `docs/deferred.md` entry (2026-12-11, "SQL_C_BINARY accepts only the
   binary source family") is already marked resolved by the task.
