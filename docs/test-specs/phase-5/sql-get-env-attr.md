# SQLGetEnvAttr and SQLSetEnvAttr (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetenvattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetenvattr-function?view=sql-server-ver17
  (the attribute list, defaults, and setter rules)
- https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/retrieving-output-parameters-using-sqlgetdata?view=sql-server-ver17
  (the `SQL_PARAM_DATA_AVAILABLE` function-sequence whitelist)
- Both syntax pages were re-fetched 2026-12-10; the streamed-output
  whitelist page was fetched 2026-12-24 for the digest below.

## Reference digest
Verbatim from the pages above. Do not paraphrase.

### Syntax
```cpp
SQLRETURN SQLGetEnvAttr(
     SQLHENV        EnvironmentHandle,
     SQLINTEGER     Attribute,
     SQLPOINTER     ValuePtr,
     SQLINTEGER     BufferLength,
     SQLINTEGER *   StringLengthPtr);
```

### Arguments
*EnvironmentHandle* [Input] Environment handle.

*Attribute* [Input] Attribute to retrieve.

*ValuePtr* [Output] Pointer to a buffer in which to return the current value of
the attribute specified by *Attribute*.

If *ValuePtr* is NULL, *StringLengthPtr* will still return the total number of
bytes (excluding the null-termination character for character data) available to
return in the buffer pointed to by *ValuePtr*.

*BufferLength* [Input] If *ValuePtr* points to a character string, this argument
should be the length of \**ValuePtr*. If \**ValuePtr* is an integer,
*BufferLength* is ignored. If \**ValuePtr* is a Unicode string (when calling
**SQLGetEnvAttrW**), the *BufferLength* argument must be an even number. If the
attribute value is not a character string, *BufferLength* is unused.

*StringLengthPtr* [Output] A pointer to a buffer in which to return the total
number of bytes (excluding the null-termination character) available to return
in *\*ValuePtr*. If the attribute value is a character string and the number of
bytes available to return is greater than or equal to *BufferLength*, the data
in *\*ValuePtr* is truncated to *BufferLength* minus the length of a
null-termination character and is null-terminated by the driver.

### Returns
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_ERROR, or
SQL_INVALID_HANDLE.

### SQLSTATE
When **SQLGetEnvAttr** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_ENV and a *Handle* of *EnvironmentHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLGetEnvAttr** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The data returned in *\*ValuePtr* was truncated to be *BufferLength* minus the null-termination character. The length of the untruncated string value is returned in *\*StringLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) **SQL_ATTR_ODBC_VERSION** has not yet been set via **SQLSetEnvAttr**. You do not need to set **SQL_ATTR_ODBC_VERSION** explicitly if you are using **SQLAllocHandleStd**. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY092 | Invalid attribute/option identifier | The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC environment attribute for the version of ODBC supported by the driver but was not supported by the driver. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *EnvironmentHandle* does not support the function. |

`HY010`, `HY117`, and `IM001` are marked "(DM)"; `HY092` and `HYC00` are not.

### Comments (applicable rules)
For a list of attributes, see [SQLSetEnvAttr](sqlsetenvattr-function). There
are no driver-specific environment attributes. If *Attribute* specifies an
attribute that returns a string, *ValuePtr* must be a pointer to a buffer in
which to return the string. The maximum length of the string, including the
null-termination byte, will be *BufferLength* bytes.

**SQLGetEnvAttr** can be called at any time between the allocation and the
freeing of an environment handle. All environment attributes successfully set by
the application for the environment persist until **SQLFreeHandle** is called on
the *EnvironmentHandle* with a *HandleType* of SQL_HANDLE_ENV. More than one
environment handle can be allocated simultaneously in ODBC 3*.x*. An
environment attribute on one environment is not affected when another
environment has been allocated.

Note

The SQL_ATTR_OUTPUT_NTS environment attribute is supported by
standards-compliant applications. When **SQLGetEnvAttr** is called, the ODBC
3*.x* Driver Manager always returns SQL_TRUE for this attribute.
SQL_ATTR_OUTPUT_NTS can be set to SQL_TRUE only by a call to **SQLSetEnvAttr**.

### Attribute values (from the SQLSetEnvAttr attribute table)

The `SQL_ATTR_ODBC_VERSION`, `SQL_ATTR_OUTPUT_NTS`, and `SQL_ATTR_CP_MATCH`
rows are verbatim; the `SQL_ATTR_CONNECTION_POOLING` row is abbreviated because
its values are not exercised. The `SQL_ATTR_CP_MATCH` row is the basis for the
CP_MATCH decision below.

