---
id: DEF-2026-12-06-sqlprocedurecolumns-catalogname-semantic
kind: def
state: resolved
status_text: resolved (2026-12-11)
title: `SQLProcedureColumns` `CatalogName=""` semantics are uncaptured
date: 2026-12-06
track: odbc
order: 312
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLProcedureColumns
- Found by: reviewer, while reviewing `SQLProcedureColumns` (Phase 5)
- Observed: `test-harness/tests/statement_procedure_columns.rs` asserts that
  `CatalogName=""` matches nothing, and the mock helper
  (`catalog_or_schema_matches`) and the three CSV samples treat an empty
  catalog filter the same way; this mirrors the existing `SQLTables`/
  `SQLColumns` catalog tier. No SQL Server scenario captured an empty
  `CatalogName`, and the reference says `""` denotes procedures that do not
  have catalogs while the samples report a NULL `PROCEDURE_CAT`.
- Expected: [SQLProcedureColumns reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprocedurecolumns-function?view=sql-server-ver17),
  Arguments: an empty `CatalogName` denotes procedures without catalogs; the
  `PROCEDURE_CAT` result column is NULL (or `""`) for procedures that do not
  have catalogs.
- Capture (2026-12-11): `sql_procedure_columns_catalog_empty` (`CatalogName`
  `""`, schema/proc/column null) returns `SQL_SUCCESS` with the 20 captured
  columns and 0 rows. SQL Server gives every procedure a catalog, so there are
  no catalog-less procedures there; row counts are reference-only and never
  matched.
- Decision (architect, 2026-12-11): `CatalogName` is an ordinary literal
  argument and `""` denotes procedures that do not have a catalog, so an empty
  filter matches a backend row whose `PROCEDURE_CAT` is absent (NULL or empty).
  Null is unconstrained; any other literal matches only an equal catalog name.
  The CSV sample catalog has no catalog (`PROCEDURE_CAT` NULL), so
  `CatalogName=""` must select both sample procedures, while
  `"flex_odbc_test"` and `"fl%"` still select none. `SchemaName` remains a
  search pattern: `""` matches only the empty schema, so it still returns no
  rows for the `"dbo"` sample schema.
- Needed: align the mock (`test-harness/src/bin/mock_sidecar.rs`) and the three
  sample backends in the implementation commit of the same PR. The host
  forwards the filter verbatim, so there is no host behavior change.
- Siblings: `SQLProcedures`, `SQLPrimaryKeys`, `SQLForeignKeys`,
  `SQLStatistics`, `SQLSpecialColumns`, `SQLTablePrivileges`, and
  `SQLColumnPrivileges` still treat an empty catalog as matching nothing; each
  is deferred to its own task (one function per PR, D18).
