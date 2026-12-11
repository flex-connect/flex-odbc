# Statement and connection attributes (Phase 5)

## Reference

- [SQLSetStmtAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17)
  (fetched 2026-12-11)
- [SQLGetStmtAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17)
  (fetched 2026-12-11)
- [SQLFreeHandle function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17)
- [SQLSetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17)
- [SQLGetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetconnectattr-function?view=sql-server-ver17)
- Windows SDK `um/sql.h` and `um/sqlext.h` (10.0.26100.0) — the attribute
  identifiers and their values.
- [ADR 0012 — Attribute pass-through to the sidecar](../../adr/0012-attribute-passthrough.md)
  — the host-owned/forwarded split and the wire contract this slice implements.

The ANSI statement entrypoints and their `...W` forms are both implemented and
behaviorally identical because no accepted statement attribute is
character-valued (`wide-attributes.md`, decision 4). The connection forms stay
host-local in this slice; `5-sql-connect-attr-sidecar-passthrough` moves them to
the same messages.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQLSetStmtAttr

#### Returns

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE

When **SQLSetStmtAttr** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLSetStmtAttr** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL_ATTR_CONCURRENCY SQL_ATTR_CURSOR_TYPE SQL_ATTR_KEYSET_SIZE SQL_ATTR_MAX_LENGTH SQL_ATTR_MAX_ROWS SQL_ATTR_QUERY_TIMEOUT SQL_ATTR_ROW_ARRAY_SIZE SQL_ATTR_SIMULATE_CURSOR (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | The *Attribute* was SQL_ATTR_CONCURRENCY, SQL_ATTR_CURSOR_TYPE, SQL_ATTR_SIMULATE_CURSOR, or SQL_ATTR_USE_BOOKMARKS, and the cursor was open. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | The *Attribute* argument identified a statement attribute that required a string attribute, and the *ValuePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLSetStmtAttr** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY011 | Attribute cannot be set now | The *Attribute* was SQL_ATTR_CONCURRENCY, SQL_ ATTR_CURSOR_TYPE, SQL_ ATTR_SIMULATE_CURSOR, or SQL_ ATTR_USE_BOOKMARKS, and the statement was prepared. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY017 | Invalid use of an automatically allocated descriptor handle | (DM) The *Attribute* argument was SQL_ATTR_IMP_ROW_DESC or SQL_ATTR_IMP_PARAM_DESC. (DM) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and the value in *ValuePtr* was an implicitly allocated descriptor handle other than the handle originally allocated for the ARD or APD. |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and the *StringLength* argument was less than 0 but was not SQL_NTS. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. (DM) The value specified for the argument *Attribute* was a read-only attribute. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. The *Attribute* argument was SQL_ATTR_ASYNC_ENABLE, and a call to **SQLGetInfo** with an *InfoType* of SQL_ASYNC_MODE returns SQL_AM_CONNECTION. The *Attribute* argument was SQL_ATTR_ENABLE_AUTO_IPD, and the value of the connection attribute SQL_ATTR_AUTO_IPD was SQL_FALSE. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| S1118 | Driver does not support asynchronous notification | If calling **SQLSetStmtAttr** to set SQL_ATTR_ASYNC_STMT_EVENT; asynchronous notification is not supported by the driver. |

#### Applicable argument rules

- "If *Attribute* is an ODBC-defined attribute and *ValuePtr* is an integer,
  *StringLength* is ignored."
- "Character strings pointed to by the *ValuePtr* argument of
  **SQLSetStmtAttr** have a length of *StringLength*."
- 01S02 substitution list: `SQL_ATTR_CONCURRENCY`, `SQL_ATTR_CURSOR_TYPE`,
  `SQL_ATTR_KEYSET_SIZE`, `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_MAX_ROWS`,
  `SQL_ATTR_QUERY_TIMEOUT`, `SQL_ATTR_ROW_ARRAY_SIZE`,
  `SQL_ATTR_SIMULATE_CURSOR`.
- 24000 and HY011 apply only to the four cursor-shaping attributes
  (`CONCURRENCY`, `CURSOR_TYPE`, `SIMULATE_CURSOR`, `USE_BOOKMARKS`) and only
  when a cursor is open / the statement is prepared.

Forwarded-attribute rules, verbatim:

> **SQL_ATTR_ASYNC_ENABLE (ODBC 1.0)** | A SQLULEN value that specifies whether a function called with the specified statement is executed asynchronously: SQL_ASYNC_ENABLE_OFF = Disable statement level asynchronous execution support (the default). SQL_ASYNC_ENABLE_ON = Enable statement level asynchronous execution support. ... Calling **SQLSetStmtAttr** to set SQL_ATTR_ASYNC_ENABLE when the SQL_ASYNC_MODE *InfoType* returns SQL_AM_CONNECTION returns SQLSTATE HYC00 (Optional feature not implemented).

> **SQL_ATTR_ENABLE_AUTO_IPD (ODBC 3.0)** | An SQLULEN value that specifies whether automatic population of the IPD is performed: SQL_TRUE = Turns on automatic population of the IPD after a call to **SQLPrepare**. SQL_FALSE = Turns off automatic population of the IPD after a call to **SQLPrepare**. ... The default value of the statement attribute SQL_ATTR_ENABLE_AUTO_IPD is SQL_FALSE.

> **SQL_ATTR_KEYSET_SIZE (ODBC 2.0)** | An SQLULEN that specifies the number of rows in the keyset for a keyset-driven cursor. If the keyset size is 0 (the default), the cursor is fully keyset-driven. If the keyset size is greater than 0, the cursor is mixed ... If the specified size exceeds the maximum keyset size, the driver substitutes that size and returns SQLSTATE 01S02 (Option value changed).

> **SQL_ATTR_MAX_LENGTH (ODBC 1.0)** | An SQLULEN value that specifies the maximum amount of data that the driver returns from a character or binary column. ... If the specified length is less than the minimum amount of data that the data source can return or greater than the maximum amount of data that the data source can return, the driver substitutes that value and returns SQLSTATE 01S02 (Option value changed).

> **SQL_ATTR_METADATA_ID (ODBC 3.0)** | An SQLULEN value that determines how the string arguments of catalog functions are treated. ... SQL_ATTR_METADATA_ID can also be set on the connection level.

> **SQL_ATTR_NOSCAN (ODBC 1.0)** | An SQLULEN value that indicates whether the driver should scan SQL strings for escape sequences: SQL_NOSCAN_OFF = The driver scans SQL strings for escape sequences (the default). SQL_NOSCAN_ON = The driver does not scan SQL strings for escape sequences. Instead, the driver sends the statement directly to the data source.

> **SQL_ATTR_SIMULATE_CURSOR (ODBC 2.0)** | An SQLULEN value that specifies whether drivers that simulate positioned update and delete statements guarantee that such statements affect only one single row. ... The default is SQL_SC_UNIQUE.

> **SQL_ATTR_USE_BOOKMARKS (ODBC 2.0)** | An SQLULEN value that specifies whether an application will use bookmarks with a cursor: SQL_UB_OFF = Off (the default) SQL_UB_VARIABLE = An application will use bookmarks with a cursor, and the driver will provide variable-length bookmarks if they are supported. ... To use bookmarks with a cursor, the application must specify this attribute with the SQL_UB_VARIABLE value before opening the cursor.

The parameter-array and bookmark-pointer attributes (`SQL_ATTR_FETCH_BOOKMARK_PTR`,
`SQL_ATTR_PARAM_BIND_OFFSET_PTR`, `SQL_ATTR_PARAM_BIND_TYPE`,
`SQL_ATTR_PARAM_OPERATION_PTR`, `SQL_ATTR_PARAM_STATUS_PTR`,
`SQL_ATTR_PARAMS_PROCESSED_PTR`, `SQL_ATTR_PARAMSET_SIZE`,
`SQL_ATTR_ROW_OPERATION_PTR`) are valid ODBC 3.0 statement attributes the
driver does not implement; the reference's HYC00 row is the governing rule.

### SQLGetStmtAttr

#### Returns

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE

When **SQLGetStmtAttr** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLGetStmtAttr** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The data returned in *\*ValuePtr* was truncated to be *BufferLength* minus the length of a null-termination character. The length of the untruncated string value is returned in \**StringLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 24000 | Invalid cursor state | The argument *Attribute* was SQL_ATTR_ROW_NUMBER and the cursor was not open, or the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the argument *MessageText* describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetStmtAttr** function was called. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | *(DM) \*ValuePtr* is a character string, and BufferLength was less than zero, but not equal to SQL_NTS. |
| HY092 | Invalid attribute/option identifier | The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. |
| HY109 | Invalid cursor position | The *Attribute* argument was SQL_ATTR_ROW_NUMBER and the row had been deleted or could not be fetched. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver, but was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *StatementHandle* does not support the function. |

#### Applicable argument rules

- "If the value is a SQLULEN value, some drivers may only write the lower
  32-bit or 16-bit of a buffer and leave the higher-order bit unchanged.
  Therefore, applications should use a buffer of SQLULEN and initialize the
  value to 0 before calling this function. Also, the *BufferLength* and
  *StringLengthPtr* arguments are not used."
- The read-only attributes are `SQL_ATTR_IMP_PARAM_DESC`,
  `SQL_ATTR_IMP_ROW_DESC`, and `SQL_ATTR_ROW_NUMBER`.

### Explicit application-descriptor assignment (verbatim)

From the SQLSetStmtAttr page:

**Returns**

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**SQLSTATE rows**

> | HY017 | Invalid use of an automatically allocated descriptor handle | (DM) The *Attribute* argument was SQL_ATTR_IMP_ROW_DESC or SQL_ATTR_IMP_PARAM_DESC. (DM) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and the value in *ValuePtr* was an implicitly allocated descriptor handle other than the handle originally allocated for the ARD or APD. |
>
> | HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |

**Descriptor attribute rows**

> | SQL_ATTR_APP_PARAM_DESC (ODBC 3.0) | The handle to the APD for subsequent calls to **SQLExecute** and **SQLExecDirect** on the statement handle. The initial value of this attribute is the descriptor implicitly allocated when the statement was initially allocated. If the value of this attribute is set to SQL_NULL_DESC or the handle originally allocated for the descriptor, an explicitly allocated APD handle that was previously associated with the statement handle is dissociated from it and the statement handle reverts to the implicitly allocated APD handle. This attribute cannot be set to a descriptor handle that was implicitly allocated for another statement or to another descriptor handle that was implicitly set on the same statement; implicitly allocated descriptor handles cannot be associated with more than one statement or descriptor handle. |
>
> | SQL_ATTR_APP_ROW_DESC (ODBC 3.0) | The handle to the ARD for subsequent fetches on the statement handle. The initial value of this attribute is the descriptor implicitly allocated when the statement was initially allocated. If the value of this attribute is set to SQL_NULL_DESC or the handle originally allocated for the descriptor, an explicitly allocated ARD handle that was previously associated with the statement handle is dissociated from it and the statement handle reverts to the implicitly allocated ARD handle. This attribute cannot be set to a descriptor handle that was implicitly allocated for another statement or to another descriptor handle that was implicitly set on the same statement; implicitly allocated descriptor handles cannot be associated with more than one statement or descriptor handle. |
>
> | SQL_ATTR_IMP_PARAM_DESC (ODBC 3.0) | The handle to the IPD. The value of this attribute is the descriptor allocated when the statement was initially allocated. The application cannot set this attribute. This attribute can be retrieved by a call to **SQLGetStmtAttr** but not set by a call to **SQLSetStmtAttr**. |
>
> | SQL_ATTR_IMP_ROW_DESC (ODBC 3.0) | The handle to the IRD. The value of this attribute is the descriptor allocated when the statement was initially allocated. The application cannot set this attribute. This attribute can be retrieved by a call to **SQLGetStmtAttr** but not set by a call to **SQLSetStmtAttr**. |

**Comments (dissociation and routing)**

> Calling **SQLSetStmtAttr** for one statement can affect other statements. This occurs when the APD or ARD associated with the statement is explicitly allocated and is also associated with other statements. Because **SQLSetStmtAttr** modifies the APD or ARD, the modifications apply to all statements with which this descriptor is associated. If this is not the required behavior, the application should dissociate this descriptor from the other statements (by calling **SQLSetStmtAttr** to set the SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC field to a different descriptor handle) before calling **SQLSetStmtAttr** again.
>
> When a descriptor field is set as a result of the corresponding statement attribute being set, the field is set only for the applicable descriptors that are currently associated with the statement identified by the *StatementHandle* argument, and the attribute setting does not affect any descriptors that may be associated with that statement in the future. When a descriptor field that is also a statement attribute is set by a call to **SQLSetDescField**, the corresponding statement attribute is set. If an explicitly allocated descriptor is dissociated from a statement, a statement attribute that corresponds to a header field will revert to the value of the field in the implicitly allocated descriptor.
>
> When a statement is allocated (see **SQLAllocHandle**), four descriptor handles are automatically allocated and associated with the statement. Explicitly allocated descriptor handles can be associated with the statement by calling **SQLAllocHandle** with an *fHandleType* of SQL_HANDLE_DESC to allocate a descriptor handle and then calling **SQLSetStmtAttr** to associate the descriptor handle with the statement.

From the SQLFreeHandle page:

**Returns**

> SQL_SUCCESS, SQL_ERROR, or SQL_INVALID_HANDLE.
>
> If **SQLFreeHandle** returns SQL_ERROR, the handle is still valid.

**SQLSTATE row**

> | HY017 | Invalid use of an automatically allocated descriptor handle. | (DM) The *Handle* argument was set to the handle for an automatically allocated descriptor. |

**Freeing a Descriptor Handle**

> A call to **SQLFreeHandle** with a *HandleType* of SQL_HANDLE_DESC frees the descriptor handle in *Handle*. The call to **SQLFreeHandle** does not release any memory allocated by the application that may be referenced by a pointer field (including SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR) of any descriptor record of *Handle*. The memory allocated by the driver for fields that are not pointer fields is freed when the handle is freed. When a user-allocated descriptor handle is freed, all statements that the freed handle had been associated with revert to their respective automatically allocated descriptor handles.
>
> Notice that **SQLDisconnect** automatically drops any statements and descriptors open on the connection.

From the SQLGetStmtAttr page:

**Returns**

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**Read-only attributes**

> The following statement attributes are read-only, so can be retrieved by **SQLGetStmtAttr**, but not set by **SQLSetStmtAttr**:
>
> - SQL_ATTR_IMP_PARAM_DESC
> - SQL_ATTR_IMP_ROW_DESC
> - SQL_ATTR_ROW_NUMBER

## Scope of this slice (ADR 0012)

The statement attribute surface is split by
[ADR 0012](../../adr/0012-attribute-passthrough.md). The host keeps the attributes
its own machinery needs (decision 2), answers them locally, and sends no
sidecar frame for them. Every other statement attribute is forwarded to the
sidecar by its raw ODBC `SQL_ATTR_*` identifier and value (decision 3); the
sidecar owns validation, storage, substitution, and readback. Behavior is
preserved: the same return codes and SQLSTATEs come back, now from the sidecar
policy for the forwarded set. The host never pre-checks a forwarded value; a
sidecar rejection is mapped from the reply (decision 5).

No new SQL Server capture is added. This is a host/sidecar contract change, not
a server behavior: the attribute values are driver-defined, so the capture is
not an oracle, and the reference is explicit for the states below. The existing
explicit-application-descriptor captures stay unchanged because those
attributes remain host-owned.

### Host-owned statement attributes (ADR 0012 decision 2)

The host answers these locally and sends no frame. Identifiers are the
`sdk/src/odbc/mod.rs` constants.

| Attribute (id) | Why the host owns it |
|---|---|
| `SQL_ATTR_MAX_ROWS` (1) | The host trims result pages to this limit and reports `01S02` on a set while a cursor is open. |
| `SQL_ATTR_QUERY_TIMEOUT` (0) | The host derives the per-operation deadline from it. |
| `SQL_ATTR_RETRIEVE_DATA` (11) | The host's fetch path reads it to suppress bound-column retrieval. |
| `SQL_ATTR_CURSOR_TYPE` (6), `SQL_ATTR_CURSOR_SCROLLABLE` (-1), `SQL_ATTR_CURSOR_SENSITIVITY` (-2), `SQL_ATTR_CONCURRENCY` (7) | The effective value shapes the host's static-snapshot request (ADR 0010 decision 2) and follows the consistency table; a `01S02` substitute is restored to the requested value when the cursor closes, and the sidecar cannot observe a host-local close (`docs/deferred.md`, 2026-12-07). |
| `SQL_ATTR_ROW_BIND_TYPE` (5), `SQL_ATTR_ROW_BIND_OFFSET_PTR` (23), `SQL_ATTR_ROW_ARRAY_SIZE` (27) and `SQL_ROWSET_SIZE` (9), `SQL_ATTR_ROW_STATUS_PTR` (25), `SQL_ATTR_ROWS_FETCHED_PTR` (26) | Real ARD/IRD header state shared with `SQLSetDescField` and consumed by `SQLFetch`. |
| `SQL_ATTR_APP_ROW_DESC` (10010), `SQL_ATTR_APP_PARAM_DESC` (10011), `SQL_ATTR_IMP_ROW_DESC` (10012), `SQL_ATTR_IMP_PARAM_DESC` (10013) | Descriptor handles owned by the host registry. |
| `SQL_ATTR_ROW_NUMBER` (14) | The host's live cursor position. |

The host also keeps the ABI concerns (ADR 0012 decision 2): handle and
connection-state gates, the cursor-open `24000` / prepared `HY011` ordering for
the cursor-shaping family, and each attribute's output width. `USE_BOOKMARKS`
and `SIMULATE_CURSOR` are forwarded, but the host still runs the `24000` /
`HY011` gate for them before forwarding; `CONCURRENCY` and `CURSOR_TYPE` stay
entirely host-owned.

### Forwarded statement attributes (ADR 0012 decision 3)

Sent as `SetAttributeRequest`/`GetAttributeRequest` with the raw identifier and
the raw `ValuePtr` as a zero-extended `integer` (no accepted statement
attribute is character-valued). The sidecar owns the policy below.

| Attribute (id) | Set | Get |
|---|---|---|
| `SQL_ATTR_NOSCAN` (2) | `SQL_NOSCAN_OFF`/`ON` stored; any other value `HY024` | the stored value |
| `SQL_ATTR_USE_BOOKMARKS` (12) | `SQL_UB_OFF` stored; the defined bookmarks-on values `SQL_UB_ON` (1, with the ODBC 2.x alias `SQL_UB_FIXED`, also 1) and `SQL_UB_VARIABLE` (2) are `HYC00`; any undefined value (for example 99) is `HY024` | `SQL_UB_OFF` |
| `SQL_ATTR_ASYNC_ENABLE` (4) | `SQL_ASYNC_ENABLE_OFF` stored; `SQL_ASYNC_ENABLE_ON` `HYC00`; any other value `HY024` | `SQL_ASYNC_ENABLE_OFF` |
| `SQL_ATTR_KEYSET_SIZE` (8) | 0 stored; a positive value `SQL_SUCCESS_WITH_INFO`/`01S02` substituted with 0; a negative value `HY024` | 0 (the substituted value) |
| `SQL_ATTR_ENABLE_AUTO_IPD` (15) | 0 stored; 1 `HYC00`; any other value `HY024` | 0 |
| `SQL_ATTR_METADATA_ID` (10014) | `HYC00` | `HYC00` |
| `SQL_ATTR_MAX_LENGTH` (3) | `HYC00` | `HYC00` |
| `SQL_ATTR_SIMULATE_CURSOR` (10) | `HYC00` | `HYC00` |
| `SQL_ATTR_FETCH_BOOKMARK_PTR` (16), `SQL_ATTR_PARAM_BIND_OFFSET_PTR` (17), `SQL_ATTR_PARAM_BIND_TYPE` (18), `SQL_ATTR_PARAM_OPERATION_PTR` (19), `SQL_ATTR_PARAM_STATUS_PTR` (20), `SQL_ATTR_PARAMS_PROCESSED_PTR` (21), `SQL_ATTR_PARAMSET_SIZE` (22), `SQL_ATTR_ROW_OPERATION_PTR` (24) | `HYC00` | `HYC00` |
| any other identifier | `HY092` | `HY092` |

The mock and the three samples reproduce this table exactly. "The same errors
on get" means the attributes that error on set (`METADATA_ID`, `MAX_LENGTH`,
`SIMULATE_CURSOR`, the parameter-array/bookmark-pointer group, and an unknown
identifier) return the same `HYC00`/`HY092` on get; the value attributes
(`NOSCAN`, `KEYSET_SIZE`, `ENABLE_AUTO_IPD`, `USE_BOOKMARKS`, `ASYNC_ENABLE`)
return their stored/default value. `HY024` is a set-side value check.

