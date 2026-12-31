---
id: DEF-2026-12-23-sql-attr-metadata-id-all-special-values
kind: def
state: resolved
status_text: resolved (2026-12-24, task sql-attr-metadata-id-async-adr-closeout, PR #962)
title: `SQL_ATTR_METADATA_ID = SQL_TRUE` vs `SQL_ALL_CATALOGS`/`SQL_ALL_SCHEMAS`/`SQL_ALL_TABLE_TYPES` special values
date: 2026-12-23
track: odbc
order: 16
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLTables (with SQLSetStmtAttr/SQLSetConnectAttr SQL_ATTR_METADATA_ID)
- Task: sql-attr-metadata-id
- Found by: task-tester, while writing the phase-5 SQL_ATTR_METADATA_ID fixture.
- Observed: the reference's SQL_ATTR_METADATA_ID description and `Arguments in
  Catalog Functions` make every identifier argument an identifier under
  `SQL_TRUE`, with nondelimited strings folded/trailing-trimmed, delimited
  strings literal, and `%`/`_` treated as actual characters. The `SQLTables`
  comment defines `SQL_ALL_CATALOGS`/`SQL_ALL_SCHEMAS`/`SQL_ALL_TABLE_TYPES` as
  special enumeration forms for `CatalogName`/`SchemaName`/`TableType` without
  saying how they interact with `SQL_TRUE`. `SQL_ALL_CATALOGS` and
  `SQL_ALL_SCHEMAS` are the string `"%"`.
- Expected: the `SQLTables` special-semantics bullet list and the
  SQL_ATTR_METADATA_ID identifier rule; the reference is silent on the
  interaction (genuinely ambiguous).
- Needed: confirm the flex resolution recorded in
  `docs/test-specs/phase-5/sql-attributes.md` ("SQL_ATTR_METADATA_ID semantics"):
  under `SQL_TRUE`, `%` in a `SQL_TRUE` identifier argument is literal, so
  `SQLTables("%", "", "")` does not enumerate and returns zero rows from the
  fixture catalog; `SQL_ALL_TABLE_TYPES`/`TableType` is a value list and is
  unaffected; the Power BI schema-level empty-string divergence applies only
  under `SQL_FALSE`. No capture or driver behavior blocks on it; the architect
  may confirm or overturn the resolution.
- PR: #962
- Resolved (2026-12-24, sql-attr-metadata-id-async-adr-closeout): the architect
  confirmed the recorded flex resolution on 2026-12-24: under `SQL_TRUE`, `%`
  in an identifier argument is literal, so `SQLTables("%", "", "")` returns
  zero rows; `TableType`/`SQL_ALL_TABLE_TYPES` is unaffected; Power BI schema
  enumeration applies only under `SQL_FALSE`. Proved by the existing
  host/mock tests
  `sdk/abi-tests/tests/catalog_tables_columns.rs::tables_metadata_id_true_all_catalogs_literal`,
  `::tables_metadata_id_true_table_type_unaffected`,
  `test-harness/src/bin/mock_sidecar/handlers/catalog.rs::tables_metadata_id_true_disables_special_enumerations`,
  and `test-harness/tests/statement_tables.rs::tables_metadata_id_true_all_catalogs_literal`,
  `::tables_metadata_id_true_table_type_unaffected`, and
  `::tables_metadata_id_schema_enumeration_false_only`; the deferred pointer
  was removed from the phase-5 spec.