| *Attribute* | *ValuePtr*contents |
| --- | --- |
| SQL\_ATTR\_ODBC\_VERSION (ODBC 3.0) | A 32-bit integer that determines whether certain functionality exhibits ODBC *2.x* behavior or ODBC *3.x* behavior. The following values are used to set the value of this attribute: SQL\_OV\_ODBC3\_80 = The Driver Manager and driver exhibit the following ODBC 3.8 behavior: - The driver returns and expects ODBC *3.x* codes for date, time, and timestamp.- The driver returns ODBC *3.x* SQLSTATE codes when **SQLError**, **SQLGetDiagField**, or **SQLGetDiagRec** is called.- The *CatalogName* argument in a call to **SQLTables** accepts a search pattern.- The Driver Manager supports C data type extensibility. For more information about C data type extensibility, see [C Data Types in ODBC](../develop-app/c-data-types-in-odbc). For more information, see [What's New in ODBC 3.8](../what-s-new-in-odbc-3-8). SQL\_OV\_ODBC3 = The Driver Manager and driver exhibit the following ODBC *3.x* behavior: - The driver returns and expects ODBC *3.x* codes for date, time, and timestamp.- The driver returns ODBC *3.x* SQLSTATE codes when **SQLError**, **SQLGetDiagField**, or **SQLGetDiagRec** is called.- The *CatalogName* argument in a call to **SQLTables** accepts a search pattern.- The Driver Manager does not support C data type extensibility. SQL\_OV\_ODBC2 = The Driver Manager and driver exhibit the following ODBC *2.x* behavior. This is especially useful for an ODBC *2.x* application working with an ODBC *3.x* driver. - The driver returns and expects ODBC *2.x* codes for date, time, and timestamp.- The driver returns ODBC *2.x* SQLSTATE codes when **SQLError**, **SQLGetDiagField**, or **SQLGetDiagRec** is called.- The *CatalogName* argument in a call to **SQLTables** does not accept a search pattern.- The Driver Manager does not support C data type extensibility. An application must set this environment attribute before it calls any function that has an SQLHENV argument, or the call will return SQLSTATE HY010 (Function sequence error). It is driver-specific whether additional behavior exists for these environmental flags. - For more information, see [Declaring the Application's ODBC Version](../develop-app/declaring-the-application-s-odbc-version) and [Behavioral Changes](../develop-app/behavioral-changes). |
| SQL\_ATTR\_OUTPUT\_NTS (ODBC 3.0) | A 32-bit integer that determines how the driver returns string data. If SQL_TRUE, the driver returns string data null-terminated. If SQL_FALSE, the driver does not return string data null-terminated. This attribute defaults to SQL_TRUE. A call to **SQLSetEnvAttr** to set it to SQL_TRUE returns SQL_SUCCESS. A call to **SQLSetEnvAttr** to set it to SQL_FALSE returns SQL_ERROR and SQLSTATE HYC00 (Optional feature not implemented). |
| SQL\_ATTR\_CONNECTION\_POOLING (ODBC 3.8) | A 32-bit SQLUINTEGER value that enables or disables connection pooling at the environment level. ... SQL_ATTR_CONNECTION_POOLING is implemented inside the Driver Manager. A driver does not need to implement SQL_ATTR_CONNECTION_POOLING. |
| SQL\_ATTR\_CP\_MATCH (ODBC 3.0) | A 32-bit SQLUINTEGER value that determines how a connection is chosen from a connection pool. When **SQLConnect** or **SQLDriverConnect** is called, the Driver Manager determines which connection is reused from the pool. The Driver Manager tries to match the connection options in the call and the connection attributes set by the application to the keywords and connection attributes of the connections in the pool. The value of this attribute determines the level of precision of the matching criteria. The following values are used to set the value of this attribute: SQL\_CP\_STRICT\_MATCH = Only connections that exactly match the connection options in the call and the connection attributes set by the application are reused. This is the default. SQL\_CP\_RELAXED\_MATCH = Connections with matching connection string keywords can be used. Keywords must match, but not all connection attributes must match. For more information about how the Driver Manager performs the match in connecting to a pooled connection, see [SQLConnect](sqlconnect-function). For more information about connection pooling, see [ODBC Connection Pooling](../develop-app/driver-manager-connection-pooling). |

From the Comments section: "Connection attributes cannot be set by a call to
**SQLSetEnvAttr**. Trying to do this will return SQLSTATE HY092 (Invalid
attribute/option identifier)."

### `SQL_OV_ODBC3_80` on an ODBC 3.5 driver (decided)

The setter page lists `SQL_OV_ODBC3_80` because the page covers ODBC 3.8. This
driver's conformance target is ODBC 3.5 and its `SQL_DRIVER_ODBC_VER` answer is
`"03.50"`, so `SQL_OV_ODBC3_80` (380) is not a value for the supported version.
The outcome is pinned by two verbatim rows:

- `HY024` (SQLSTATE): "Given the specified *Attribute* value, an invalid value
  was specified in *ValuePtr*."
- `SQL_DRIVER_ODBC_VER` (SQLGetInfo): "However, a driver that supports C data
  type extensibility must return 3.8 (or higher) when an application calls
  **SQLSetEnvAttr** to set SQL_ATTR_ODBC_VERSION to 3.8."

This driver does not implement C data type extensibility, so the ODBC 3.8
requirement does not apply. **Decision: `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION,
SQL_OV_ODBC3_80)` returns `SQL_ERROR`/`HY024` and never stores or reports 380.**
The `01S02` substitute-value row is for a supported attribute value the driver
cannot honor, not for a value from a later ODBC version; substituting 3.8 with
3.x would misreport the requested behavior, so it is not the reference-mandated
outcome here. A rejected 380 leaves the stored version unchanged, and
`SQLGetEnvAttr` keeps reporting the previous `SQL_OV_ODBC2`/`SQL_OV_ODBC3`
value; the host never reports `SQL_OV_ODBC3_80` (380).

### SQLSetEnvAttr syntax and arguments (setter page, fetched 2026-12-10)
```cpp
SQLRETURN SQLSetEnvAttr(
     SQLHENV      EnvironmentHandle,
     SQLINTEGER   Attribute,
     SQLPOINTER   ValuePtr,
     SQLINTEGER   StringLength);
```

*EnvironmentHandle* [Input] Environment handle.

*Attribute* [Input] Attribute to set, listed in "Comments."

*ValuePtr* [Input] Pointer to the value to be associated with *Attribute*.
Depending on the value of *Attribute*, *ValuePtr* will be a 32-bit integer value
or point to a null-terminated character string.

*StringLength* [Input] If *ValuePtr* points to a character string or a binary
buffer, this argument should be the length of \**ValuePtr*. For character
string data, this argument should contain the number of bytes in the string.

If *ValuePtr* is an integer, *StringLength* is ignored.

### Returns (setter)
SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE (setter, verbatim)
When **SQLSetEnvAttr** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_ENV and a *Handle* of *EnvironmentHandle*. The
following table lists the SQLSTATE values typically returned by
**SQLSetEnvAttr** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise. If a driver does not support an environment attribute,
the error can be returned only during connect time.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr* and substituted a similar value. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | The Attribute argument identified an environment attribute that required a string value, and the *ValuePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) A connection handle has been allocated on *EnvironmentHandle*. (DM) **SQL\_ATTR\_ODBC\_VERSION** has not been set with **SQLSetEnvAttr** and *Attribute* is not equal to **SQL\_ATTR\_ODBC\_VERSION**. You do not need to set **SQL\_ATTR\_ODBC\_VERSION** explicitly if you are using **SQLAllocHandleStd**. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. |
| HY090 | Invalid string or buffer length | The *StringLength* argument was less than 0 but was not SQL\_NTS. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC environment attribute for the version of ODBC supported by the driver, but was not supported by the driver. (DM) The *Attribute* argument was SQL\_ATTR\_OUTPUT\_NTS, and *ValuePtr* was SQL\_FALSE. |

