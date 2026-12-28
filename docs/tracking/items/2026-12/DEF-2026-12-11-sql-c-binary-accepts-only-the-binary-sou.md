---
id: DEF-2026-12-11-sql-c-binary-accepts-only-the-binary-sou
kind: def
state: resolved
status_text: resolved (2026-12-15, task `2-sql-binary-target-layout`)
title: SQL_C_BINARY accepts only the binary source family
date: 2026-12-11
track: odbc
order: 145
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: `SQL_C_BINARY` converts only a `SqlValue::Binary` source; every
  other non-null source family (character, exact and approximate numeric, bit,
  timestamp/date/time, and interval) returns `HYC00`.
- Expected: the SQL-to-C Character, Numeric, Bit, Timestamp, Date, Time, and
  Interval tables all define `SQL_C_BINARY` for those sources, so the host
  should convert them to a defined byte layout.
- Needed: implement the conversion for those sources to a byte layout; no
  captured scenario exercises the pair. The deliberate interim scope is `HYC00`
  for every non-binary source family (character, exact and approximate numeric,
  bit, timestamp/date/time, and interval), because the appendix defines the
  pair and this driver implements no byte layout. The reference defines no
  `07006` case for `SQL_C_BINARY` on a standard SQL type, so `07006` no longer
  arises for this target on the representable families.
- Resolved (2026-12-15, task `2-sql-binary-target-layout`): `convert_binary`
  in `sdk/src/odbc/convert/to_c.rs` exposes the canonical little-endian image
  of every represented non-binary source family: character sources as ANSI or
  UTF-16LE text bytes (the entrypoint applies `BufferLength` with `01004`),
  `SQL_TINYINT`/`SMALLINT`/`INTEGER`/`BIGINT` at their natural 1/2/4/8 bytes,
  `SQL_DECIMAL`/`NUMERIC` as exact-scale text, `SQL_REAL`/`FLOAT`/`DOUBLE` as
  IEEE-754 LE, `SQL_BIT` as one byte, and `SQL_TYPE_DATE`/`TIME`/`TIMESTAMP` as
  the 6/6/16-byte `SQL_C_TYPE_*` struct. The non-character families reject an
  undersized buffer with `22003` and no part read, matching the reference's row
  split; the interval SQL source stays unreachable because `SqlValue` has no
  interval variant. The `to_c.rs` unit tests are the coverage.
