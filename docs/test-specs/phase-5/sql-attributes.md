# Statement and connection attributes (Phase 5)

## Reference

- [SQLSetStmtAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17)
- [SQLGetStmtAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17)
- [SQLSetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17)
- [SQLGetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetconnectattr-function?view=sql-server-ver17)
- Windows SDK `um/sql.h` and `um/sqlext.h` (10.0.26100.0) — the attribute
  identifiers and their values.

The ANSI entrypoints only; the `...W` forms are still Phase 5.

## Reference digest

`SQLSetStmtAttr` / `SQLSetConnectAttr` return `SQL_SUCCESS`,
`SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`. The SQLSTATEs
this slice can produce, as the reference describes them:

| SQLSTATE | Description |
|---|---|
| 01S02 | The driver could not honor the requested value and substituted a similar one; the call returns `SQL_SUCCESS_WITH_INFO`. |
| 24000 | `SQL_ATTR_CONCURRENCY`, `SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS` was set and the cursor was open, or `SQL_ATTR_CURRENT_CATALOG` was set while a result set was pending. |
| HY009 | A string attribute was set with a null `ValuePtr`. |
| HY011 | The same four cursor-shaping statement attributes were set and the statement was prepared, or `SQL_ATTR_PACKET_SIZE` was set after the connection was opened. |
| HY024 | A discrete-set attribute received a value outside its set. The reference notes the Driver Manager returns `HY024` only for the discrete-set attributes; the driver must verify every other value. |
| HY090 | A string attribute's `StringLength` was negative and not `SQL_NTS`. |
| HY092 | `Attribute` was not valid for the supported ODBC version, or was a read-only attribute. |
| HYC00 | `Attribute` was a valid ODBC attribute the driver does not support. |

`SQLGetStmtAttr` / `SQLGetConnectAttr` additionally return
`SQL_SUCCESS_WITH_INFO`/`01004` when a character value is truncated: the value
is copied to `BufferLength` minus a terminator, NUL-terminated, and the
untruncated byte count is written to `StringLengthPtr`. A null `ValuePtr` writes
no data but still returns the length. For an integer attribute `BufferLength`
and `StringLengthPtr` are not used. An attribute with no default that was never
set, `SQL_ATTR_CURRENT_CATALOG`, returns `SQL_NO_DATA`.
`SQLGetStmtAttr(SQL_ATTR_ROW_NUMBER)` returns `SQL_ERROR`/`24000` when the
cursor is not open, or is positioned before the first row or after the end of
the result set; while a row is positioned it returns `SQL_SUCCESS` with the
1-based row number (see `docs/test-specs/phase-5/sql-get-stmt-attr.md`).

## Scope of this slice

No capture applies: every value here is host-defined, and no SQL Server
scenario can assert it. The contract is the direct-FFI conformance tests. The
host records these attributes locally and sends no sidecar frame.

### Statement attributes

| Attribute | Set | Get |
|---|---|---|
| `SQL_ATTR_MAX_ROWS` | stored; 0 is unlimited, a negative value is `HY024` | the stored value |
| `SQL_ATTR_NOSCAN` | `SQL_NOSCAN_OFF`/`ON` stored | the stored value |
| `SQL_ATTR_RETRIEVE_DATA` | `SQL_RD_OFF`/`ON` stored | the stored value |
| `SQL_ATTR_QUERY_TIMEOUT` | 0 only, else `HYC00` | 0 |
| `SQL_ATTR_ROW_ARRAY_SIZE` | 1 only; 0 is `HY024`, above 1 is `SQL_SUCCESS_WITH_INFO`/`01S02` and stays 1 | 1 |
| `SQL_ATTR_ROW_BIND_TYPE` | `SQL_BIND_BY_COLUMN` or any non-negative row size is stored; negative is `HY024` | the stored value, written at `SQLUINTEGER` width (a larger stored value reads back its low 32 bits) |
| `SQL_ATTR_ROW_BIND_OFFSET_PTR` | a pointer is stored; a null pointer clears it | the stored pointer |
| `SQL_ATTR_USE_BOOKMARKS` | `SQL_UB_OFF` only; `SQL_UB_ON` is `HYC00` | `SQL_UB_OFF` |
| `SQL_ATTR_ASYNC_ENABLE` | off only, on is `HYC00` | off |
| `SQL_ATTR_CURSOR_TYPE` | `SQL_CURSOR_FORWARD_ONLY` only; a scrollable type is `SQL_SUCCESS_WITH_INFO`/`01S02` and stays forward-only | `SQL_CURSOR_FORWARD_ONLY` |
| `SQL_ATTR_CONCURRENCY` | `SQL_CONCUR_READ_ONLY` only; a non-read-only value is `SQL_SUCCESS_WITH_INFO`/`01S02` and stays read-only | `SQL_CONCUR_READ_ONLY` |
| `SQL_ATTR_CURSOR_SCROLLABLE` | `SQL_NONSCROLLABLE` only, else `HYC00` | `SQL_NONSCROLLABLE` |
| `SQL_ATTR_CURSOR_SENSITIVITY` | `SQL_SENSITIVITY_UNSPECIFIED` only, else `HYC00` | `SQL_SENSITIVITY_UNSPECIFIED` |
| `SQL_ATTR_ENABLE_AUTO_IPD` | 0 only, 1 is `HYC00` | 0 |
| `SQL_ATTR_ROW_NUMBER` | `HY092` (read-only) | the current 1-based row while a row is positioned; `SQL_ERROR`/`24000` when no cursor is open or the cursor is before the first row or past the end |
| `SQL_ATTR_METADATA_ID`, `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_SIMULATE_CURSOR` | `HYC00` | `HYC00` |
| parameter-array, bookmark-pointer, and explicit-descriptor attributes | `HYC00` | `HYC00` |
| anything else | `HY092` | `HY092` |