Only `HY009`, `HY010`, `HY024`, `HY092`, and `HYC00` apply to the attributes
this spec covers. `HY090` needs a string/binary `StringLength`, which is
ignored for an integer `ValuePtr`; `01S02` is a substitution this host never
makes; and this host has no allocation or suspended-transaction path here. The
`HYC00` row's first sentence carries no "(DM)" marker: it is the driver outcome
for a valid-but-unsupported attribute, and it is the basis for the CP_MATCH
decision below. The "(DM)" marker on the second sentence scopes only the
Driver Manager's `SQL_ATTR_OUTPUT_NTS`/`SQL_FALSE` case. The `HY092` row is
marked "(DM)" in full and applies to an attribute "not valid for the version of
ODBC supported by the driver" — that is, an attribute above the driver's
version, not one the driver merely does not implement.

### Comments (setter rules)
An application can call **SQLSetEnvAttr** only if no connection handle is
allocated on the environment. All environment attributes successfully set by
the application for the environment persist until **SQLFreeHandle** is called
on the environment. More than one environment handle can be allocated
simultaneously in ODBC *3.x*.

The format of information set through *ValuePtr* depends on the specified
*Attribute*. **SQLSetEnvAttr** will accept attribute information in one of two
different formats: a null-terminated character string or a 32-bit integer
value. The format of each is noted in the attribute's description.

There are no driver-specific environment attributes.

Connection attributes cannot be set by a call to **SQLSetEnvAttr**. Trying to
do this will return SQLSTATE HY092 (Invalid attribute/option identifier).

For `SQL_ATTR_OUTPUT_NTS`, *ValuePtr* is a 32-bit integer value, not a pointer
to one: the integer is passed in the pointer argument and *StringLength* is
ignored. The attribute-table row (above, quoted from the setter page) is the
rule: `SQL_TRUE` returns `SQL_SUCCESS`; `SQL_FALSE` returns `SQL_ERROR` and
`HYC00`.

### `SQL_ATTR_CP_MATCH` on the setter and getter (decided)

**Decision: both `SQLSetEnvAttr` and `SQLGetEnvAttr` return `SQL_ERROR`/`HYC00`
for `SQL_ATTR_CP_MATCH` (202). One rule, both entrypoints.**

Reference basis:

- `SQL_ATTR_CP_MATCH` is "(ODBC 3.0)" in the attribute table, so it is a valid
  environment attribute for this driver's ODBC 3.5 target.
- The setter's `HYC00` row's first sentence carries no "(DM)" marker and is
  the driver outcome: "The value specified for the argument *Attribute* was a
  valid ODBC environment attribute for the version of ODBC supported by the
  driver, but was not supported by the driver." The "(DM)" marker attaches
  only to the second sentence (`SQL_ATTR_OUTPUT_NTS`/`SQL_FALSE`).
- The setter's `HY092` row applies to an attribute "not valid for the version
  of ODBC supported by the driver". `SQL_ATTR_CP_MATCH` is ODBC 3.0, inside the
  supported version, so it is not an `HY092` identifier.
- The attribute-table row says "the Driver Manager determines which connection
  is reused from the pool", so the driver does not implement the attribute and
  reports the valid-but-unsupported state. The getter page lists the same
  attributes ("For a list of attributes, see SQLSetEnvAttr") and its `HYC00`
  row is unmarked, so the same state applies to the getter.

The setter page's generic "If a driver does not support an environment
attribute, the error can be returned only during connect time" does not change
this: the specific attribute table returns `HYC00` from the `SQLSetEnvAttr`
call for the `SQL_ATTR_OUTPUT_NTS`/`SQL_FALSE` case, and this host implements
the environment attributes locally with no Driver Manager to defer to, so the
set-time `HYC00` is the reference-consistent outcome. The `HY092` fall-through
stays for an undeclared id, a connection attribute, and the ODBC 3.8
`SQL_ATTR_CONNECTION_POOLING` — the last is above the 3.5 version and therefore
"not valid for the version". That version boundary is why the two
Driver-Manager-owned attributes differ: `SQL_ATTR_CP_MATCH` is valid for 3.5
but unsupported (`HYC00`), while `SQL_ATTR_CONNECTION_POOLING` is not valid for
3.5 (`HY092`).

### `SQL_PARAM_DATA_AVAILABLE` function-sequence whitelist (fetched 2026-12-24)

Verbatim from "Retrieving Output Parameters Using SQLGetData" (the section on
retrieving streamed output parameters):

> After **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** returns SQL\_PARAM\_DATA\_AVAILABLE, a function sequence error will result if an application calls a function that is not in the following list:
>
> - **SQLAllocHandle** / **SQLAllocHandleStd**
> - **SQLDataSources** / **SQLDrivers**
> - **SQLGetInfo** / **SQLGetFunctions**
> - **SQLGetConnectAttr** / **SQLGetEnvAttr** / **SQLGetDescField** / **SQLGetDescRec**
> - **SQLNumParams**
> - **SQLDescribeParam**
> - **SQLNativeSql**
> - **SQLParamData**
> - **SQLMoreResults**
> - **SQLGetDiagField** / **SQLGetDiagRec**
> - **SQLCancel**
> - **SQLCancelHandle** (with statement handle)
> - **SQLFreeStmt** (with Option = SQL\_CLOSE, SQL\_DROP or SQL\_UNBIND)
> - **SQLCloseCursor**
> - **SQLDisconnect**
> - **SQLFreeHandle** (with HandleType = SQL\_HANDLE\_STMT)
> - **SQLGetStmtAttr**

