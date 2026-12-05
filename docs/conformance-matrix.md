# Conformance matrix: the 64 exports

Compiled from `.claude/rules/odbc-behavior.md`, the per-function specs in
`docs/test-specs/`, the captured baselines in `test-data/expected/`, and the
test inventory at the time of writing. It records what the host implements and
the direct-FFI or harness test that asserts it; it is not a second copy of the
reference.

Legend:

- **ABI** — `sdk/abi-tests/tests/exports.rs` loads the built DLL.
- **SDK** — `test-harness/tests/` against the mock sidecar.
- **Replay** — `test-data/expected/function-baselines.json` scenarios.
- **Query** — `test-data/expected/query-baselines.json` cases.
- **Sample** — `samples/*` unit tests and the cross-implementation harness.

A row that names only Replay relies on captured scenarios rather than a
dedicated argument test. A Replay wildcard can include a scenario recorded in
`PENDING_REPLAY` (`set_env_attr_invalid_attribute`, `connect_empty_connection_string`,
`diag_rec_iteration`); the row does not claim those as verified.

| Export | Host-verified behavior | Test of record |
|---|---|---|
| `SQLAllocHandle` | Env spawns the sidecar; STMT/DESC need an open connection (`08003`); null output guarded | ABI `allocates_sets_env_attr_and_frees_through_the_dll`; SDK `process_lifecycle`, `descriptor_handles`, each `statement_*` `connect` helper; Replay `alloc_*` |
| `SQLFreeHandle` | ENV sends `free_env` and reaps; STMT sends best-effort `free_stmt`; live children `HY010`; stale token `SQL_INVALID_HANDLE` | ABI `allocates_...`, `descriptor_handles_follow_the_captured_states`; SDK `statement_free`, `process_lifecycle`; Replay `free_*` |
| `SQLAllocEnv` / `SQLAllocConnect` | ODBC 2.x wrappers mapped to `SQLAllocHandle` | SDK `process_lifecycle`; ABI `exports_all_entrypoints` |
| `SQLFreeEnv` / `SQLFreeConnect` | ODBC 2.x wrappers mapped to `SQLFreeHandle` | SDK `process_lifecycle` |
| `SQLSetEnvAttr` | Unknown attribute `HY092`; bad value `HY024`; set too late `HY010` | ABI `allocates_...`; unit `env.rs`; Replay `set_env_attr_*` |
| `SQLConnect` | Empty DSN `IM002` | SDK `process_lifecycle`, `run_ok_path` |
| `SQLConnectW` | Wide form of `SQLConnect`: UTF-16LE `ServerName`/`UserName`/`Authentication`, `SQLWCHAR`-counted `NameLength1`/`NameLength2`/`NameLength3`, the same `DSN`/`UID`/`PWD` build and quoting, no output arguments; shares `IM002`/`HY090`/`08002`/`08001`. Reference-derived; no capture exists | ABI `connect_w_through_the_dll`; unit `strings.rs::wide_*` |
| `SQLDriverConnect` | Empty connection string `08001`; reconnect while open `08002`; ANSI/UTF-8 round trip; truncation `01004`; transport failure `08001` | SDK `process_lifecycle`; ABI `allocates_...`; Replay `connect_*` |
| `SQLDriverConnectW` | Wide form of `SQLDriverConnect`: UTF-16LE input and echo, `SQLWCHAR`-counted `StringLength1`/`BufferLength`/`StringLength2Ptr`, pair-safe truncation `01004`; shares `08001`/`08002`/`HY090`/`08S01`/`SQL_INVALID_HANDLE`; a negative output length is `SQL_ERROR` with no diagnostic (ANSI parity). Reference-derived; no capture exists | ABI `driver_connect_w_through_the_dll`; unit `strings.rs::wide_*` |
| `SQLDisconnect` | Closed `08003`; invalidates live statements and explicit descriptors (D1) | SDK `process_lifecycle`, `descriptor_handles`; ABI `row_count_through_the_dll`, `close_cursor_...`; Replay `disconnect_*` |
| `SQLPrepare` | Null text `HY009`; bad length `HY090`; open cursor `24000`; transport `08S01`; installs the IRD, keeps ARD | SDK `statement_prepare`; ABI `prepare_through_the_dll`; Replay `prepare_*` |
| `SQLExecDirect` | Null text `HY009`; bad length `HY090`; sidecar rejection mapped; transport `08S01` | SDK `statement_exec_direct`; ABI path via `execute`; Replay `exec_direct_*` |
| `SQLExecDirectW` | Wide form of `SQLExecDirect`: UTF-16LE `StatementText`, `SQLWCHAR`-counted `TextLength`, null text `HY009` (checked before the length), bad length `HY090`, the shared sidecar mapping/`08S01`, an open cursor replaced rather than `24000`, no output arguments. Reference-derived; no capture exists | ABI `exec_direct_w_through_the_dll`; unit `strings.rs::wide_*` |
| `SQLPrepareW` | Wide form of `SQLPrepare`: UTF-16LE `StatementText`, `SQLWCHAR`-counted `TextLength`, null text `HY009` (checked before the length), bad length `HY090`, an open cursor `24000` before any request (unlike `SQLExecDirect`), the IRD installed with no cursor and no row count while the ARD is kept, the shared sidecar mapping/`08S01`, no output arguments. Reference-derived; no capture exists | ABI `prepare_w_through_the_dll`; unit `strings.rs::wide_*` |
| `SQLExecute` | Unprepared `HY010`; open cursor `24000`; re-executable after close; transport `08S01` | SDK `statement_execute`; ABI `execute_through_the_dll`; Replay `execute_*`, `double_execute_after_prepare` |
| `SQLFreeStmt` | Unknown option `HY092`; `SQL_CLOSE` discards the cursor; `SQL_UNBIND`/`SQL_RESET_PARAMS` clear the ARD/APD; `SQL_DROP` frees the handle | SDK `statement_free_stmt`; ABI `allocates_sets_env_attr_and_frees_through_the_dll`; Replay `free_stmt_*` |
| `SQLCloseCursor` | No cursor `24000`; prepared state preserved; host-local | ABI `close_cursor_follows_the_captured_states`; Replay `close_cursor_*` |
| `SQLSetCursorName` | Host-local; the name is stored on the statement, survives prepare/execute/cursor close until the statement is freed, and a rename replaces it; an executed or cursor-positioned statement is `24000`; an empty name, a `SQLCUR`/`SQL_CUR` prefix, or a name over 128 characters is `34000` (never truncation); a duplicate across live statements of the connection is `3C000` (bare names ASCII case-insensitive); a null `CursorName` is `HY009`; a negative `NameLength` other than `SQL_NTS` is `HY090`; stale or disconnected handles are `SQL_INVALID_HANDLE` | ABI `set_cursor_name_through_the_dll`; Replay `set_cursor_name_*` (the `dm` empty/null/negative/executed/positioned scenarios are direct-tier only) |
| `SQLSetCursorNameW` | Wide form of `SQLSetCursorName`: UTF-16LE `CursorName`, `SQLWCHAR`-counted `NameLength` (an explicit count selects a unit prefix), the 128-**unit** maximum (a non-BMP surrogate pair is two units, so 127 code points are admitted; 129 units are `34000`, never truncation), duplicate comparison over the UTF-16 sequence (bare names ASCII case-insensitive), the reserved prefixes, `HY009`/`HY090`, the `24000` state rule, and the same `SQL_INVALID_HANDLE` handling. Captured through the Driver Manager; the state/null/length/handle scenarios are direct-tier only | ABI `set_cursor_name_w_through_the_dll`; Replay `set_cursor_name_w_*` (the `dm` empty/null/negative/executed/positioned scenarios are direct-tier only) |
| `SQLGetCursorName` | Host-local; reports the `SQLSetCursorName` name or the statement's generated `SQL_CUR`-prefixed default; `NameLengthPtr` is the untruncated character count; a null `CursorName` writes no text and succeeds; `BufferLength` 0/1 and a short buffer are `SQL_SUCCESS_WITH_INFO`/`01004`, an exact fit is `SQL_SUCCESS`; a negative `BufferLength` (including `SQL_NTS`) is `HY090`; stale or disconnected handles are `SQL_INVALID_HANDLE`; ANSI text is in the active code page and truncation never splits an encoded character | Unit `statement.rs`; ABI `get_cursor_name_through_the_dll`; Replay `get_cursor_name_*` (the `dm` null/stale/negative/NTS scenarios are direct-tier only) |
| `SQLGetCursorNameW` | Wide form of `SQLGetCursorName`: UTF-16LE `CursorName` and `SQLWCHAR`-counted `BufferLength`/`NameLengthPtr` (the untruncated unit count), reading the same stored or generated `SQL_CUR`-prefixed name; `BufferLength` 0/1 and a short buffer are `SQL_SUCCESS_WITH_INFO`/`01004`, an exact fit is `SQL_SUCCESS`, and truncation follows the captured unit-boundary rule (a straddling surrogate pair is split); a null `CursorName` writes no text and succeeds; a negative `BufferLength` is `HY090`; stale or disconnected handles are `SQL_INVALID_HANDLE` | ABI `get_cursor_name_w_through_the_dll`; Replay `get_cursor_name_w_*` (the `dm` null/stale/negative/NTS scenarios are direct-tier only) |
| `SQLCancel` | Statement form of `SQLCancelHandle`: a valid `SQL_HANDLE_ENV`/`SQL_HANDLE_DESC` handle is `HY092`, while a null, freed, unknown, or mismatched handle is `SQL_INVALID_HANDLE`; an idle handle or no matching operation is `SQL_SUCCESS` with no frame; a matching operation in flight without advertised support is `HYC00` (no frame); with support an advisory `SQL_SUCCESS` until sidecar workers can interrupt | ABI `allocates_sets_env_attr_and_frees_through_the_dll`; unit `sidecar.rs` (cancel plan, routing, deadline) |
| `SQLCancelHandle` | `SQL_HANDLE_DBC` targets the in-flight request for the connection and `SQL_HANDLE_STMT` the statement; no matching operation is `SQL_SUCCESS` without a frame; a valid ENV/DESC handle is `HY092` and an invalid/mismatched one is `SQL_INVALID_HANDLE`; an in-flight operation without advertised `supports_cancel` is `HYC00` without a frame; with support it writes `CancelRequest` out of band (one control slot; a concurrent cancel is advisory success) and maps `CancelResponse.success` to `SQL_SUCCESS`, a transport failure or missed acknowledgement to `08001` (killing the sidecar) | ABI `allocates_sets_env_attr_and_frees_through_the_dll`, `get_functions_through_the_dll`; unit `sidecar.rs` (cancel plan, routing, deadline) |
| `SQLFetch` | No cursor `HY010`; end `SQL_NO_DATA`; bound NULL without indicator `22002`; truncation `01004`; lazy page fetch; transport `08S01` | SDK `statement_fetch`, `statement_bind_col`; ABI `row_count_through_the_dll`; Replay `fetch_*` |
| `SQLBindCol` | Column `07009`; unknown C type `HY003`; negative length `HY090`; deferred targets `HYC00`; count/rebind rules | SDK `statement_bind_col`; ABI `bind_col_through_the_dll`; Replay `bind_col_*` |
| `SQLBindParameter` | Number below 1 `07009`; output/streamed kinds `HYC00`; bad kind `HY105`; C type `HY003`; SQL type `HY004`; null indicator `HY009`; negative length `HY090`; size/digits `HY104`; execution snapshots the APD and converts to the bound SQL type (deferred `HYC00`, no defined pair `07006`, non-literal `22018`, truncation `22001`, range `22003`, default `07S01`) | SDK `statement_bind_parameter`, `statement_parameter_execution`; ABI `bind_parameter_through_the_dll` |
| `SQLGetData` | State `24000`/`HY010`; column `07009`; target `HY003`/`HYC00`/`07006`; range `22003`/`01S07`; truncation `01004`; buffer `HY090`, null target `HY009`; per-(column, type) read state; a NULL cell consumes the read | SDK `statement_get_data`; ABI `get_data_c_targets_through_the_dll`; Replay `get_data_*` |
| `SQLNumParams` | `HY010` before a successful prepare; reports the prepared text's `?` marker count (literals, identifiers, and comments skipped) | SDK `statement_bind_parameter`; ABI `bind_parameter_through_the_dll` |
| `SQLDescribeParam` | `HY010` before prepare; `07009` below 1 and past the markers; sidecar states; malformed record `HY000`; transport `08S01` | SDK `statement_bind_parameter::describe_param_*`; ABI `bind_parameter_through_the_dll`; SDK `run_ok_path` against the mock and the CSV samples |
| `SQLNumResultCols` | `HY010` when neither prepared nor executed; prepared IRD restored after cursor close; null pointer guarded | SDK `statement_num_result_cols`; ABI `num_result_cols_through_the_dll`; Replay `num_result_cols_*` |
| `SQLDescribeCol` | `HY010`; non-query `07005`; column `07009`; negative length `HY090`; truncation `01004`; null name guarded | SDK `statement_describe_col`; ABI `describe_col_through_the_dll`; Replay `describe_col_*` |
| `SQLDescribeColW` | Wide form of `SQLDescribeCol`: UTF-16LE `ColumnName`, `SQLWCHAR`-counted `BufferLength`/`NameLengthPtr` (the full untruncated unit count), `ColumnSizePtr` staying a character count, pair-safe truncation with `SQL_SUCCESS_WITH_INFO`/`01004`, the same `HY010`/`07005`/`07009`/`HY090` order, and null name/null output-pointer guards. Reference-derived; no capture exists | ABI `describe_col_w_through_the_dll`; unit `strings.rs::wide_*` |
| `SQLColAttribute` | `HY010`; non-query `07005`; column `07009`; unknown field `HY091`; negative length `HY090`; truncation `01004` | SDK `statement_col_attribute`; ABI `col_attribute_through_the_dll`; Replay `col_attribute_*` |
| `SQLColAttributeW` | Wide form of `SQLColAttribute`: UTF-16LE `CharacterAttributePtr`, **byte-counted even** `BufferLength` and byte `StringLengthPtr` (22 for `customer_id`; unlike `SQLDescribeColW`'s unit rule), numeric fields (including `SQL_DESC_COUNT`) ignoring the character arguments, pair-safe truncation with `SQL_SUCCESS_WITH_INFO`/`01004`, `HY010`/`07005`/`07009`/`HY091`/`HY090`, and null guards. Reference-derived; no capture exists | ABI `col_attribute_w_through_the_dll`; unit `strings.rs::wide_*` |
| `SQLRowCount` | `HY010` without a successful execute; cached count rules; null pointer guarded | SDK `statement_row_count`; ABI `row_count_through_the_dll`; Replay `row_count_*` |
| `SQLGetInfo` | Host-local values plus sidecar `DBMS_NAME`/`DBMS_VER`; other types `HYC00`; `08003`; `HY090`; `01004`; `08S01`; malformed `HY000` | SDK `connection_get_info`; ABI `get_info_through_the_dll`; Replay `get_info_*` |
| `SQLGetInfoW` | Wide form of `SQLGetInfo`: UTF-16LE character values, **byte-counted even** `BufferLength` and byte `StringLengthPtr` (26 for `SQL_DRIVER_NAME`, 40 for `SQL_DBMS_NAME`), numeric values (`SQLUSMALLINT` 2 / `SQLUINTEGER` 4) keeping the ANSI ABI and ignoring `BufferLength`, `HY090` for a negative/odd character buffer with a non-null pointer, pair-safe truncation with `SQL_SUCCESS_WITH_INFO` and a posted `01004`, `HYC00`, `08003`, `08S01`, and malformed `HY000`. Reference-derived; no capture exists | ABI `get_info_w_through_the_dll`; unit `strings.rs::wide_byte_counted_*` |
| `SQLNativeSql` | Host-local passthrough: returns the input ANSI text unchanged (the driver has no parser/rewriter and no sidecar dialect contract); `SQL_NTS` or an explicit non-negative `TextLength1` selects the text; a null `OutStatementText` reports the untruncated length and succeeds (even with a negative `BufferLength`); otherwise at most `BufferLength - 1` bytes plus a NUL are copied, and a buffer whose untruncated length is at least `BufferLength` (including 0) warns `01004`; `08003` before/after connect, null input `HY009`, negative `TextLength1` other than `SQL_NTS` or a negative `BufferLength` with a non-null output `HY090`, stale/null handle `SQL_INVALID_HANDLE` | ABI `native_sql_through_the_dll`; Replay `native_sql_*` (the `dm` scenarios are direct-tier only) |
| `SQLNativeSqlW` | Wide form of `SQLNativeSql`: the same host-local passthrough with UTF-16LE `InStatementText`/`OutStatementText`, `TextLength1`/`BufferLength`/`TextLength2Ptr` counted in `SQLWCHAR` (16-bit) units; `SQL_NTS` or an explicit unit prefix selects the text; a null output reports the untruncated unit count and succeeds (even with a negative `BufferLength`); otherwise at most `BufferLength - 1` units plus a NUL are copied, and a buffer whose untruncated length is at least `BufferLength` (including 0) warns `01004`; the copy follows the captured unit boundary even when it splits a surrogate pair; `08003`/`HY009`/`HY090`/`SQL_INVALID_HANDLE` mirror the ANSI form | ABI `native_sql_w_through_the_dll`; Replay `native_sql_w_*` (the `dm` scenarios are direct-tier only) |
| `SQLGetFunctions` | Undefined id `HY095`; unconnected `HY010`; both bitmap shapes; null pointer guarded | SDK `connection_get_functions`; ABI `get_functions_through_the_dll`; Replay `get_functions_*` |
| `SQLGetTypeInfo` | Invalid type `HY004`; open cursor `24000`; seven basic types and the 19 reference columns | SDK `statement_get_type_info`; ABI `get_type_info_through_the_dll`; Replay `get_type_info_*` |
| `SQLGetTypeInfoW` | Wide form of `SQLGetTypeInfo`: no wide arguments (identical `(SQLHSTMT, SQLSMALLINT)` signature), the identical 19-column result set with `SQL_VARCHAR` character columns, the `SQL_ALL_TYPES` seven rows in `DATA_TYPE` order (`-9, -7, 3, 4, 8, 12, 93`), a valid-unsupported type as the same 19 columns with zero rows and row count 0, `HY004` for an invalid type with the statement unchanged, the open-cursor `24000` gate before type validation, the cleared prepared state (`SQLExecute` -> `HY010`), the execute row-count rule, and wide access via `SQL_C_WCHAR` in `SQLGetData`. Reference-derived; no capture exists | ABI `get_type_info_w_through_the_dll` |
| `SQLTables` | Negative filter length `HY090`; open cursor `24000`; verbatim filters; sidecar mapping; `08S01` | SDK `statement_tables`; ABI `tables_through_the_dll`; Replay `sql_tables_*` |
| `SQLTablesW` | Wide form of `SQLTables`: UTF-16LE filters, `SQLWCHAR`-counted `NameLength1..4` (`c%` with length 2 is a wildcard, not the literal `c`), a null pointer as the unconstrained filter with its length ignored and `""` matching only the empty name, a negative length other than `SQL_NTS` as `HY090` with no `get_tables` frame, the open-cursor `24000` gate before the filter reads, the identical five-column result set, and the inherited `HYT00`/`HY000`/`08S01` mapping. Reference-derived; no capture exists | ABI `tables_w_through_the_dll`; unit `strings.rs::wide_*` |
| `SQLColumns` | Same argument rules as `SQLTables`; eighteen reference columns | SDK `statement_columns`; ABI `columns_through_the_dll`; Replay `sql_columns_*` |
| `SQLColumnsW` | Wide form of `SQLColumns`: UTF-16LE filters, `SQLWCHAR`-counted `NameLength1..4` (`c%` with length 2 is a wildcard, not the literal `c`), a literal `CatalogName` and pattern `SchemaName`/`TableName`/`ColumnName`, a null pointer as the unconstrained filter with its length ignored and `""` matching only the empty name, a negative length other than `SQL_NTS` as `HY090` with no `get_columns` frame, the open-cursor `24000` gate before the length checks, the identical eighteen-column result set, and the inherited `HYT00`/`HY000`/`08S01` mapping. Reference-derived; no capture exists | ABI `columns_w_through_the_dll`; unit `strings.rs::wide_*` |
| `SQLPrimaryKeys` | `TableName` is required (null `HY009`), the catalog/schema null pointer is unconstrained, a negative filter length other than `SQL_NTS` is `HY090`, all three names are literal values (`c%` matches no table), an open cursor is `24000` before any state change, a successful call clears prepared state, the six reference columns (`TABLE_CAT` through `PK_NAME`), and the `HYT00`/`HY000`/`08S01` mappings | SDK `function_baseline_replay` (`sql_primary_keys_*`); ABI `primary_keys_through_the_dll` |
| `SQLPrimaryKeysW` | UTF-16LE filters; `NameLength1..3` count `SQLWCHAR` units; all three names are literal values (never patterns); a null catalog/schema is the unconstrained filter (`""` denotes the empty catalog/schema); a null `TableName` is `HY009`; a negative length other than `SQL_NTS` on a non-null pointer is `HY090`; an open cursor is `24000` before the filter reads and the required check; the identical six-column result set; and the inherited `HYT00`/`HY000`/`08S01` mappings. Reference-derived | ABI `primary_keys_w_through_the_dll` |
| `SQLForeignKeys` | Both `PKTableName` and `FKTableName` null is `HY009`; a null catalog/schema is unconstrained; a negative filter length other than `SQL_NTS` on a non-null pointer is `HY090`; all six names are literal values (never patterns); an open cursor is `24000` before any state change; a successful call clears prepared state; the fourteen reference columns (`PKTABLE_CAT` through `DEFERRABILITY`); and the inherited `HYT00`/`HY000`/`08S01` mappings | SDK `statement_foreign_keys`, `function_baseline_replay` (`sql_foreign_keys_*`); ABI `exports_all_entrypoints` |
| `SQLForeignKeysW` | UTF-16LE filters; `NameLength1..6` count `SQLWCHAR` units; all six names are literal values (never patterns); both table names null is `HY009` and a single null table is the mode selector (a null catalog/schema is unconstrained; `""` denotes the empty catalog/schema/table); a negative length other than `SQL_NTS` on a non-null pointer is `HY090`; the open-cursor `24000` gate precedes the filter reads and the both-null check; the identical fourteen-column result set; and the inherited `HYT00`/`HY000`/`08S01` mappings. Reference-derived | ABI `foreign_keys_w_through_the_dll` |
| `SQLGetDiagRec` | Record below 1 `SQL_ERROR`; `SQL_NO_DATA` past the end; truncation returns `SQL_SUCCESS_WITH_INFO` with no diagnostic record; negative length `SQL_ERROR` | Unit `diagnostics.rs::diag_rec_rejects_record_zero`; SDK `process_lifecycle`, every `expect_sqlstate` helper; ABI `diagnostic_state`; Replay `diag_rec_*` |
| `SQLGetDiagRecW` | Wide form of `SQLGetDiagRec`: UTF-16LE `SqlState`/`MessageText`, `SQLWCHAR`-counted `BufferLength`/`TextLengthPtr`, a fixed 6-unit state buffer, pair-safe truncation with `SQL_SUCCESS_WITH_INFO` and **no posted `01004`** (the function does not post for itself), `SQL_ERROR` for record below 1 and negative `BufferLength`, `SQL_NO_DATA` past the end, and `SQL_INVALID_HANDLE`; null output pointers are independently tolerated. Reference-derived; no capture exists | ABI `get_diag_rec_w_through_the_dll`; unit `strings.rs::wide_*` |
| `SQLGetDiagField` | Record count (`SQL_DIAG_NUMBER`); state/message fields; truncation returns `SQL_SUCCESS_WITH_INFO` with no diagnostic record; invalid buffer length `SQL_ERROR` | Unit `diagnostics.rs::diag_field_reads_number_state_and_message` |
| `SQLGetDiagFieldW` | Wide form of `SQLGetDiagField`: UTF-16LE `SQLSTATE`/`MESSAGE_TEXT`, **byte-counted even** `BufferLength` and byte `StringLengthPtr` (10 for `SQLSTATE`, 2 x units for a message; unlike `SQLGetDiagRecW`'s unit rule), header fields (`NUMBER`/`RETURNCODE`) ignoring `RecNumber` and `BufferLength`, pair-safe truncation with `SQL_SUCCESS_WITH_INFO` and **no posted `01004`**, `SQL_ERROR` for record below 1, negative/odd character length, and an unknown identifier, `SQL_NO_DATA` past the end, and `SQL_INVALID_HANDLE`; null character pointers tolerated, null integer pointers `SQL_ERROR`. Reference-derived; no capture exists | ABI `get_diag_field_w_through_the_dll`; unit `strings.rs::wide_byte_counted_*` |
| `SQLSetStmtAttr` | Host-local; `SQL_ATTR_MAX_ROWS` honored; unimplemented values substituted (`01S02`) or rejected `HYC00`; cursor-open gates `24000`/`HY011`; unknown `HY092`; illegal `HY024`; null output guarded | SDK `statement_attributes`; ABI `attributes_through_the_dll` |
| `SQLGetStmtAttr` | Reads back the stored or substituted value; `SQL_ATTR_ROW_NUMBER` read-only and 0 before a row is positioned (reference `24000`, deferred); null output guarded | SDK `statement_attributes`; ABI `attributes_through_the_dll` |
| `SQLSetConnectAttr` | Host-local; access mode/timeouts/quiet mode recorded; packet size only before connect (`HY011`); catalog pending `24000`; fixed-value attributes reject other values `HYC00`; unknown `HY092`; illegal `HY024` | SDK `connection_attributes`; ABI `attributes_through_the_dll` |
| `SQLGetConnectAttr` | Reads back; unset catalog `SQL_NO_DATA`; connection-dead reflects open/closed; auto IPD reports 0; null output guarded | SDK `connection_attributes`; ABI `attributes_through_the_dll` |
| `SQLSetConnectAttrW` | Wide form of `SQLSetConnectAttr`: only `SQL_ATTR_CURRENT_CATALOG` is character-valued; its `ValuePtr` is UTF-16LE and `StringLength` counts **bytes** (`SQL_NTS` scans, a negative non-NTS length or an odd non-negative byte count is `HY090`; the odd rule is a documented reference gap), a null pointer is `HY009`, pending-result `24000` and packet-size `HY011` run before the value check; integer attributes keep the ANSI behavior and width. Reference-derived; no capture exists | ABI `wide_attributes_through_the_dll` |
| `SQLGetConnectAttrW` | Wide form of `SQLGetConnectAttr`: the catalog is UTF-16LE with **byte-counted even** `BufferLength` and byte `StringLengthPtr`, negative or odd buffer `HY090`, pair-safe truncation `SQL_SUCCESS_WITH_INFO`/`01004`, unset catalog `SQL_NO_DATA` before the buffer checks, and a null `ValuePtr` writing no text but still reporting the byte count; integer attributes ignore `BufferLength`. Reference-derived; no capture exists | ABI `wide_attributes_through_the_dll` |
| `SQLSetStmtAttrW` | Behaviorally identical to `SQLSetStmtAttr`: every accepted statement attribute is integer or pointer, so `StringLength` is ignored and the same `24000`/`HY011` gates, `01S02` substitution, and `HY024`/`HYC00`/`HY092` map apply. Reference-derived; no capture exists | ABI `wide_attributes_through_the_dll` |
| `SQLGetStmtAttrW` | Behaviorally identical to `SQLGetStmtAttr`: integer output at the ANSI width, `BufferLength`/`StringLengthPtr` unused, `SQL_ATTR_ROW_NUMBER` live and read-only, and the same `HY092`/`HYC00` map. Reference-derived; no capture exists | ABI `wide_attributes_through_the_dll` |

## Reference cross-check

The rules were derived function by function from the Microsoft ODBC
Programmer's Reference and are the normative summary. The following places
differ from a strict reading or are not exercised by a capture; each is in
`docs/deferred.md` with its reason:

- `SQLGetInfo` answers `HYC00` for every unimplemented InfoType; the reference's
  driver-optional table would let some return defaults (`HY096` is unused).
- `SQLSetEnvAttr` returns `HY092` where two captures recorded `HY011`; the
  difference is recorded, not changed.
- `SQLDriverConnect` maps a sidecar transport failure to `08001`; the reference
  reserves `08S01` for a link failure that occurs before completion.
- `SQLDriverConnect` with an empty connection string returns `08001`; one
  capture recorded `IM002`.
- `SQLDescribeParam` after `SQLExecDirect` is `HY010`; the reference permits it.
- `SQLFetch` returns `HY010` for a successfully executed statement with no
  result set; the reference returns `24000` for that state (no capture yet, see
  `docs/deferred.md`).
- `SQLGetStmtAttr` reports `SQL_ATTR_ROW_NUMBER` as `SQL_SUCCESS` with 0 before
  a row is positioned; the reference returns `24000` when the cursor is not
  open or is positioned outside the result set (see `docs/deferred.md`).
- Parameter conversions outside the implemented matrix (character-to-timestamp
  or character-to-decimal, approximate-to-decimal, date/time targets,
  data-at-execution) are `HYC00`.
- Catalog replies that are malformed but successful are not yet hardened to
  `HY000`.
- The remaining wide (`SQL...W`) entrypoints and `SQL_C_WCHAR` in `SQLBindCol`
  are Phase 5; twenty-one wide entrypoints — `SQLDriverConnectW`, `SQLConnectW`,
  `SQLExecDirectW`, `SQLPrepareW`, `SQLGetDiagRecW`, `SQLDescribeColW`,
  `SQLColAttributeW`, `SQLGetDiagFieldW`, `SQLGetInfoW`, `SQLTablesW`,
  `SQLColumnsW`, `SQLGetTypeInfoW`, `SQLSetConnectAttrW`,
  `SQLGetConnectAttrW`, `SQLSetStmtAttrW`, `SQLGetStmtAttrW`,
  `SQLPrimaryKeysW`, `SQLForeignKeysW`, `SQLSetCursorNameW`,
  `SQLGetCursorNameW`, and `SQLNativeSqlW` — have landed
  (`SQLSetCursorNameW`, `SQLGetCursorNameW`, and `SQLNativeSqlW` are captured;
  the rest are reference-derived
  without a capture). `SQLColAttributeW`, `SQLGetDiagFieldW`,
  `SQLGetInfoW`, and `SQLGetConnectAttrW` count
  `BufferLength`/`StringLengthPtr` in bytes, not `SQLWCHAR` units as
  `SQLDescribeColW`, `SQLGetDiagRecW`, `SQLTablesW`, `SQLColumnsW`,
  `SQLPrimaryKeysW`, `SQLForeignKeysW`, `SQLSetCursorNameW`,
  `SQLGetCursorNameW`, and `SQLNativeSqlW` do;
  `SQLSetConnectAttrW.StringLength` is likewise a byte count.
  `SQLGetTypeInfoW` has no `SQLWCHAR` argument and installs the identical
  `SQL_VARCHAR` result set; Unicode access is a `SQL_C_WCHAR` target.
  `SQLSetStmtAttrW`/`SQLGetStmtAttrW` are behaviorally ANSI because no accepted
  statement attribute is character-valued.

## Adding a row

A new export gets a row here when it lands: the host behavior column comes from
the rule sentence the implementation added, and the test-of-record column names
the direct-FFI test (preferred) or the replay scenario that asserts each state.
Do not mark a row verified by a scenario that sits in `PENDING_REPLAY`.