### Wire contract (ADR 0012)

- Messages: `SetAttributeRequest` and `GetAttributeRequest` carry `scope`
  (connection or statement), `connection_id`, `statement_id` (statement scope
  only; 0 otherwise), and `attribute` as an `int32` raw ODBC `SQL_ATTR_*`.
  `SetAttributeRequest` also carries `value`, a oneof of `integer` (the raw
  `SQLPOINTER`/`SQLULEN`/`SQLUINTEGER` zero-extended), `text` (UTF-8), or
  `null`. `AttributeResponse` carries `success`, `sql_state`,
  `error_message`, `OperationStatus status`, and the same `value` oneof for a
  get reply (decision 1).
- Envelope entries: `set_attribute = 38`, `get_attribute = 39`, response
  `attribute = 16`.
- Status/SQLSTATE mapping (decision 5): `success` with success/unspecified →
  `SQL_SUCCESS`; `SUCCESS_WITH_INFO` → `SQL_SUCCESS_WITH_INFO` with the
  reply's `01S02` diagnostic; `NO_DATA` → `SQL_NO_DATA`; failure →
  `SQL_ERROR` with the reply's SQLSTATE and message; unexpected or malformed
  reply → `SQL_ERROR`/`HY000`; transport failure → `SQL_ERROR`/`08S01` with
  the sidecar shut down.