`SQLGetEnvAttr` is in the list; `SQLSetEnvAttr` is not (nor are
`SQLSetConnectAttr`/`SQLSetStmtAttr`). The SQLSetEnvAttr `HY010` row's
"Function sequence error" is the SQLSTATE the reference gives for a function
called out of sequence; the SQL_NEED_DATA phase uses the same gate (see
`docs/test-specs/phase-10/call-lifetime.md` and
`docs/test-specs/phase-3/sql-param-data-put-data.md`).

## Scope

Host-local: `SQLGetEnvAttr` reads the environment's stored attribute state and
sends no sidecar frame, like `SQLGetStmtAttr`. The value it returns for
`SQL_ATTR_ODBC_VERSION` is the `Env.odbc_version` field in
`sdk/src/odbc/handles/env.rs`, set by `SQLSetEnvAttr` in
`sdk/src/odbc/ffi/env.rs`. The `SQLSetEnvAttr(SQL_ATTR_CP_MATCH)` arm is also
host-local and sends no frame. No proto/wire request, mock-sidecar change, or
sample change applies, and no SQL Server capture can assert a host-defined
value.

There is no wide form. Environment attributes are integer-valued, so the
reference's `SQLGetEnvAttrW` mention is boilerplate; `SQLGetEnvAttr` takes only
handles and numerics, and the reference's wide-entrypoint list does not include
it. The same holds for `SQLSetEnvAttr`.

### Setter policy

- `SQLSetEnvAttr(SQL_ATTR_OUTPUT_NTS, SQL_TRUE)` is `SQL_SUCCESS`. It sends no
  sidecar frame and stores no state: the getter's fixed `SQL_TRUE` is
  unchanged, and no other attribute or the ODBC version changes.
- It is allowed before or after a connection handle is allocated, and on a
  host-only configuration-failed environment, because it touches neither the
  sidecar nor a sequence-gated value. The reference's "only if no connection
  handle is allocated" rule and its `HY010` row are marked "(DM)"; this
  direct-FFI host does not reproduce that DM sequence screen for
  `SQL_ATTR_OUTPUT_NTS`. `SQL_ATTR_ODBC_VERSION` keeps its existing host
  `HY010`-after-connection gate (below).
- *ValuePtr* is the integer itself (cast into the pointer argument), not a
  pointer to it. A null `ValuePtr` is therefore the integer 0 (`SQL_FALSE`),
  and `HY009` does not apply: its row is limited to an attribute that requires
  a string value.
- `SQLSetEnvAttr(SQL_ATTR_OUTPUT_NTS, SQL_FALSE)` is `SQL_ERROR`/`HYC00` and
  changes no state. Any other integer (for example 2, -1, or a pointer to an
  integer rather than the integer itself) is `SQL_ERROR`/`HY024`.
- `SQLSetEnvAttr(SQL_ATTR_CP_MATCH, ...)` is `SQL_ERROR`/`HYC00` and stores no
  state: it is a valid ODBC 3.0 environment attribute the driver does not
  implement (the Driver Manager performs the match), the same outcome the
  getter returns. The attribute id is matched before the value, so any
  `ValuePtr` (including the defined `SQL_CP_STRICT_MATCH`/`SQL_CP_RELAXED_MATCH`
  and a null pointer) is `HYC00`.
- Any other attribute id (an undeclared id, a connection-attribute id, or the
  ODBC 3.8 `SQL_ATTR_CONNECTION_POOLING`, which is above the 3.5 version and so
  "not valid for the version") falls through the setter's unsupported-id
  `HY092` mapping, checked before the OUTPUT_NTS value. `SQL_ATTR_CP_MATCH` is
  not part of this fall-through.
- **Phase gate (`DEF-2026-12-23-sqlsetenvattr-streamed-phase-gate`).**
  `SQLSetEnvAttr` is `SQL_ERROR`/`HY010` on the environment handle while ANY
  live statement under ANY connection of the environment is in either:
  - the streamed-output phase — `SQL_PARAM_DATA_AVAILABLE` (101) is available,
    or `SQLParamData` returned `SQL_PARAM_DATA_AVAILABLE` for a streamed
    output parameter; or
  - the `SQL_NEED_DATA` (99) phase — a data-at-execution sequence is active.

  The gate runs after handle validation (a null, stale, or wrong-type handle
  is still `SQL_INVALID_HANDLE`) and after the environment diagnostic records
  are cleared, and before attribute/value validation and before any sidecar
  request or state change. It applies to every attribute id, including
  `SQL_ATTR_ODBC_VERSION`, `SQL_ATTR_OUTPUT_NTS`, `SQL_ATTR_CP_MATCH`, and an
  unknown id, so during a phase each of those returns `HY010` (not `HY024`,
  `HYC00`, `HY092`, or `SQL_SUCCESS`). The gate is environment-wide: a
  statement on any connection allocated on the environment triggers it, not
  only a statement on one connection. After the phase ends (the streamed
  output is consumed or discarded, or the data-at-execution sequence completes
  or is cancelled), the existing setter behavior above returns unchanged.
  `SQLGetEnvAttr` stays allowed during both phases (it is in the reference
  whitelist above) and is never gated.
- A null, freed (stale), or wrong-type handle is `SQL_INVALID_HANDLE`.
- The successful `SQL_ATTR_ODBC_VERSION` set still forwards a `set_env_attr`
  request to the sidecar (or stores locally on a host-only environment); the
  OUTPUT_NTS and CP_MATCH paths never send a frame.

### Attribute policy

- `SQL_ATTR_ODBC_VERSION` is supported and read back at 32-bit width. A
  freshly allocated environment reports `SQL_OV_ODBC3` (the host initializes
  `Env.odbc_version` to it). The reference's `HY010` "has not yet been set" is
  marked "(DM)" and is not produced by the driver; the reference also exempts
  `SQLAllocHandleStd` users, and the host's `SQLAllocHandle` establishes the
  ODBC 3 default. `BufferLength` and `StringLengthPtr` are unused. The getter
  reports 3 on the 3.x path (fresh or after a 3.x set) and 2 after an explicit
  `SQL_OV_ODBC2` set; a `SQL_OV_ODBC3_80` (380) set is rejected (see above) and
  is never stored or reported.
