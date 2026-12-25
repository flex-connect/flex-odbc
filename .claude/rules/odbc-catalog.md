---
paths:
  - "sdk/src/odbc/ffi/catalog.rs"
  - "sdk/src/odbc/ffi/statement/catalog.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/result_set.rs"
  - "sdk/abi-tests/tests/catalog_tables_columns.rs"
  - "sdk/abi-tests/tests/catalog_procedures_privileges.rs"
  - "docs/test-specs/phase-4/**"
  - "docs/test-specs/phase-4/**/*"
  - "tools/sqlserver-baseline/Scenarios/TablesScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ColumnsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/PrimaryKeysScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ForeignKeysScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/StatisticsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/SpecialColumnsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ProceduresScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ProcedureColumnsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/TablePrivilegesScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ColumnPrivilegesScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/MetadataScenarios.cs"
---

## ODBC catalog functions

- `SQLTables` is sidecar-backed: the host forwards the four filters verbatim in
  a `get_tables` request and the backend owns the catalog and the
  pattern/value-list semantics (a null filter is unconstrained, a zero-length
  filter matches only the empty string, `%`/`_` are wildcards, and `TableType`
  is a comma-separated list with an empty list applying no restriction). A null
  filter pointer is the unconstrained filter; a non-negative length (or
  `SQL_NTS`) reads that text in the active code page, and any other negative
  length is `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000` before
  any state change, and a stale handle or disconnected connection is
  `SQL_INVALID_HANDLE`. A successful call installs the reply's five-column
  `Result` and first `Page` with the execute row-count rule, clears any prepared
  state (a following `SQLExecute` is `HY010`), and later pages are fetched
  through the existing `fetch` request keyed by
  `(connection_id, statement_id)`. A sidecar rejection is mapped from the
  operation reply, an unexpected response is `HY000`, and a transport failure
  is `08S01` with the sidecar shut down. `SQLTablesW` mirrors it at the
  boundary: the four name pointers are UTF-16LE and `NameLength1..4` count
  `SQLWCHAR` units, a null pointer is unconstrained (its length is ignored),
  `""` matches only the empty name, and a negative length other than `SQL_NTS`
  is `HY090`; the open-cursor `24000` gate precedes the filter reads.
- `SQLColumns` is sidecar-backed like `SQLTables`: the host forwards the four
  filters (a literal `CatalogName` and pattern `SchemaName`/`TableName`/
  `ColumnName`) verbatim in a `get_columns` request and the backend owns the
  catalog and pattern semantics. A null filter pointer is unconstrained; a
  non-negative length (or `SQL_NTS`) reads that text in the active code page,
  and any other negative length is `SQL_ERROR`/`HY090`. An open cursor is
  `SQL_ERROR`/`24000` before any state change, and a stale handle or
  disconnected connection is `SQL_INVALID_HANDLE`. A successful call installs
  the reply's eighteen reference columns (`TABLE_CAT` through `IS_NULLABLE`)
  and first `Page` with the execute row-count rule, clears any prepared state
  (a following `SQLExecute` is `HY010`), and later pages use the existing
  `fetch` keyed by `(connection_id, statement_id)`. A sidecar rejection is
  mapped from the operation reply, an unexpected response is `HY000`, and a
  transport failure is `08S01` with the sidecar shut down. `SQLColumnsW`
  mirrors it at the boundary: the four name pointers are UTF-16LE and
  `NameLength1..4` count `SQLWCHAR` units; `CatalogName` is a literal value
  while `SchemaName`/`TableName`/`ColumnName` are string search patterns; a null
  pointer is unconstrained (its length is ignored), `""` matches only the empty
  name, and a negative length other than `SQL_NTS` is `HY090`; the open-cursor
  `24000` gate precedes the filter reads. Both forms install the same
  eighteen-column result set.
- `SQLPrimaryKeys` is sidecar-backed like `SQLTables`/`SQLColumns`: the host
  forwards the three filters verbatim in a `get_primary_keys` request and the
  backend owns the catalog. All three names are **literal value arguments**,
  not search patterns, so `%` and `_` match themselves. `CatalogName` and
  `SchemaName` are proto3 `optional` strings (a null pointer is unconstrained;
  a zero-length string denotes a table with no catalog/schema); `TableName` is
  required, so a null pointer is `SQL_ERROR`/`HY009` and the wire field is a
  plain string. The filters are read left to right; a negative length other
  than `SQL_NTS` is `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000`
  before any state change, and a stale handle or disconnected connection is
  `SQL_INVALID_HANDLE`. A successful call installs the reply's six reference
  columns (`TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`, `COLUMN_NAME`,
  `KEY_SEQ`, `PK_NAME`) and first `Page` with the execute row-count rule,
  clears any prepared state (a following `SQLExecute` is `HY010`), and later
  pages use the existing `fetch` keyed by `(connection_id, statement_id)`. A
  sidecar rejection is mapped from the operation reply, an unexpected response
  is `HY000`, and a transport failure is `08S01` with the sidecar shut down.
  `SQLPrimaryKeysW` mirrors the ANSI form at the boundary and installs the same
  six-column result set.
- `SQLForeignKeys`, `SQLStatistics`, `SQLSpecialColumns`, `SQLProcedures`,
  `SQLProcedureColumns`, `SQLTablePrivileges`, and `SQLColumnPrivileges` are
  sidecar-backed like `SQLTables`: the host forwards their filters verbatim in
  their request messages (literal-value versus search-pattern semantics, the
  special-column scope and nullability arguments, and the statistics unique
  flag are owned by the backend as the reference defines), plus `max_rows` for
  the first page. An open cursor is `SQL_ERROR`/`24000` before any state
  change, and a stale or disconnected handle is `SQL_INVALID_HANDLE`. A
  successful call installs the reply's reference columns and first `Page` with
  the execute row-count rule, clears any prepared state (a following
  `SQLExecute` is `HY010`), and later pages use the existing `fetch` keyed by
  `(connection_id, statement_id)`. A sidecar rejection is mapped from the
  operation reply, an unexpected response is `HY000`, and a transport failure
  is `08S01` with the sidecar shut down. Each function's ANSI and wide forms
  install the same result set; see `docs/developer/conformance-matrix.md` for
  the per-function column lists.