`SQL_ATTR_MAX_ROWS` is the one stored attribute with behavior: a result set
returns at most that many rows, including the catalog results installed by
`SQLGetTypeInfo`, `SQLTables`, and `SQLColumns`. The cap is applied when the
result is installed and again whenever a later page arrives, so it holds across
`SQLFetch` page boundaries; reaching the cap turns the next fetch into
`SQL_NO_DATA` without asking the sidecar for another page. Setting
`SQL_ATTR_MAX_ROWS` while a cursor is open returns
`SQL_SUCCESS_WITH_INFO`/`01S02`: the open cursor keeps the limit it was
installed with, and the new value applies to later result sets.

Integer output widths: `SQL_ATTR_MAX_ROWS`, `SQL_ATTR_ROW_ARRAY_SIZE`, and
`SQL_ATTR_ROW_NUMBER` are `SQLULEN`; `SQL_ATTR_QUIET_MODE` and
`SQL_ATTR_ROW_BIND_OFFSET_PTR` are `SQLPOINTER`; the rest
(`SQL_ATTR_ROW_BIND_TYPE` included) are `SQLUINTEGER`. The widths are pinned by
unit tests.

`SQL_ATTR_ROW_BIND_TYPE` stores the ARD header field `SQL_DESC_BIND_TYPE` and
`SQL_ATTR_ROW_BIND_OFFSET_PTR` stores `SQL_DESC_BIND_OFFSET_PTR`; both accept a
set while prepared or with a cursor open, send nothing to the sidecar, and are
read back by `SQLGetStmtAttr`. In row-wise mode (`SQL_ATTR_ROW_BIND_TYPE` above
0) `SQLFetch` reads the offset fresh on each call and adds it to every bound
data and indicator address; the stored row size does not itself shift a
single-row fetch. In column-wise mode (`SQL_BIND_BY_COLUMN`) the binding offset
is 0, so the pointer is stored and read back but neither applied nor
dereferenced. The full rules are in
`docs/test-specs/phase-5/sql-row-wise-binding.md` (reference-derived, no
capture).

Setting `SQL_ATTR_CONCURRENCY`, `SQL_ATTR_CURSOR_TYPE`,
`SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS` while a cursor is open is
`24000`; on a prepared statement it is `HY011`. Both are checked before the
value, and hold even for a set to the current value.

Statement attributes require an open connection. A stale handle, a null handle,
or a statement whose connection was disconnected is `SQL_INVALID_HANDLE`.

### Connection attributes