- `SQL_ATTR_OUTPUT_NTS` is supported and reports `SQL_TRUE` (`1`) at 32-bit
  width. Basis: the getter page says standards-compliant applications use it
  and the ODBC 3.x Driver Manager always returns `SQL_TRUE`; the
  `SQLSetEnvAttr` attribute table says the default is `SQL_TRUE` and only
  `SQL_TRUE` can be set. The host is also called directly (direct FFI and the
  ABI tests), so it reproduces the documented value. The value is fixed and
  stores no state.
- `SQL_ATTR_CP_MATCH` (202, ODBC 3.0) is a valid environment attribute for the
  driver's version but is implemented by the Driver Manager, not the driver;
  both entrypoints report `SQL_ERROR`/`HYC00` (valid attribute, not supported).
  See "`SQL_ATTR_CP_MATCH` on the setter and getter (decided)".
- `SQL_ATTR_CONNECTION_POOLING` (201) is an ODBC 3.8 attribute, above the
  ODBC 3.5 version the driver reports (`"03.50"`), so it is not valid for the
  supported version: `SQL_ERROR`/`HY092` (and the Driver Manager intercepts it
  in practice; the client-simulator's captured `SQL_ATTR_CONNECTION_POOLING`
  calls stay pending).
- Any other attribute (an undeclared id, or a connection attribute, which the
  `SQLSetEnvAttr` reference excludes from the environment surface with
  `HY092`) is `SQL_ERROR`/`HY092`. The getter page does not mark `HY092`
  "(DM)".
- `SQL_NO_DATA` is in the Returns list but is not produced here: every
  supported attribute has a value.
- A null `ValuePtr` is guarded, not an error. The SQLSTATE table has no
  `HY009`, and the null rule is about still returning the length in
  `StringLengthPtr` (unused for these integer attributes); the call returns
  `SQL_SUCCESS` and writes nothing.

## Scenarios
- `get_env_attr_odbc_version_default` - a freshly allocated environment that was never set reports `SQL_SUCCESS` with `SQL_OV_ODBC3`.
- `get_env_attr_odbc_version_round_trip` - a set to `SQL_OV_ODBC2` then `SQL_OV_ODBC3` (both before any connection) is read back as 2 then 3 with `SQL_SUCCESS`.
- `get_env_attr_odbc_version_after_connection` - after a DBC is allocated the getter still returns the stored version (`SQL_SUCCESS`); the getter is callable until the environment is freed.
- `get_env_attr_output_nts_is_true` - `SQL_ATTR_OUTPUT_NTS` reports `SQL_SUCCESS` with `SQL_TRUE` (1).
- `get_env_attr_null_value_ptr_guarded` - a null `ValuePtr` for `SQL_ATTR_ODBC_VERSION` and `SQL_ATTR_OUTPUT_NTS` is `SQL_SUCCESS` and writes nothing (no `HY009` in the table).
- `get_env_attr_integer_arguments_ignored` - `BufferLength` and a null or non-null `StringLengthPtr` are ignored for an integer attribute; the value is written at 32-bit width and the call is `SQL_SUCCESS`.
- `get_env_attr_host_only_environment` - an environment whose configuration failed (no sidecar, as in the existing host-only unit tests) still answers the version and output-NTS gets with `SQL_SUCCESS`, proving no sidecar frame.
- `get_env_attr_after_failed_set_keeps_previous` - a rejected `SQLSetEnvAttr` (bad version 99 or `SQL_OV_ODBC3_80`, `HY024`) leaves the stored value unchanged, so a subsequent get returns the prior version.
- `set_env_attr_odbc_version_80_is_hy024` - `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3_80 = 380)` is `SQL_ERROR`/`HY024` on a 3.5 driver and is never stored; a following get still reports the prior `SQL_OV_ODBC2`/`SQL_OV_ODBC3` value and never 380.
- `get_env_attr_valid_unsupported_attribute_is_hyc00` - `SQL_ATTR_CP_MATCH` (202, ODBC 3.0) is a valid environment attribute the driver does not support: `SQL_ERROR`/`HYC00`, the same outcome the setter returns.
- `get_env_attr_unknown_attribute_is_hy092` - an undeclared id, a connection-attribute id, and the ODBC 3.8 `SQL_ATTR_CONNECTION_POOLING` (201) are `SQL_ERROR`/`HY092`.
- `get_env_attr_invalid_handle` - a null handle, a freed (stale) environment token, and a DBC token passed as the environment handle are all `SQL_INVALID_HANDLE`.
- `set_env_attr_output_nts_true_is_success` - `SQL_ATTR_OUTPUT_NTS` set to `SQL_TRUE` is `SQL_SUCCESS` before any connection, sends no sidecar frame, and stores no state (the getter still reports `SQL_TRUE`).
- `set_env_attr_output_nts_false_is_hyc00` - `SQL_ATTR_OUTPUT_NTS` set to `SQL_FALSE` (including a null `ValuePtr`, which is the integer 0) is `SQL_ERROR`/`HYC00` and leaves the getter at `SQL_TRUE`.
- `set_env_attr_output_nts_other_value_is_hy024` - `SQL_ATTR_OUTPUT_NTS` set to any integer other than `SQL_TRUE`/`SQL_FALSE` (2, -1, or a pointer to an integer instead of the integer itself) is `SQL_ERROR`/`HY024` and stores no state.
- `set_env_attr_output_nts_after_connection_is_allowed` - after a DBC is allocated, the OUTPUT_NTS `SQL_TRUE` set is still `SQL_SUCCESS` (not sequence-gated), while the unchanged `SQL_ATTR_ODBC_VERSION` set remains `SQL_ERROR`/`HY010`.
- `set_env_attr_output_nts_on_host_only_env_succeeds` - a configuration-failed environment with no sidecar accepts the OUTPUT_NTS `SQL_TRUE` set with `SQL_SUCCESS` (and `SQL_FALSE` with `HYC00`), proving no frame is needed.
- `set_env_attr_output_nts_invalid_handle` - a null environment handle, a freed (stale) environment token, and a DBC token passed as the environment handle are all `SQL_INVALID_HANDLE`.
- `set_env_attr_cp_match_is_hyc00` - `SQL_ATTR_CP_MATCH` (202, ODBC 3.0) is a valid environment attribute the driver does not support: the defined `SQL_CP_STRICT_MATCH`/`SQL_CP_RELAXED_MATCH` values and a null `ValuePtr` are all `SQL_ERROR`/`HYC00`, stores no state, and matches the getter.
- `set_env_attr_unknown_attribute_is_hy092` - an undeclared id, a connection-attribute id, and the ODBC 3.8 `SQL_ATTR_CONNECTION_POOLING` are `SQL_ERROR`/`HY092`, checked before the OUTPUT_NTS value; `SQL_ATTR_CP_MATCH` is not part of this fall-through.
- `set_env_attr_is_hy010_during_streamed_output_phase` - while any live statement under any connection of the environment has a streamed output parameter available (`SQL_PARAM_DATA_AVAILABLE` phase), `SQLSetEnvAttr` for `SQL_ATTR_ODBC_VERSION`, `SQL_ATTR_OUTPUT_NTS` (`SQL_TRUE`), `SQL_ATTR_CP_MATCH`, and an unknown id is `SQL_ERROR`/`HY010` with no sidecar request and no state change; `SQLGetEnvAttr` stays allowed; after the phase ends the existing behavior returns.
- `set_env_attr_is_hy010_during_need_data_phase` - while any statement under any connection of the environment is in `SQL_NEED_DATA` (a data-at-execution parameter or column sequence is active), `SQLSetEnvAttr` for the same attribute ids is `SQL_ERROR`/`HY010` with no sidecar request and no state change; `SQLGetEnvAttr` stays allowed; after the sequence completes or is cancelled the existing behavior returns.
- `set_env_attr_after_phase_restores_behavior` - after the streamed-output phase or the `SQL_NEED_DATA` phase ends, `SQL_ATTR_OUTPUT_NTS` `SQL_TRUE` is `SQL_SUCCESS`, `SQL_ATTR_CP_MATCH` is `HYC00`, an unknown id is `HY092`, and `SQL_ATTR_ODBC_VERSION` keeps its existing after-connection `HY010` (it is no longer phase-gated); a rejected phase call left the stored version and output-NTS state unchanged.

