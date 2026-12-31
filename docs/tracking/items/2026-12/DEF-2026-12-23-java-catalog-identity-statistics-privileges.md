---
id: DEF-2026-12-23-java-catalog-identity-statistics-privileges
kind: def
state: resolved
status_text: resolved (2026-12-24, task sql-attr-metadata-id-async-adr-closeout, PR #962)
title: Java sample `SQLStatistics`/`SQLSpecialColumns`/`SQLTablePrivileges`/`SQLColumnPrivileges` use a catalog-less identity under `SQL_TRUE` while the mock uses `flex_odbc_test`/`dbo`
date: 2026-12-23
track: odbc
order: 15
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLStatistics, SQLSpecialColumns, SQLTablePrivileges, SQLColumnPrivileges (Java sample)
- Task: sql-attr-metadata-id
- Found by: task-reviewer, while reviewing the phase-5 SQL_ATTR_METADATA_ID slice.
- Observed: `samples/java-sample/src/main/java/dev/flexconnect/odbc/model/`
  `StatisticsCatalog`, `SpecialColumnsCatalog`, `TablePrivilegesCatalog`, and
  `ColumnPrivilegesCatalog` use `TableCatalog.identifierMatchesAbsent` for the
  catalog filter under `SQL_TRUE` (and for the schema in statistics and
  special-columns), matching only the empty identifier, while the mock
  sidecar's `filtered_statistics_mode`, `filtered_special_columns_mode`,
  `filtered_table_privileges_mode`, and `filtered_column_privileges_mode`
  match `SAMPLE_CATALOG`/`SAMPLE_SCHEMA` (`flex_odbc_test`/`dbo`). The Java
  catalogs report NULL catalog (statistics and special-columns also NULL
  schema), mirroring their own `SQL_FALSE` model.
- Expected: the reference's identifier rule (`SQL_TRUE` compares the
  catalog/schema identifier case-insensitively) and the phase-5 spec's
  `*_metadata_id_true_*` rows; `docs/test-specs/phase-0/java-catalog-identity.md`
  explicitly keeps statistics, special-columns, table-privileges, and
  column-privileges out of scope with their pre-existing rows.
- Needed: reconcile the Java sample's four catalog identities with the mock
  (either report `flex_odbc_test`/`dbo` and match them under `SQL_TRUE`, or
  record the divergence per catalog); no ODBC entrypoint, host, or replay
  baseline changes. Deferred as a pre-existing Java-sample divergence.
- PR: #962
- Resolved (2026-12-24, sql-attr-metadata-id-async-adr-closeout): the Java
  sample's `StatisticsCatalog`, `SpecialColumnsCatalog`,
  `TablePrivilegesCatalog`, and `ColumnPrivilegesCatalog` now match the catalog
  identifier against `flex_odbc_test` and the schema identifier against `dbo`
  via `TableCatalog.identifierMatches` under `SQL_TRUE`, while keeping the
  mock's row values (NULL catalog/NULL schema in statistics, no catalog/schema
  columns in special columns, NULL catalog + `dbo` schema in privileges) and
  unchanged `SQL_FALSE` behavior. Pinned by `CatalogIdentityTest` and
  `CatalogMetadataIdTest` (phase-0 spec scenarios 32-38); no host, mock, or
  replay baseline changes.
