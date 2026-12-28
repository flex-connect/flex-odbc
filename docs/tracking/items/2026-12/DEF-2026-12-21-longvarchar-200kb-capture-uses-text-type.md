---
id: DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type
kind: def
state: deferred
status_text: open
title: 200 KB LONGVARCHAR query case captures SQL Server `text`/`varchar(max)` spellings
date: 2026-12-21
track: cross-cutting
order: 30
priority: low
effort: S
rationale: fixture-table portability landed (#972); only the Trino sidecar's missing LONGVARCHAR metadata and fixture seed remain
evidence: `docs/deferred/archive/2026-12.md:576-609`, `docs/deferred/open.md:36-39`, #972 (`8964e0f3`), `docs/test-specs/phase-10/longvarchar-20kb.md`, `tools/sqlserver-baseline/QueryBaselines.cs:187-189`, `test-data/expected/longvarchar_20kb.csv`, `docs/compliance/compliance-map.md:121-122`
action: Trino sidecar baseline or documented skip; seed `dbo.longvarchar_fixture`
summary: the Trino sidecar trigger fired (its ANSI profile passes `varchar(max)`/`text` through and Trino rejects them); the fixture-table resolution landed in `fix/longvarchar-fixture-table`: the case is now `longvarchar_20kb` with pure ANSI query text `select long_text from longvarchar_fixture`, and the capture tool creates/drops `dbo.longvarchar_fixture (long_text text)` with one 20,000-byte `a` cell. The old SQL Server-spelled SQL stays as an ANSI pass-through fixture (`ansi_pass_longvarchar_tsql_spelling`). Remaining conditional: the Trino sidecar has no `LONGVARCHAR` type, so its metadata (`SQL_VARCHAR` 12) still differs from the captured `-1`/`2147483647`; that needs a Trino baseline or documented skip, and its fixture seed needs `dbo.longvarchar_fixture`.
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while `longvarchar-200kb-fixture` (Phase 10 Part 2 cross-impl).
- Observed: SQL Server ODBC Driver 18 reports `SQL_LONGVARCHAR` (-1) only for
  `text`/`ntext`; its `{fn CONVERT(..., SQL_LONGVARCHAR)}` escape maps to
  `varchar(8000)` and truncates a 200 KB value, and `varchar(max)` reports
  `SQL_VARCHAR` (12) with column size 0. The `longvarchar_200kb` case therefore
  captures `select cast({fn REPEAT(cast('a' as varchar(max)), 200000)} as text)
  as long_text`, which the host normalizes to `select cast(REPEAT(cast('a' as
  varchar(max)), 200000) as text) as long_text` — SQL Server spellings rather
  than strict ANSI/ODBC SQL. H2 2.5.252 accepts `varchar(max)` and `text`
  (as `CHARACTER VARYING`) and returns a 200,000-character String, so the
  normalized SQL runs on the Java sample's H2 and the capture is portable
  across the three samples.
- Expected: the Part 2 cross-impl row needs a 200 KB `LONGVARCHAR` case; the
  ODBC reference does not define a portable SQL spelling that SQL Server maps
  to `SQL_LONGVARCHAR` with a 200 KB value.
- Needed: none while every sidecar backend accepts `varchar(max)`/`text`; if a
  backend rejects them, capture from a fixture table with a `text` column or
  drop the case to `SQL_VARCHAR` and revisit the cross-impl row.
- Trigger (2026-12-24): the Trino sidecar is a real backend; its ANSI profile
  passes `varchar(max)`/`text` through unchanged and Trino rejects them.
- Resolution (2026-12-24, `fix/longvarchar-fixture-table`): the case is now
  `longvarchar_20kb` with pure ANSI query text
  `select long_text from longvarchar_fixture`; the capture tool creates and
  drops `dbo.longvarchar_fixture (long_text text)` with one 20,000-byte `a`
  cell, so the captured metadata stays `-1` / `2147483647` / `0` / nullable
  true while the query text carries no SQL Server spelling. The old SQL
  Server-spelled SQL stays as the ANSI pass-through fixture
  `ansi_pass_longvarchar_tsql_spelling` (the host forwards it unchanged; the
  sidecar owns the rejection). Remaining conditional: Trino has no
  `LONGVARCHAR` type, so its metadata (`SQL_VARCHAR` 12) still differs from
  the capture; that needs a Trino baseline or documented skip, and the Trino
  fixture seed needs `dbo.longvarchar_fixture`.