## Expected outcomes
| Scenario | State | Return | SQLSTATE | Output |
| --- | --- | --- | --- | --- |
| `get_env_attr_odbc_version_default` | allocated, never set | `SQL_SUCCESS` | — | `SQL_OV_ODBC3` (3) |
| `get_env_attr_odbc_version_round_trip` | set 2, get; set 3, get | `SQL_SUCCESS` | — | 2, then 3 |
| `get_env_attr_odbc_version_after_connection` | DBC allocated, version set | `SQL_SUCCESS` | — | the stored version |
| `get_env_attr_output_nts_is_true` | allocated | `SQL_SUCCESS` | — | `SQL_TRUE` (1) |
| `get_env_attr_null_value_ptr_guarded` | null `ValuePtr` | `SQL_SUCCESS` | — | nothing written |
| `get_env_attr_integer_arguments_ignored` | arbitrary `BufferLength`, null/non-null length ptr | `SQL_SUCCESS` | — | value at 32-bit width |
| `get_env_attr_host_only_environment` | config-failed env, no sidecar | `SQL_SUCCESS` | — | 3 / 1 |
| `get_env_attr_after_failed_set_keeps_previous` | prior set, rejected set | `SQL_SUCCESS` | — | the prior version |
| `set_env_attr_odbc_version_80_is_hy024` | set `SQL_OV_ODBC3_80` (380) | `SQL_ERROR` | `HY024` | 380 never stored; getter reports the prior 2/3 |
| `get_env_attr_valid_unsupported_attribute_is_hyc00` | CP-match id 202 | `SQL_ERROR` | `HYC00` | not asserted; same outcome as the setter |
| `get_env_attr_unknown_attribute_is_hy092` | 12345 / connection-attr id / pooling id 201 | `SQL_ERROR` | `HY092` | not asserted |
| `get_env_attr_invalid_handle` | null / stale / DBC handle | `SQL_INVALID_HANDLE` | — | not asserted |
| `set_env_attr_output_nts_true_is_success` | allocated, never connected | `SQL_SUCCESS` | — | no frame; getter stays `SQL_TRUE` (1) |
| `set_env_attr_output_nts_false_is_hyc00` | `SQL_FALSE` / null `ValuePtr` | `SQL_ERROR` | `HYC00` | getter stays `SQL_TRUE` |
| `set_env_attr_output_nts_other_value_is_hy024` | 2 / -1 / pointer-as-integer | `SQL_ERROR` | `HY024` | no state change |
| `set_env_attr_output_nts_after_connection_is_allowed` | DBC allocated | `SQL_SUCCESS` | — | OUTPUT_NTS allowed; ODBC_VERSION set stays `HY010` |
| `set_env_attr_output_nts_on_host_only_env_succeeds` | config-failed env, no sidecar | `SQL_SUCCESS` | — | `SQL_FALSE` remains `HYC00` |
| `set_env_attr_output_nts_invalid_handle` | null / stale / DBC handle | `SQL_INVALID_HANDLE` | — | not asserted |
| `set_env_attr_cp_match_is_hyc00` | CP-match id 202, any value | `SQL_ERROR` | `HYC00` | not asserted; no state change; getter also `HYC00` |
| `set_env_attr_unknown_attribute_is_hy092` | 12345 / connection-attr id / pooling id 201 | `SQL_ERROR` | `HY092` | not asserted |
| `set_env_attr_is_hy010_during_streamed_output_phase` | streamed output available on a statement of the environment | `SQL_ERROR` | `HY010` | no request; no state change; every attribute id; `SQLGetEnvAttr` allowed |
| `set_env_attr_is_hy010_during_need_data_phase` | statement of the environment in `SQL_NEED_DATA` | `SQL_ERROR` | `HY010` | no request; no state change; every attribute id; `SQLGetEnvAttr` allowed |
| `set_env_attr_after_phase_restores_behavior` | phase ended | `SQL_SUCCESS` / `SQL_ERROR` | — / `HYC00`, `HY092`, `HY010` | OUTPUT_NTS true succeeds; CP_MATCH `HYC00`; unknown `HY092`; version unchanged |

