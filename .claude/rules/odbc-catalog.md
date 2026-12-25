---
paths:
  - "sdk/src/odbc/info.rs"
  - "sdk/src/odbc/functions.rs"
  - "sdk/src/odbc/type_info.rs"
  - "sdk/src/odbc/ffi/catalog.rs"
  - "sdk/src/odbc/ffi/statement/catalog.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/ffi/statement/**"
  - "sdk/src/odbc/ffi/statement/**/*"
  - "sdk/abi-tests/tests/catalog_tables_columns.rs"
  - "sdk/abi-tests/tests/catalog_type_info.rs"
  - "sdk/abi-tests/tests/catalog_procedures_privileges.rs"
  - "docs/test-specs/**"
  - "docs/test-specs/**/*"
  - "tools/sqlserver-baseline/**"
  - "tools/sqlserver-baseline/**/*"
---

## ODBC catalog and information

- `SQLGetInfo` is connection-scoped. `SQL_DRIVER_NAME` (`"flex_odbc.dll"`),
  `SQL_DRIVER_VER` (the crate version in `##.##.####` form),
  `SQL_DRIVER_ODBC_VER` (`"03.50"`), `SQL_ODBC_VER` (the empty string, the
  reference default for a driver), `SQL_MAX_CONCURRENT_ACTIVITIES` and its
  ODBC 2.0 alias `SQL_ACTIVE_STATEMENTS` (both InfoType 1, `SQLUSMALLINT` 1),
  `SQL_ASYNC_MODE` (`SQL_AM_STATEMENT` 2, `SQLUINTEGER` 4 bytes),
  and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER |
  SQL_GD_BLOCK`, `SQLUINTEGER` 7) are host-local; `SQL_DBMS_NAME` and
  `SQL_DBMS_VER` are forwarded to the sidecar through the `get_info` request.
  `SQL_USER_NAME` (47) is forwarded through `get_info` only when the sidecar
  advertised `HelloResponse.supports_user_name` (ADR 0037): the per-driver
  `SqlGetInfo.SQL_USER_NAME` override is consulted first, then the first
  successful text reply is cached per connection (cleared on disconnect,
  reconnect, and transparent reopen; failures cache nothing), a sidecar
  failure reply (including `HYC00`) is mapped through the reply, a malformed
  success reply is `HY000`, and without the bit the value is the empty-string
  default with no request.
  The ADR 0010 §8 cursor values are host-local but connection-scoped because
  they depend on the sidecar's `supports_static_cursor`, `supports_bookmarks`,
  and `supports_set_pos` bits: `SQL_SCROLL_OPTIONS`, `SQL_SCROLL_CONCURRENCY`
  (adds `SQL_SCCO_LOCK` with positioned updates), `SQL_FETCH_DIRECTION` (adds
  `SQL_FD_FETCH_BOOKMARK` with bookmarks), `SQL_STATIC_SENSITIVITY`,
  `SQL_ROW_UPDATES`, the forward-only and static cursor attribute pairs
  (`SQL_STATIC_CURSOR_ATTRIBUTES1` adds `SQL_CA1_BOOKMARK` with bookmarks,
  `SQL_CA1_POS_POSITION`/`_POS_UPDATE`/`_POS_DELETE`/`_POS_REFRESH`/
  `_LOCK_NO_CHANGE` with positioned updates, `SQL_CA1_BULK_ADD` when effective
  bulk write holds, `SQL_CA1_BULK_UPDATE_BY_BOOKMARK |
  SQL_CA1_BULK_DELETE_BY_BOOKMARK` when effective bulk write and bookmarks
  hold, and `SQL_CA1_BULK_FETCH_BY_BOOKMARK` when effective bulk read and
  bookmarks hold (ADR 0040; no new multirow bit);
  `SQL_STATIC_CURSOR_ATTRIBUTES2`
  adds `SQL_CA2_LOCK_CONCURRENCY` with positioned updates), the
  keyset/dynamic attribute pairs, `SQL_BOOKMARK_PERSISTENCE` (0), and
  `SQL_CURSOR_COMMIT_BEHAVIOR`/`SQL_CURSOR_ROLLBACK_BEHAVIOR`
  (`SQL_CB_PRESERVE`). Every other ODBC 3.5-defined InfoType returns the
  reference default at its named width; ODBC-reserved-undefined values
  (0-999 and 10000-19999) are `HY096`, and an unsupported driver-specific
  value is `HYC00`. An open
  connection is required for sidecar-forwarded and cursor values (`08003`
  before connect or after disconnect; a stale token is `SQL_INVALID_HANDLE`);
  host-owned values are available on an
  allocated-but-never-connected DBC because the Windows DM probes
  `SQL_DRIVER_ODBC_VER` before connect to classify the driver as ODBC 3.x, and
  are `08003` after a later disconnect except `SQL_ODBC_VER`, which stays
  answerable.
  Character output always reports the untruncated ANSI byte count in
  `StringLengthPtr` (even for a null `InfoValuePtr`), copies at most
  `BufferLength - 1` bytes plus a terminator, and is
  `SQL_SUCCESS_WITH_INFO`/`01004` on truncation; `BufferLength` 0 writes no
  text and is `SQL_SUCCESS`. Numeric output ignores `BufferLength` and writes
  the C width the InfoType names. A negative `BufferLength` is `HY090` for
  character output with a non-null `InfoValuePtr`; numeric output and a null
  `InfoValuePtr` ignore it. A transport failure is `08S01` and shuts the
  sidecar down; a malformed reply is `HY000`. The wide form, `SQLGetInfoW`,
  writes character output as UTF-16LE and counts `BufferLength` and
  `StringLengthPtr` in **bytes** (not `SQLWCHAR` units); `BufferLength` must be
  even, and a negative or odd value with a non-null `InfoValuePtr` on a
  character InfoType is `HY090` with nothing written. A null `InfoValuePtr`
  ignores `BufferLength` and still reports the untruncated byte count (26 for
  `SQL_DRIVER_NAME`, 40 for `SQL_DBMS_NAME`). Numeric InfoTypes keep the ANSI
  ABI and ignore `BufferLength`. Truncation keeps `BufferLength - 2` bytes of
  whole units, is pair-safe, and warns `01004`; a zero `BufferLength` writes no
  text and succeeds.
- `SQLGetFunctions` is host-local and sends nothing to the sidecar. The single
  domain table in `sdk/src/odbc/functions.rs` is the SDK-defined `SQL_API_*`
  ids; the supported column is 65 supported ids (93 exported symbols, 30 of
  them wide forms that share ids with their ANSI forms), including the Driver
  Manager's always-supported `SQLDataSources` and `SQLDrivers` and
  `SQL_API_SQLBULKOPERATIONS = 24` (always true, including the ODBC 3.x bitmap
  and the ODBC 2.x `array[24]`). An individual
  `FunctionId` returns `SQL_SUCCESS` with
  `SQL_TRUE`/`SQL_FALSE` (a defined but unimplemented function is `SQL_FALSE`);
  an undefined id is `SQL_ERROR`/`HY095`. `SQL_API_ODBC3_ALL_FUNCTIONS` (999)
  fills the 250-word, 4,000-bit bitmap (`SQL_FUNC_EXISTS` reads word `id >> 4`,
  bit `id & 0xF`), and `SQL_API_ALL_FUNCTIONS` (0) fills the 100-element ODBC
  2.x array indexed directly by id (ids at or above 100 are not representable).
  An allocated but unconnected or disconnected connection is
  `SQL_ERROR`/`HY010`; a stale or null handle is `SQL_INVALID_HANDLE`. A null
  `SupportedPtr` is guarded, writes nothing, and returns `SQL_SUCCESS`.
- `SQLGetTypeInfo` is host-local and sends nothing to the sidecar. It builds the
  host's basic-type catalog in `sdk/src/odbc/type_info.rs`: the reference's 19
  columns (`TYPE_NAME` through `INTERVAL_PRECISION`) and seven basic types in
  `DATA_TYPE` order (`SQL_WVARCHAR` -9, `SQL_BIT` -7, `SQL_DECIMAL` 3,
  `SQL_INTEGER` 4, `SQL_DOUBLE` 8, `SQL_VARCHAR` 12, `SQL_TYPE_TIMESTAMP` 93).
  `SQL_ALL_TYPES` (0) returns every type, one of the seven codes returns its
  row, and a valid ODBC SQL type outside the seven returns the same 19 columns
  with zero rows (`SQL_SUCCESS`); any other value is `SQL_ERROR`/`HY004`. An
  open cursor is `SQL_ERROR`/`24000` before any state change; a stale handle or
  disconnected connection is `SQL_INVALID_HANDLE`. A successful call replaces
  the result and clears any prepared state, so a following `SQLExecute` is
  `HY010`, and installs the catalog IRD and page with the execute row-count rule
  (`-1` for a non-empty page, `0` for an empty one) for `SQLFetch`,
  `SQLGetData`, `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, and
  `SQLRowCount`. The wide form, `SQLGetTypeInfoW`, has the identical
  `(SQLHSTMT, SQLSMALLINT)` signature and no wide arguments, installs the
  identical 19-column result set (the character columns stay `SQL_VARCHAR`),
  and reaches the text through `SQL_C_WCHAR` in `SQLGetData`/`SQLBindCol`.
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