| Attribute | Set | Get |
|---|---|---|
| `SQL_ATTR_ACCESS_MODE` | `SQL_MODE_READ_WRITE`/`READ_ONLY`, else `HY024` | the stored value |
| `SQL_ATTR_LOGIN_TIMEOUT`, `SQL_ATTR_CONNECTION_TIMEOUT` | a non-negative value, else `HY024` | the stored value |
| `SQL_ATTR_PACKET_SIZE` | a non-negative value, else `HY024`; after connect `HY011` | the stored value |
| `SQL_ATTR_QUIET_MODE` | stored as a window handle | the stored value |
| `SQL_ATTR_CURRENT_CATALOG` | a string; null `ValuePtr` is `HY009`, a bad length `HY090`, a pending result set `24000` | the stored string, truncation `01004`; `SQL_NO_DATA` before it is set |
| `SQL_ATTR_AUTOCOMMIT` | `SQL_AUTOCOMMIT_ON` only, off is `HYC00` | on |
| `SQL_ATTR_TXN_ISOLATION` | `SQL_TXN_READ_COMMITTED` only, others `HYC00` | `SQL_TXN_READ_COMMITTED` |
| `SQL_ATTR_ASYNC_ENABLE` | off only, on is `HYC00` | off |
| `SQL_ATTR_DISCONNECT_BEHAVIOR` | `SQL_DRIVER_NOPROMPT` only, else `HYC00` | `SQL_DRIVER_NOPROMPT` |
| `SQL_ATTR_AUTO_IPD` | `HY092` (read-only) | 0 |
| `SQL_ATTR_CONNECTION_DEAD` | `HY092` (read-only) | `SQL_CD_FALSE` while open, `SQL_CD_TRUE` after disconnect |
| `SQL_ATTR_METADATA_ID` | `HYC00` | `HYC00` |
| trace, trace file, translation, cursor-library, enlistment attributes | `HYC00` | `HYC00` |
| anything else | `HY092` | `HY092` |

The connection attributes are host-local and are accepted before `SQLConnect`
and after `SQLDisconnect` where their value is not live; the reference's
`08003` applies to attributes whose behavior needs an open connection, and none
of the recorded ones do. `SQL_ATTR_PACKET_SIZE` is the exception the reference
names: it must be set before the connection opens, and a later set is `HY011`.
`SQL_ATTR_CURRENT_CATALOG` is an informational string for the fixture backend,
which exposes no catalog hierarchy; setting it records the string and changing
it has no sidecar effect, but the reference's pending-result-set gate still
applies (`24000`). Reading the catalog before it is set is `SQL_NO_DATA`,
because the attribute has no default.

## Conformance tests

- `test-harness/tests/statement_attributes.rs` — defaults, read-backs, the
  `SQL_ATTR_MAX_ROWS` cursor cap (within a page, restored to unlimited, and the
  `01S02` set on an open cursor), the live row number and its `24000` states
  (never prepared, prepared, executed but not fetched, past the end,
  closed cursor, and non-query), the `01S02`
  substitutions, the `24000`/`HY011` sequencing gates, and every error path in
  the table.
- `test-harness/tests/connection_attributes.rs` — pre-connect and post-connect
  defaults, round-trips, the pre-connect `SQL_ATTR_PACKET_SIZE` rule, catalog
  text including truncation, `SQL_NO_DATA` before it is set, the `24000`
  pending-result-set gate, and a null output pointer, `SQL_ATTR_CONNECTION_DEAD`
  across disconnect, and the error paths.
- `sdk/abi-tests/tests/exports.rs::attributes_through_the_dll` — the same
  behavior through the real DLL and C ABI, including that the four entrypoints
  are exported.
- `sdk/abi-tests/tests/exports.rs::{set_stmt_attr_row_bind_type_through_the_dll, set_stmt_attr_row_bind_offset_ptr_through_the_dll, fetch_applies_bind_offset_through_the_dll}` — the two attributes and the fetch address arithmetic through the DLL and the C ABI.
- `sdk/src/odbc/attributes.rs` unit tests pin the tables and the output widths.
- `test-harness/tests/connection_get_functions.rs` reports the four functions as
  supported and keeps the whole supported-function surface pinned.

## Deferred

- Array binding (`SQL_ATTR_ROW_ARRAY_SIZE` above 1), block cursors,
  `SQL_ATTR_ROWS_FETCHED_PTR`, `SQL_ATTR_ROW_STATUS_PTR`, APD/parameter bind
  offsets and types, and explicit-descriptor assignment; those attributes stay
  `HYC00`. Row-wise binding and `SQL_ATTR_ROW_BIND_OFFSET_PTR` are specified in
  `docs/test-specs/phase-5/sql-row-wise-binding.md` (reference-derived, no
  capture).
- The `...W` attribute entrypoints.
- `SQL_ATTR_ASYNC_ENABLE`/`SQL_ATTR_QUERY_TIMEOUT` behavior awaits cancellation
  and timeouts (#1, ADR 0002).