Every scenario above - getter and setter - is `none` / `portable`: host-local,
no `ScenarioDefinition` and no capture. The output buffer is not asserted on
error because the reference does not define its contents. The successful
`SQL_ATTR_ODBC_VERSION` set still forwards its `set_env_attr` request to the
sidecar; the getter and the OUTPUT_NTS/CP_MATCH setters never do.

## Replay plan
- `DriverApi` methods needed: none. No `tools/sqlserver-baseline` scenario or
  function baseline is added, and `REQUIRED_SCENARIOS` is unchanged; the
  behavior is host-defined.
- Replay test location and scenario filter: a new
  `test-harness/tests/environment_attributes.rs` (SDK conformance, direct FFI)
  covers all twenty-three scenarios, using the harness FFI the way
  `connection_attributes.rs` and `statement_attributes.rs` do. The same states
  run through the real DLL and C ABI in `sdk/abi-tests/tests/connect.rs`
  (extend `allocates_sets_env_attr_and_frees_through_the_dll` or add an
  `environment_attributes_through_the_dll` test). No `--replay` scenario filter
  changes.
- **Phase gate (`DEF-2026-12-23-sqlsetenvattr-streamed-phase-gate`).** No
  replay scenario; host-local tests
  `set_env_attr_is_hy010_during_streamed_output_phase` in
  `test-harness/tests/statement_streamed_output.rs`,
  `set_env_attr_is_hy010_during_need_data_phase` in
  `test-harness/tests/need_data_gate.rs`, and
  `set_env_attr_after_phase_restores_behavior` in
  `test-harness/tests/environment_attributes.rs`. Each uses the mock sidecar;
  no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no capture.
  Outcome: red until the host adds the environment-wide phase gate in
  `sdk/src/odbc/ffi/env.rs`; green after implementation. Portability: portable
  (direct FFI and DM).
- Setter assertions the coder adds to
  `test-harness/tests/environment_attributes.rs` (reuse `set_env_attr(env,
  attribute, value)`, whose `SQLLEN` argument is cast to `SQLPOINTER` - the
  integer itself):
  - `set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_TRUE as SQLLEN)` is
    `SQL_SUCCESS`; the getter still returns `(SQL_SUCCESS, 1)`.
  - `set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_FALSE as SQLLEN)` is
    `SQL_ERROR` with `expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", ...)`;
    likewise a raw `SQLSetEnvAttr(env, SQL_ATTR_OUTPUT_NTS, null_mut(), 0)`.
  - `set_env_attr(env, SQL_ATTR_OUTPUT_NTS, 2)` / `-1` and a
    pointer-to-integer value are `SQL_ERROR` with `HY024`; the getter stays 1.
  - After `alloc_connect(env)`, the OUTPUT_NTS `SQL_TRUE` set is
    `SQL_SUCCESS`, and the unchanged `SQL_ATTR_ODBC_VERSION` set is
    `SQL_ERROR`/`HY010`.
  - An undeclared id, a connection-attribute id, and
    `SQL_ATTR_CONNECTION_POOLING` are `SQL_ERROR`/`HY092`.
  - `set_env_attr(env, SQL_ATTR_CP_MATCH, SQL_CP_STRICT_MATCH as SQLLEN)` and
    `SQL_CP_RELAXED_MATCH` (and a raw null `ValuePtr`) are `SQL_ERROR` with
    `expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", ...)`; the getter's
    `SQL_ATTR_CP_MATCH` is also `HYC00`, proving one rule for both.
  - In `get_env_attr_host_only_environment` (or a sibling test using
    `DriverConfigFixture::empty()`): the OUTPUT_NTS `SQL_TRUE` set is
    `SQL_SUCCESS` and `SQL_FALSE` is `HYC00`.
  - Null, freed (stale), and DBC-token environment handles are
    `SQL_INVALID_HANDLE` for the OUTPUT_NTS set.
- Unit tests in `sdk/src/odbc/ffi/env.rs` pin the same mapping at the FFI
  boundary: add `set_env_attr_output_nts_accepts_true_rejects_false_and_other`
  asserting `SQL_SUCCESS` for `SQL_TRUE`, `HYC00` for `SQL_FALSE`, `HY024` for
  any other integer, `HY092` for a foreign id, `HYC00` for `SQL_ATTR_CP_MATCH`
  (both defined values and a null `ValuePtr`), `SQL_INVALID_HANDLE` for
  null/freed/DBC handles, `SQL_SUCCESS` after `handles::alloc_dbc(env, 1)` for
  OUTPUT_NTS (with `set_env_attr_after_connection_is_a_sequence_error` still
  green for ODBC_VERSION), and `SQL_SUCCESS` on a `TestDriverKey::empty()`
  environment with `handles::lock(&env.sidecar).is_none()`. Keep the existing
  getter CP_MATCH `HYC00` unit test green so the two entrypoints are pinned to
  the same rule.
- Export/ABI bookkeeping for the coder: `SQLSetEnvAttr` and `SQLGetEnvAttr`
  are already exported, so no new symbol, `exported-symbols.txt`,
  `scripts/test.ps1`, or roadmap export-count change applies. `sdk/src/odbc/ffi/env.rs`
  keeps both under `guard_with_handle`, and unit tests there pin the policy.