- Deadline: a statement attribute request uses the statement's
  `SQL_ATTR_QUERY_TIMEOUT` deadline (`None` when 0) (decision 6).
- No capability bit: the envelope stays protocol version 1 and the hello
  exchange is unchanged; a sidecar that does not understand the entry answers
  a protocol/empty-body error, mapped to `HY000` (decision 4).
- The host keeps the ABI concerns in the "Host-owned" section above: the
  `SQL_INVALID_HANDLE` handle/connection-state gate, the `24000`/`HY011`
  cursor-shaping gate, and each attribute's output width.

## Host-owned statement behavior

### Explicit application-descriptor assignment

`ValuePtr` is an `SQLHDESC` for these four attributes; no sidecar frame is
sent. For `SQL_ATTR_APP_ROW_DESC` and `SQL_ATTR_APP_PARAM_DESC`:

- An explicitly allocated descriptor on the statement's connection is
  associated with the statement and the call returns `SQL_SUCCESS`.
  `SQLGetStmtAttr` then returns that handle.
- `SQL_NULL_DESC` (a null handle), or the statement's originally allocated
  implicit ARD/APD handle, dissociates a previously associated explicit
  descriptor and reverts the statement to its implicit descriptor. The call
  returns `SQL_SUCCESS`; `SQLGetStmtAttr` returns the implicit handle.
