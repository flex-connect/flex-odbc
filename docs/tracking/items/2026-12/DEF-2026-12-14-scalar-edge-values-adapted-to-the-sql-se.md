---
id: DEF-2026-12-14-scalar-edge-values-adapted-to-the-sql-se
kind: def
state: resolved
status_text: resolved (2026-12-14, query-fixture-portable-sql)
title: `scalar_edge_values` adapted to the SQL Server/H2 common dialect
date: 2026-12-14
track: cross-cutting
order: 108
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: tester, while rewriting the query cases for H2 execution
- Observed: the checked-in `scalar_edge_values` SQL used the SQL Server type
  spelling `CAST(x AS DATETIME)`, which H2 2.3.232 in regular mode does not
  accept (H2 has `TIMESTAMP`; `DATETIME` is MSSQL/MySQL compatibility-mode
  only). `CAST(x AS FLOAT)` is accepted by both engines but was respelled as the
  explicit ANSI `DOUBLE PRECISION` so one text serves both. `CAST(x AS BIT)`
  stays: H2 treats `BIT` as a `BOOLEAN` alias, so both servers accept it.
- Expected: every cross-implementation case must execute verbatim against the
  H2 sidecar database as well as SQL Server, with one SQL text, not a second
  dialect.
- Resolution: `double_zero`/`double_null` now use `DOUBLE PRECISION` (a SQL
  Server synonym for `FLOAT(53)`, so the captured `SQL_FLOAT` type 6 / size 53
  is unchanged); `ts_value` uses the ODBC timestamp escape
  `{ts '2024-01-02 03:04:05.123'}` (the SQL Server ODBC driver translates it;
  the host normalizer rewrites it to `TIMESTAMP '...'`, which H2 accepts), and
  `ts_null` is `CASE WHEN 1 = 0 THEN {ts '...'} END` for a typed NULL. The only
  capture delta is `ts_value.nullable` true → false (a non-NULL constant); the
  type code 93, size 23, scale 3, and every cell value are unchanged. The
  capture is the oracle for the driver-defined metadata, so this is recorded,
  not contested.