- `PENDING_REPLAY` entries this spec adds or removes: none. The golden
  `flex`/`portable` set is unchanged, and no entry is pending.
- Assertions: plain Rust `assert_eq!` on the return code and
  `expect_sqlstate(SQL_HANDLE_ENV, env, "HY092"` / `"HYC00"`, ...)`, not
  `step_matches`. Read `SQL_ATTR_ODBC_VERSION` and `SQL_ATTR_OUTPUT_NTS` into a
  32-bit `SQLINTEGER`/`SQLUINTEGER`, with `BufferLength` set to its size and
  `StringLengthPtr` exercised as both null and non-null. `SQL_ATTR_CP_MATCH` is
  asserted only for the return code and `HYC00` from both entrypoints; its
  output buffer is not asserted because the call errors. The setter's
  `StringLength` is exercised as 0 and a non-zero value to prove it is
  ignored.
- Scenario outcomes: all twenty-three are `replay: none` / `portability: portable`
  (host-local, no `ScenarioDefinition`); none is replayed by `--replay` and
  none is pending. Concretely, `set_env_attr_output_nts_true_is_success`,
  `set_env_attr_output_nts_after_connection_is_allowed`, and
  `set_env_attr_output_nts_on_host_only_env_succeeds` are expected-success host
  assertions; `set_env_attr_output_nts_false_is_hyc00`,
  `set_env_attr_output_nts_other_value_is_hy024`,
  `set_env_attr_output_nts_invalid_handle`, `set_env_attr_cp_match_is_hyc00`,
  `set_env_attr_unknown_attribute_is_hy092`,
  `set_env_attr_is_hy010_during_streamed_output_phase`,
  `set_env_attr_is_hy010_during_need_data_phase`, and
  `set_env_attr_after_phase_restores_behavior` (expected-error for the
  phase-gated and rejected calls, expected-success for the restored
  `SQL_ATTR_OUTPUT_NTS` set) are host assertions; each is covered by the
  direct-FFI conformance tests, not `--replay`. The invalid-handle scenario is a direct-FFI conformance
  assertion, not a DM-screened capture. Unit tests in
  `sdk/src/odbc/info.rs` and `sdk/src/odbc/ffi/env.rs` follow the same
  expectations, including the `SQL_OV_ODBC3_80` rejection, the CP_MATCH
  `HYC00` rule, and the setter policy above.

## Conflicts / pending
- No reference/capture conflict: no capture exists for a host-defined value.
- The setter page's "If a driver does not support an environment attribute,
  the error can be returned only during connect time" is generic; the specific
  attribute table returns `HYC00` from the `SQLSetEnvAttr` call for the
  `SQL_ATTR_OUTPUT_NTS`/`SQL_FALSE` case, and this host has no Driver Manager
  to defer to. This is a within-page tension resolved by the more specific
  rule, not a two-page conflict, so the set-time `HYC00` for
  `SQL_ATTR_CP_MATCH` is the reference-consistent reading.
- The getter page assigns the always-`SQL_TRUE` `SQL_ATTR_OUTPUT_NTS` result to
  the Driver Manager. The host also serves direct-FFI callers, so it returns the
  documented `SQL_TRUE`; this stores no state and is independent of the setter
  policy above.
- Resolved by this task: the setter gap recorded in `docs/archive/deferred.md` (every
  `SQL_ATTR_OUTPUT_NTS` set returning `HY092`) becomes the setter policy above.
  `SQL_TRUE` is `SQL_SUCCESS`, `SQL_FALSE` is `HYC00`, other values are
  `HY024`, and the getter's fixed `SQL_TRUE` is independent and unchanged.
  The `docs/archive/deferred.md` open entry can be marked resolved after the coder
  lands the behavior.
- Resolved by this task: the getter/setter `SQL_ATTR_CP_MATCH` asymmetry
  recorded in `docs/archive/deferred.md` (2026-12-10) is decided to `HYC00` for both
  entrypoints, per "`SQL_ATTR_CP_MATCH` on the setter and getter (decided)".
  The setter's `HY092` fall-through stays for attributes not valid for the
  ODBC 3.5 version (an undeclared id, a connection attribute, and the ODBC 3.8
  `SQL_ATTR_CONNECTION_POOLING`). The `docs/archive/deferred.md` open entry can be
  marked resolved after the coder lands the setter arm.
- The setter's `HY092` row is marked "(DM)" in full; the `HYC00` row's
  "(DM)" marker scopes only its second sentence (`SQL_ATTR_OUTPUT_NTS`/
  `SQL_FALSE`), so the first sentence is the driver's valid-but-unsupported
  outcome. The host reproduces the `HY092` identifier for direct-FFI callers
  and the `HYC00` valid-but-unsupported state for `SQL_ATTR_CP_MATCH`. No
  capture contradicts these mappings, so no `PENDING_REPLAY` entry applies.
- The `docs/archive/deferred.md` `SQLSetEnvAttr` unknown-attribute deviation (captured
  `HY011` vs host `HY092`) is Driver-Manager behavior and is unchanged; no
  scenario here replays it.
- `HY010` (not yet set) is `(DM)` and is not produced; the host defaults to
  `SQL_OV_ODBC3`.
- **Resolved deviation (`DEF-2026-12-23-sqlsetenvattr-streamed-phase-gate`).**
  `SQLSetEnvAttr` is no longer callable while a statement of the environment
  has a streamed output parameter available; the reference's
  `SQL_PARAM_DATA_AVAILABLE` whitelist above omits it, so the call is
  `SQL_ERROR`/`HY010` with no request and no state change. The same gate
  applies in the `SQL_NEED_DATA` phase for parity with the statement,
  connection, and disconnect gates. The reference is silent on the exact
  validation order, so the host runs the gate after handle validation and
  diagnostic clear and before attribute/value validation, for every attribute
  id. `SQLGetEnvAttr` stays in the whitelist and is never gated. No capture
  contradicts this, so no `PENDING_REPLAY` entry applies.