- An implicitly allocated descriptor of another statement, or the statement's
  other implicit descriptor (the APD passed to `SQL_ATTR_APP_ROW_DESC` or the
  ARD passed to `SQL_ATTR_APP_PARAM_DESC`), is `SQL_ERROR`/`HY017`.
- An explicitly allocated descriptor that is not on the statement's connection
  is `SQL_ERROR`/`HY024`.
- `SQL_ATTR_IMP_ROW_DESC` and `SQL_ATTR_IMP_PARAM_DESC` are read-only:
  `SQLSetStmtAttr` on either is `SQL_ERROR`/`HY017`; `SQLGetStmtAttr` returns
  the implicit handle.

The association is a pointer swap on the statement, so the rest of the
statement reads and writes route through the associated descriptor:

- `SQLBindCol` and the ARD header attributes (`SQL_ATTR_ROW_BIND_TYPE`,
  `SQL_ATTR_ROW_BIND_OFFSET_PTR`, `SQL_ATTR_ROW_ARRAY_SIZE`) read and write
  the associated ARD; `SQLBindParameter` and the APD header attributes read
  and write the associated APD.
- `SQLFetch` writes the associated ARD's bindings and reads its bind type and
  bind offset; `SQLExecDirect`/`SQLExecute` snapshot the associated APD's
  parameter bindings.
