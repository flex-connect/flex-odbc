---
id: DEF-2026-12-11-character-to-sql-c-numeric-rejects-more
kind: def
state: resolved
status_text: resolved (2026-12-12, task `2-c-numeric-full-precision`)
title: Character to SQL_C_NUMERIC rejects more than 19 digits
date: 2026-12-11
track: odbc
order: 148
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: `numeric.rs` parses the character magnitude through `i64` and
  returns `22003` above 19 digits, though `SQL_NUMERIC_STRUCT`'s 16-byte
  magnitude holds up to 38 digits.
- Expected: the [SQL to C: Numeric](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17)
  table converts the full precision of the target.
- Needed: parse the numeric-struct magnitude into `u128`; no captured scenario
  exercises more than 19 digits.
- Resolved (2026-12-12, task `2-c-numeric-full-precision`): a `SQL_C_NUMERIC`
  character source now uses its own text parse into a `u128` magnitude (up to
  `10^38 - 1`, 38 digits); 39 or more digits stay `22003`, invalid text stays
  `22018`, and a discarded fraction stays `01S07` at target scale 0. The
  `i64`-bounded exact-decimal path remains for the integer and approximate
  targets. The unit-test contract is the character section of
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`.