- `SQLFreeStmt(SQL_UNBIND)` clears the associated ARD's bindings and resets its
  `SQL_DESC_COUNT`; `SQLFreeStmt(SQL_RESET_PARAMS)` clears the associated APD
  and resets its `SQL_DESC_COUNT`.
- A change made through one statement is visible to every other statement
  sharing the explicit descriptor (the reference's Caution); a statement
  attribute corresponding to a header field reverts to the implicit
  descriptor's value when the explicit descriptor is dissociated.
- `SQLFreeHandle(SQL_HANDLE_DESC)` on an associated explicit descriptor
  dissociates it from every statement that used it; each statement reverts to
  its implicit ARD/APD. `SQLDisconnect` already invalidates the connection's
  live statements and explicit descriptors.

### Stored host-owned attributes

`SQL_ATTR_MAX_ROWS` is the one stored attribute with behavior: a result set
returns at most that many rows, including the catalog results installed by
`SQLGetTypeInfo`, `SQLTables`, and `SQLColumns`. The cap is applied when the
result is installed and again whenever a later page arrives, so it holds across
`SQLFetch` page boundaries; reaching the cap turns the next fetch into
`SQL_NO_DATA` without asking the sidecar for another page. Setting
`SQL_ATTR_MAX_ROWS` while a cursor is open returns
`SQL_SUCCESS_WITH_INFO`/`01S02`: the open cursor keeps the limit it was
installed with, and the new value applies to later result sets.

`SQL_ATTR_QUERY_TIMEOUT` accepts every non-negative value and stores it (0
means no deadline). A negative value is `HY024` and leaves the stored value
unchanged. There is no `01S02` substitution because this driver defines no
data-source minimum or maximum; the reference's substitution row applies only
when such bounds exist. This is the current behavior and the reference
reading (the reference's 01S02 clause is conditional).

`SQL_ATTR_ROW_ARRAY_SIZE` (and the `SQL_ROWSET_SIZE` alias) accepts every value
at or above 1 and stores it; 0 or a negative value is `HY024` and leaves the
stored header unchanged. There is no `01S02` substitution because the driver
defines no maximum rowset size; the reference's substitution clause is
conditional on exceeding the data source's maximum.

Integer output widths: `SQL_ATTR_MAX_ROWS`, `SQL_ATTR_ROW_ARRAY_SIZE`, and
`SQL_ATTR_ROW_NUMBER` are `SQLULEN`; `SQL_ATTR_QUIET_MODE` and
`SQL_ATTR_ROW_BIND_OFFSET_PTR` are `SQLPOINTER`; the rest
(`SQL_ATTR_ROW_BIND_TYPE` included) are `SQLUINTEGER`. The four descriptor
attributes write an `SQLHDESC` (pointer-width) value. For a forwarded get the
host keeps the same width map (`KEYSET_SIZE` is `SQLULEN`; `NOSCAN`,
`USE_BOOKMARKS`, `ASYNC_ENABLE`, and `ENABLE_AUTO_IPD` are `SQLUINTEGER`). The
widths are pinned by unit tests.

`SQL_ATTR_ROW_BIND_TYPE` stores the associated ARD's header field
`SQL_DESC_BIND_TYPE` and `SQL_ATTR_ROW_BIND_OFFSET_PTR` stores its
`SQL_DESC_BIND_OFFSET_PTR`; both accept a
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
value, and hold even for a set to the current value. For `SIMULATE_CURSOR` and
`USE_BOOKMARKS` the gate runs before the forwarded request, so a gated call
sends no frame.

Statement attributes require an open connection. A stale handle, a null handle,
or a statement whose connection was disconnected is `SQL_INVALID_HANDLE`.

### Connection attributes (unchanged in this slice)

The connection forms stay host-local until
`5-sql-connect-attr-sidecar-passthrough` reuses the same messages; this slice
does not change them.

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

## Scenarios

The five explicit-descriptor scenarios below are the only captured
`ScenarioDefinition`s; they are unchanged and remain host-owned. The
forwarded-policy rows are direct-FFI host/ABI scenarios with no
`ScenarioDefinition`, so the mechanical replay classification does not apply to
them; they are `none`/`portable` (host-defined) and none is pending.

| Scenario | Proves | Replay / portability | Test |
|---|---|---|---|
| `set_stmt_attr_app_descriptor_assignment` | An explicitly allocated descriptor assigned to both `SQL_ATTR_APP_ROW_DESC` and `SQL_ATTR_APP_PARAM_DESC` is `SQL_SUCCESS`. | flex / portable (golden) | replay |
| `set_stmt_attr_app_desc_assignment_round_trip` | The assigned explicit descriptor is returned for both attributes and its `SQL_DESC_ARRAY_SIZE` 4 reads back. | flex / portable (golden) | replay |
| `set_stmt_attr_app_desc_revert_to_implicit` | `SQL_NULL_DESC` reverts to the implicit ARD/APD; the array size 1 reads back. | flex / portable (golden) | replay |
| `set_stmt_attr_app_row_desc_implicit_apd` | The statement's own implicit APD passed as `SQL_ATTR_APP_ROW_DESC` is `HY017`. | none / dm (reference-only) | SDK + ABI |
| `free_desc_dissociates_app_descriptors` | `SQLFreeHandle(SQL_HANDLE_DESC)` dissociates and both attributes revert. | flex / portable (golden) | replay |
| `stmt_attr_forwarded_noscan_round_trip` | `NOSCAN` off/on is stored and read back through the sidecar; the report lists `request set_attribute` and `request get_attribute`. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_use_bookmarks_on` | `USE_BOOKMARKS` `SQL_UB_ON`, `SQL_UB_FIXED`, and `SQL_UB_VARIABLE` are `HYC00`; `SQL_UB_OFF` stores and reads back 0; an undefined value (99) is `HY024`. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_async_enable_on` | `ASYNC_ENABLE` on is `HYC00`; off stores and reads back 0. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_keyset_size_positive` | A positive keyset size is `SQL_SUCCESS_WITH_INFO`/`01S02` and reads back 0; a negative value is `HY024`. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_enable_auto_ipd_on` | `ENABLE_AUTO_IPD` 1 is `HYC00`; 0 stores and reads back 0. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_unsupported` | `METADATA_ID`, `MAX_LENGTH`, and `SIMULATE_CURSOR` are `HYC00` on set and get. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_param_bookmark` | The eight parameter-array/bookmark-pointer attributes are `HYC00` on set and get. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_invalid_discrete` | An out-of-set value for `NOSCAN`, `USE_BOOKMARKS` (an undefined value such as 99), `ASYNC_ENABLE`, `KEYSET_SIZE`, or `ENABLE_AUTO_IPD` is `HY024`. | none / portable | SDK + ABI |
| `stmt_attr_forwarded_unknown` | An unknown identifier is `HY092` on set and get. | none / portable | SDK + ABI |
| `stmt_attr_host_owned_sends_no_frame` | A `MAX_ROWS` set/get and a `QUERY_TIMEOUT` set/get add no report line. | none / portable | SDK |
| `stmt_attr_sidecar_failure_set` | With `MOCK_SIDECAR_MODE=set-attribute-fail`, a host-legal `NOSCAN` on set returns the mock's `SQL_ERROR`/SQLSTATE and message. | none / portable | SDK |
| `stmt_attr_sidecar_failure_get` | With `MOCK_SIDECAR_MODE=get-attribute-fail`, a `NOSCAN` get returns the mock's `SQL_ERROR`/SQLSTATE and message. | none / portable | SDK |
| `stmt_attr_transport_failure` | A sidecar that dies during a forwarded attribute call is `SQL_ERROR`/`08S01` and shuts the sidecar down. | none / portable | SDK |

## Expected outcomes

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `SQLSetStmtAttr(APP_ROW_DESC, explicit desc)` | `SQL_SUCCESS` | — | return, sql_state |
| `SQLGetStmtAttr(APP_ROW_DESC)` after assignment | `SQL_SUCCESS` | — | return; handle non-null |
| `SQLGetDescField(returned ARD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 4 |
| `SQLSetStmtAttr(APP_PARAM_DESC, explicit desc)` | `SQL_SUCCESS` | — | return, sql_state |
| `SQLGetDescField(returned APD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 4 |
| `SQLSetStmtAttr(APP_ROW_DESC, SQL_NULL_DESC)` | `SQL_SUCCESS` | — | return, sql_state |
| `SQLGetDescField(reverted ARD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 1 |
| `SQLSetStmtAttr(APP_ROW_DESC, implicit APD)` | `SQL_ERROR` | `HY017` | return, sql_state |
| `SQLSetStmtAttr(APP_ROW_DESC, explicit desc from another connection)` | `SQL_ERROR` | `HY024` | return, sql_state (reference-derived; no capture) |
| `SQLSetStmtAttr(IMP_ROW_DESC / IMP_PARAM_DESC, any value)` | `SQL_ERROR` | `HY017` | return, sql_state |
| `SQLFreeHandle(SQL_HANDLE_DESC, associated desc)` | `SQL_SUCCESS` | — | return |
| `SQLGetDescField(reverted ARD/APD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 1 |
| `SQLSetStmtAttr(NOSCAN, ON)` | `SQL_SUCCESS` | — | return; report has `request set_attribute` |
| `SQLGetStmtAttr(NOSCAN)` | `SQL_SUCCESS` | — | return, value 1; report has `request get_attribute` |
| `SQLSetStmtAttr(USE_BOOKMARKS, SQL_UB_ON / SQL_UB_FIXED / SQL_UB_VARIABLE)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLGetStmtAttr(USE_BOOKMARKS)` after `SQL_UB_OFF` | `SQL_SUCCESS` | — | return, value 0 |
| `SQLSetStmtAttr(USE_BOOKMARKS, 99)` (undefined value) | `SQL_ERROR` | `HY024` | return, sql_state |
| `SQLSetStmtAttr(ASYNC_ENABLE, ON)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLGetStmtAttr(ASYNC_ENABLE)` | `SQL_SUCCESS` | — | return, value 0 |
| `SQLSetStmtAttr(KEYSET_SIZE, 5)` | `SQL_SUCCESS_WITH_INFO` | `01S02` | return, sql_state |
| `SQLGetStmtAttr(KEYSET_SIZE)` | `SQL_SUCCESS` | — | return, value 0 |
| `SQLSetStmtAttr(ENABLE_AUTO_IPD, 1)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLGetStmtAttr(ENABLE_AUTO_IPD)` | `SQL_SUCCESS` | — | return, value 0 |
| `SQLSetStmtAttr(METADATA_ID / MAX_LENGTH / SIMULATE_CURSOR, any)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLGetStmtAttr(METADATA_ID / MAX_LENGTH / SIMULATE_CURSOR)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLSetStmtAttr(param/bookmark attribute, any)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLGetStmtAttr(param/bookmark attribute)` | `SQL_ERROR` | `HYC00` | return, sql_state |
| `SQLSetStmtAttr(NOSCAN, 2)` (invalid discrete value) | `SQL_ERROR` | `HY024` | return, sql_state |
| `SQLSetStmtAttr(unknown)` / `SQLGetStmtAttr(unknown)` | `SQL_ERROR` | `HY092` | return, sql_state |
| `SQLSetStmtAttr(MAX_ROWS, 3)` and get | `SQL_SUCCESS` | — | return, value 3; no report line |
| `SQLSetStmtAttr(QUERY_TIMEOUT, 5)` and get | `SQL_SUCCESS` | — | return, value 5; no report line |
| mock `set-attribute-fail`, `SQLSetStmtAttr(NOSCAN, ON)` | `SQL_ERROR` | `HY000` (mock `MOCK_SIDECAR_SQLSTATE`) | return, sql_state, mock message |
| mock `get-attribute-fail`, `SQLGetStmtAttr(NOSCAN)` | `SQL_ERROR` | `HY000` | return, sql_state, mock message |
| forwarded call after the sidecar exits | `SQL_ERROR` | `08S01` | return, sql_state |

## Replay plan

- `DriverApi` methods needed: the existing `set_stmt_attr_handle`,
  `get_stmt_attr_handle`, `free_handle`, and `get_desc_field_numeric`; the
  runner's `desc` and `null` value kinds cover every captured step. No new
  scenario is added, so the replay runner, `SUPPORTED_CALLS`, and `KNOWN_CALLS`
  are unchanged.
- Replay test location and scenario filter: `test-harness/src/function_baseline_replay.rs`
  replays every `replay == "flex" && portability == "portable"` scenario.
  `set_stmt_attr_app_row_desc_implicit_apd` is `dm` and never replays.
- `PENDING_REPLAY` entries this spec adds or removes: none. At HEAD the four
  descriptor-assignment scenarios are already golden
  (`set_stmt_attr_app_descriptor_assignment`,
  `set_stmt_attr_app_desc_assignment_round_trip`,
  `set_stmt_attr_app_desc_revert_to_implicit`,
  `free_desc_dissociates_app_descriptors`), and
  `set_stmt_attr_app_row_desc_implicit_apd` stays `dm`. The forwarded-policy
  rows add no `ScenarioDefinition`.
- Scenario outcomes: the five captured scenarios keep their existing
  classifications (four golden, one `dm`); every forwarded-policy row is
  `replay: none` / `portability: portable`, is not replayed by `--replay`, and
  is not pending.
- Assertions: `step_matches` over return, SQLSTATE, and the recorded `result`
  values for the captured scenarios; direct `assert_eq!` and
  `expect_sqlstate` for the host/ABI rows, plus `SidecarConfig::reported()` for
  the report lines and `SidecarConfig::set_mode` for the fault modes.

## Conflicts / pending

- No capture/reference conflict: SQLSRV32 returns `SQL_SUCCESS` for the
  descriptor assignment, `HY017` for the implicit APD, and dissociates on
  `SQL_NULL_DESC` and on descriptor free, matching the reference.
- No new SQL Server capture is expected. The forwarded attribute values are
  driver-defined; the reference is explicit for the `HYC00`/`HY024`/`01S02`/
  `HY092` states, so it decides them and the mock's report/fault mode is the
  forwarding oracle. The host cannot be pre-checking because the fault-mode
  test feeds a host-legal value and requires the sidecar's failure.
- `HY024` (explicit descriptor on another connection) is reference-derived:
  the capture context and the replay state hold one connection, so a
  two-connection capture could not replay. The host verifies the descriptor's
  connection and returns `HY024`.
- The `HY017` scenario is `dm`: the captured diagnostic is
  `[Microsoft][ODBC Driver Manager] Invalid use of an automatically-allocated
  descriptor handle`. The direct-FFI rule is reference-derived and host-tested.
- `QUERY_TIMEOUT` and `ROW_ARRAY_SIZE` no longer substitute in this driver:
  the reference's `01S02` clauses are conditional on data-source minimums and
  maximums that this driver does not define, so every non-negative timeout and
  every array size at least 1 is stored. The earlier spec rows (`0` only and
  "2 substitutes to 1") were stale; this spec matches the reference and the
  current tests. No behavior change.
- The forwarded attributes serialize through the environment channel, so a
  transport failure is `08S01` and a malformed reply is `HY000` (ADR 0012
  decision 5); the connection forms are unchanged in this slice.

## Conformance tests

- `test-harness/tests/statement_attributes.rs::statement_attributes` (extended)
  — the host-owned defaults, read-backs, the `SQL_ATTR_MAX_ROWS` cursor cap
  (within a page, restored to unlimited, and the `01S02` set on an open cursor),
  the `01S02` cursor substitutions, the `24000`/`HY011` sequencing gates, and
  every host-owned error path in the table.
- `test-harness/tests/statement_attributes.rs::statement_attributes_forwarded`
  (new) — the forwarded policy table: `NOSCAN` round-trip; `USE_BOOKMARKS`
  `ON`/`FIXED`/`VARIABLE` `HYC00`; `ASYNC_ENABLE` on `HYC00`; positive
  `KEYSET_SIZE` `01S02` and reads back 0;
  `ENABLE_AUTO_IPD` 1 `HYC00`; `METADATA_ID`/`MAX_LENGTH`/`SIMULATE_CURSOR`
  `HYC00` on set and get; the eight parameter-array/bookmark-pointer attributes
  `HYC00` on set and get; invalid discrete values `HY024`; unknown `HY092` on
  set and get.
- `test-harness/tests/statement_attributes.rs::statement_attributes_forwarded_are_reported`
  (new) — `MOCK_SIDECAR_REPORT` contains `request set_attribute` and
  `request get_attribute` for a `NOSCAN` round-trip, and no such line for a
  host-owned `MAX_ROWS`/`QUERY_TIMEOUT` round-trip.
- `test-harness/tests/statement_attributes.rs::statement_attributes_sidecar_failure_is_mapped`
  (new) — with `MOCK_SIDECAR_MODE=set-attribute-fail` and `get-attribute-fail`,
  a host-legal `NOSCAN` set/get returns `SQL_ERROR` with the mock's
  `MOCK_SIDECAR_SQLSTATE` and message, proving the host maps the reply.
- `test-harness/tests/statement_attributes.rs::statement_row_number` (unchanged)
  — the live row number and its seven `24000` states.
- `test-harness/tests/statement_attributes.rs::{explicit_application_descriptors_round_trip_and_revert, explicit_application_descriptor_errors, explicit_ard_routes_bindings_headers_and_fetch, explicit_apd_routes_parameter_bindings_and_execute, explicit_descriptor_is_visible_across_statements, freeing_an_explicit_descriptor_dissociates_every_statement}`
  — the host-owned descriptor assignment (unchanged).
- `sdk/abi-tests/tests/statement.rs::attributes_through_the_dll` (extended) —
  the same host-owned and forwarded policy through the real DLL and C ABI,
  including that the four entrypoints are exported.
- `sdk/abi-tests/tests/statement.rs::{set_stmt_attr_row_bind_type_through_the_dll, set_stmt_attr_row_bind_offset_ptr_through_the_dll, fetch_applies_bind_offset_through_the_dll}` — the two host-owned attributes and the fetch address arithmetic through the DLL.
- `sdk/abi-tests/tests/statement.rs::wide_attributes_through_the_dll` (updated)
  — `ROW_ARRAY_SIZE` 2 stores and reads back 2, `QUERY_TIMEOUT` 5 stores and
  reads back 5, and the forwarded `HYC00`/`HY092` rows through the W forms.
- `samples/rust-sample/src/controller/statement_handler.rs` `#[cfg(test)]`
  `set_attribute_policy` / `get_attribute_policy` — the policy table at the
  backend/router boundary.
- `samples/csharp-sample/test/Controller/AttributePolicyTests.cs` (new) — the
  same policy through `StatementHandler`.
- `samples/java-sample/src/test/java/dev/flexconnect/odbc/controller/AttributePolicyTest.java`
  (new) — the same policy through the router.
- Cross-implementation: `flex-odbc-test-harness` with `--library` or `--dll`
  and `FLEX_ODBC_CONFORMANCE_SIDECARS` runs the ANSI attribute surface against
  each sample; the samples answer the new messages with the policy table.
- `test-harness/tests/connection_attributes.rs` — the connection attributes
  stay host-local and unchanged.
- `sdk/src/odbc/attributes.rs` unit tests pin the host-owned tables and the
  output widths.
- `test-harness/tests/connection_get_functions.rs` reports the four functions
  as supported and keeps the whole supported-function surface pinned.

## Deferred

- APD/parameter bind offsets and types and parameter arrays; those attributes
  stay `HYC00` (now returned by the sidecar). Row-wise binding and
  `SQL_ATTR_ROW_BIND_OFFSET_PTR` are specified in
  `docs/test-specs/phase-5/sql-row-wise-binding.md`, and array binding, block
  cursors, `SQL_ATTR_ROWS_FETCHED_PTR`, and `SQL_ATTR_ROW_STATUS_PTR` in
  `docs/test-specs/phase-5/sql-array-binding.md` (both reference-derived, no
  capture). Explicit application-descriptor assignment is specified in this
  file; `SQL_ATTR_IMP_ROW_DESC`/`SQL_ATTR_IMP_PARAM_DESC` remain `HY017`.
- The `...W` statement attribute entrypoints have landed and are behaviorally
  identical to ANSI because no accepted statement attribute is character-valued
  (`wide-attributes.md`).
- The connection attribute forms (`SQLSetConnectAttr`/`SQLGetConnectAttr` and
  their `...W` forms) stay host-local until
  `5-sql-connect-attr-sidecar-passthrough` reuses the same messages.
- `SQL_ATTR_ASYNC_ENABLE`/`SQL_ATTR_QUERY_TIMEOUT` behavior awaits cancellation
  and timeouts (#1, ADR 0002); the timeout is still the request deadline.
