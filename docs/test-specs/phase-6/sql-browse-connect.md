# SQLBrowseConnect / SQLBrowseConnectW and SQLDriverConnect missing-UID prompt (Phase 6, merged task `sql-browse-connect`)

Task: `sql-browse-connect`. Branch: `feat/sql-browse-connect`.
Part 1 is `SQLBrowseConnect`/`SQLBrowseConnectW`; Part 2 is the
`SQLDriverConnect` missing-UID prompt recorded in
`DEF-2026-12-22-sql-driver-connect-pwd-without-uid-non-prompt` and updated in
`docs/test-specs/phase-6/sql-driver-connect-prompt-modes.md`.

Normative source: the Microsoft ODBC reference page below. This spec freezes
the additive wire shape, mock contract, and host validation details the
reference leaves driver-defined.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbrowseconnect-function?view=sql-server-ver17

## Reference digest

Verbatim from the page above. Do not paraphrase.

**Conformance** Version Introduced: ODBC 1.0 Standards Compliance: ODBC

**Summary** **SQLBrowseConnect** supports an iterative method of discovering
and enumerating the attributes and attribute values required to connect to a
data source. Each call to **SQLBrowseConnect** returns successive levels of
attributes and attribute values. When all levels have been enumerated, a
connection to the data source is completed and a complete connection string is
returned by **SQLBrowseConnect**. A return code of SQL\_SUCCESS or
SQL\_SUCCESS\_WITH\_INFO indicates that all connection information has been
specified and the application is now connected to the data source.

### Syntax

```cpp

SQLRETURN SQLBrowseConnect(
     SQLHDBC         ConnectionHandle,
     SQLCHAR *       InConnectionString,
     SQLSMALLINT     StringLength1,
     SQLCHAR *       OutConnectionString,
     SQLSMALLINT     BufferLength,
     SQLSMALLINT *   StringLength2Ptr);
```

### Arguments

*ConnectionHandle* [Input] Connection handle.

*InConnectionString* [Input] Browse request connection string (see "*InConnectionString* Argument" in "Comments").

*StringLength1* [Input] Length of \**InConnectionString* in characters.

*OutConnectionString* [Output] Pointer to a character buffer in which to return the browse result connection string (see "*OutConnectionString* Argument" in "Comments").

If *OutConnectionString* is NULL, *StringLength2Ptr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *OutConnectionString*.

*BufferLength* [Input] Length, in characters, of the \**OutConnectionString* buffer.

*StringLength2Ptr* [Output] The total number of characters (excluding null-termination) available to return in \**OutConnectionString*. If the number of characters available to return is greater than or equal to *BufferLength*, the connection string in \**OutConnectionString* is truncated to *BufferLength* minus the length of a null-termination character.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

### SQLSTATE

Diagnostics.

When **SQLBrowseConnect** returns SQL\_ERROR, SQL\_SUCCESS\_WITH\_INFO, or SQL\_NEED\_DATA, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_STMT and a *Handle of ConnectionHandle*. The following table lists the SQLSTATE values commonly returned by **SQLBrowseConnect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \**OutConnectionString* was not large enough to return the entire browse result connection string, so the string was truncated. The buffer \**StringLength2Ptr* contains the length of the untruncated browse result connection string. (Function returns SQL\_NEED\_DATA.) |
| 01S00 | Invalid connection string attribute | An invalid attribute keyword was specified in the browse request connection string (*InConnectionString*). (Function returns SQL\_NEED\_DATA.) An attribute keyword was specified in the browse request connection string (*InConnectionString*) that does not apply to the current connection level. (Function returns SQL\_NEED\_DATA.) |
| 01S02 | Value changed | The driver did not support the specified value of the *ValuePtr* argument in **SQLSetConnectAttr** and substituted a similar value. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
| 08002 | Connection name in use | (DM) The specified connection had already been used to establish a connection with a data source, and the connection was open. |
| 08004 | Server rejected the connection | The data source rejected the establishment of the connection for implementation-defined reasons. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was attempting to connect failed before the function completed processing. |
| 28000 | Invalid authorization specification | Either the user identifier or the authorization string or both, as specified in the browse request connection string (*InConnectionString*), violated restrictions defined by the data source. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | (DM) The Driver Manager was unable to allocate memory required to support execution or completion of the function. The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | An asynchronous operation was canceled by calling [SQLCancelHandle Function](sqlcancelhandle-function). Then, the original function was called again on the *ConnectionHandle*. An operation was canceled by calling **SQLCancelHandle** on the *ConnectionHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function (not this one) was called for the *ConnectionHandle* and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *StringLength1* was less than 0 and was not equal to SQL\_NTS. (DM) The value specified for argument *BufferLength* was less than 0. |
| HY114 | Driver does not support connection level asynchronous function execution | (DM) The application enabled the asynchronous operation on the connection handle before making the connection. However, the driver does not support asynchronous operation on connection handle. |
| HYT00 | Timeout expired | The login timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_LOGIN\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the specified data source name does not support the function. |
| IM002 | Data source not found and no default driver specified | (DM) The data source name specified in the browse request connection string (*InConnectionString*) was not found in the system information, nor was there a default driver specification. (DM) ODBC data source and default driver information could not be found in the system information. |
| IM003 | Specified driver could not be loaded | The driver listed in the data source specification in the system information or specified by the **DRIVER** keyword was not found or could not be loaded for some other reason. |
| IM004 | Driver's **SQLAllocHandle** on SQL\_HANDLE \_ENV failed | (DM) During **SQLBrowseConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with a *HandleType* of SQL\_HANDLE\_ENV and the driver returned an error. |
| IM005 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_DBC failed | (DM) During **SQLBrowseConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with a *HandleType* of SQL\_HANDLE\_DBC and the driver returned an error. |
| IM006 | Driver's **SQLSetConnectAttr** failed | (DM) During **SQLBrowseConnect**, the Driver Manager called the driver's **SQLSetConnectAttr** function and the driver returned an error. |
| IM009 | Unable to load translation DLL | The driver was unable to load the translation DLL that was specified for the data source or for the connection. |
| IM010 | Data source name too long | (DM) The attribute value for the DSN keyword was longer than SQL\_MAX\_DSN\_LENGTH characters. |
| IM011 | Driver name too long | (DM) The attribute value for the DRIVER keyword was longer than 255 characters. |
| IM012 | DRIVER keyword syntax error | (DM) The keyword-value pair for the DRIVER keyword contained a syntax error. |
| IM014 | The specified DSN contains an architecture mismatch between the Driver and Application | (DM) 32-bit application uses a DSN connecting to a 64-bit driver; or vice versa. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |
| S1118 | Driver does not support asynchronous notification | When the driver does not support asynchronous notification, you cannot set SQL\_ATTR\_ASYNC\_DBC\_EVENT or SQL\_ATTR\_ASYNC\_DBC\_RETCODE\_PTR. |

### InConnectionString Argument

A browse request connection string has the following syntax:

*connection-string* ::= *attribute*[`;`] | *attribute*`;`*connection-string*;*attribute* ::= *attribute-keyword*`=`*attribute-value* | `DRIVER=`[`{`]*attribute-value*[`}`]*attribute-keyword* ::= `DSN` | `UID` | `PWD` | *driver-defined-attribute-keyword* *attribute-value* ::= *character-string* *driver-defined-attribute-keyword* ::= *identifier*

where *character-string* has zero or more characters; *identifier* has one or more characters; *attribute-keyword* is not case-sensitive; *attribute-value* may be case-sensitive; and the value of the **DSN** keyword does not consist solely of blanks. Because of connection string and initialization file grammar, keywords and attribute values that contain the characters **[]{}(),;?\*=!@** should be avoided. Because of the grammar in the system information, keywords and data source names cannot contain the backslash (\\) character. For an ODBC 2.*x* driver, braces are required around the attribute value for the DRIVER keyword.

If any keywords are repeated in the browse request connection string, the driver uses the value associated with the first occurrence of the keyword. If the **DSN** and **DRIVER** keywords are included in the same browse request connection string, the Driver Manager and driver use whichever keyword appears first.

### OutConnectionString Argument

The browse result connection string is a list of connection attributes. A connection attribute consists of an attribute keyword and a corresponding attribute value. The browse result connection string has the following syntax:

*connection-string* ::= *attribute*[`;`] | *attribute*`;`*connection-string* *attribute* ::= [`*`]*attribute-keyword*`=`*attribute-value* *attribute-keyword* ::= *ODBC-attribute-keyword* | *driver-defined-attribute-keyword* *ODBC-attribute-keyword* = {`UID` | `PWD`}[`:`*localized-identifier*] *driver-defined-attribute-keyword* ::= *identifier*[`:`*localized-identifier*] *attribute-value* ::= `{`*attribute-value-list*`}` | `?` (The braces are literal; they are returned by the driver.)*attribute-value-list* ::= *character-string* [`:`*localized-character string*] | *character-string* [`:`*localized-character string*] `,`*attribute-value-list*

where *character-string* and *localized-character string* have zero or more characters; *identifier* and *localized-identifier* have one or more characters; *attribute-keyword* is not case-sensitive; and *attribute-value* may be case-sensitive. Because of connection string and initialization file grammar, keywords, localized identifiers, and attribute values that contain the characters **[]{}(),;?\*=!@** should be avoided. Because of the grammar in the system information, keywords and data source names cannot contain the backslash (\\) character.

The browse result connection string syntax is used according to the following semantic rules:

- If an asterisk (\*) precedes an *attribute-keyword*, the *attribute* is optional and can be omitted in the next call to **SQLBrowseConnect**.
- The attribute keywords **UID** and **PWD** have the same meaning as defined in **SQLDriverConnect**.
- A *driver-defined-attribute-keyword* names the kind of attribute for which an attribute value may be supplied. For example, it might be **SERVER**, **DATABASE**, **HOST**, or **DBMS**.
- *ODBC-attribute-keywords* and *driver-defined-attribute-keywords* include a localized or user-friendly version of the keyword. This might be used by applications as a label in a dialog box. However, **UID**, **PWD**, or the *identifier* alone must be used when passing a browse request string to the driver.
- The {*attribute-value-list*} is an enumeration of actual values valid for the corresponding *attribute-keyword*. Note that the braces ({}) do not indicate a list of choices; they are returned by the driver. For example, it might be a list of server names or a list of database names.
- If the *attribute-value* is a single question mark (?), a single value corresponds to the *attribute-keyword*. For example, UID=JohnS; PWD=Sesame.
- Each call to **SQLBrowseConnect** returns only the information required to satisfy the next level of the connection process. The driver associates state information with the connection handle so that the context can always be determined on each call.

### Using SQLBrowseConnect

**SQLBrowseConnect** requires an allocated connection. The Driver Manager loads the driver that was specified in or that corresponds to the data source name specified in the initial browse request connection string; for information about when this occurs, see the "Comments" section in [SQLConnect Function](sqlconnect-function). The driver may establish a connection with the data source during the browsing process. If **SQLBrowseConnect** returns SQL\_ERROR, outstanding connections are terminated and the connection is returned to an unconnected state.

Note

**SQLBrowseConnect** does not support connection pooling. If **SQLBrowseConnect** is called while connection pooling is enabled, SQLSTATE HY000 (General error) will be returned.

When **SQLBrowseConnect** is called for the first time on a connection, the browse request connection string must contain the **DSN** keyword or the **DRIVER** keyword. If the browse request connection string contains the **DSN** keyword, the Driver Manager locates a corresponding data source specification in the system information:

- If the Driver Manager finds the corresponding data source specification, it loads the associated driver DLL; the driver can retrieve information about the data source from the system information.
- If the Driver Manager cannot find the corresponding data source specification, it locates the default data source specification and loads the associated driver DLL; the driver can retrieve information about the default data source from the system information. "DEFAULT" is passed to the driver for the DSN.
- If the Driver Manager cannot find the corresponding data source specification and there is no default data source specification, it returns SQL\_ERROR with SQLSTATE IM002 (Data source not found and no default driver specified).

If the browse request connection string contains the **DRIVER** keyword, the Driver Manager loads the specified driver; it does not attempt to locate a data source in the system information. Because the **DRIVER** keyword does not use information from the system information, the driver must define enough keywords so that a driver can connect to a data source using only the information in the browse request connection strings.

On each call to **SQLBrowseConnect**, the application specifies the connection attribute values in the browse request connection string. The driver returns successive levels of attributes and attribute values in the browse result connection string; it returns SQL\_NEED\_DATA as long as there are connection attributes that have not yet been enumerated in the browse request connection string. The application uses the contents of the browse result connection string to build the browse request connection string for the next call to **SQLBrowseConnect**. All mandatory attributes (those not preceded by an asterisk in the *OutConnectionString* argument) must be included in the next call to **SQLBrowseConnect**. Note that the application cannot use the contents of previous browse result connection strings when building the current browse request connection string; that is, it cannot specify different values for attributes set in previous levels.

When all levels of connection and their associated attributes have been enumerated, the driver returns SQL\_SUCCESS, the connection to the data source is complete, and a complete connection string is returned to the application. The connection string is suitable to use, in conjunction with **SQLDriverConnect**, with the SQL\_DRIVER\_NOPROMPT option to establish another connection. The complete connection string cannot be used in another call to **SQLBrowseConnect**, however; if **SQLBrowseConnect** were called again, the entire sequence of calls would have to be repeated.

**SQLBrowseConnect** also returns SQL\_NEED\_DATA if there are recoverable, nonfatal errors during the browse process; for example, an invalid password or attribute keyword supplied by the application. When SQL\_NEED\_DATA is returned and the browse result connection string is unchanged, an error has occurred and the application can call **SQLGetDiagRec** to return the SQLSTATE for browse-time errors. This permits the application to correct the attribute and continue the browse.

An application can terminate the browse process at any time by calling **SQLDisconnect**. The driver will terminate any outstanding connections and return the connection to an unconnected state.

If asynchronous operations are enabled on the connection handle, **SQLBrowseConnect** might also return SQL\_STILL\_EXECUTING. When it returns SQL\_NEED\_DATA, an application must use **SQLDisconnect** to cancel the browse process. If **SQLBrowseConnect** returns SQL\_STILL\_EXECUTING, an application should use **SQLCancelHandle** to cancel the operation in progress. Calling **SQLCancelHandle** after the function returns SQL\_NEED\_DATA has no effect.

If a driver supports **SQLBrowseConnect**, the driver keyword section in the system information for the driver must contain the **ConnectFunctions** keyword with the third character set to "Y."

## Frozen host behavior (Part 1)

### Wire protocol and capability

- Additive, capability-gated, without bumping `PROTOCOL_VERSION`:
  `BrowseConnectRequest { connection_id = 1, in_connection_string = 2,
  AuthMaterial auth = 3 }` (authoritative when present, ADR 0009 decision 3);
  `Request.browse_connect = 47`;
  `BrowseConnectResponse { success = 1, sql_state = 2, error_message = 3,
  complete = 4, out_connection_string = 5, diagnostics = 6 }`;
  `Response.browse_connect = 18`;
  `HelloRequest.supports_browse_connect = 19`;
  `HelloResponse.supports_browse_connect = 26`.
  Existing enum field numbers are not renumbered; the schema compatibility
  guard stays green.
- `in_connection_string` is `wire_connection_string(input)`, so all seven
  secret keys (`OAuth2ClientSecret`, `OAuth2RefreshToken`,
  `OAuth2AccessToken`, `CertificatePassword`, `PWD`, `ApiKey`, `AccessToken`)
  are dropped from every browse request; credentials travel only in
  `auth` (ADR 0009 decision 9). `BrowseConnectRequest.auth` is built like
  `ConnectRequest.auth` for the inferred family. The hand-written `Debug`
  includes `auth` and redacts every secret field; the Debug test proves a
  sentinel is absent.
- The mock sidecar advertises `supports_browse_connect = true` by default. A
  sidecar that does not advertise it (`MOCK_SIDECAR_BROWSE_CONNECT=0` for the
  mock) makes `SQLBrowseConnect`/`SQLBrowseConnectW` return `SQL_ERROR`/`HYC00`
  before any sidecar request (including `alloc_connect` and `browse_connect`);
  it is not `IM001`. `SQLGetFunctions` still reports
  `SQL_API_SQLBROWSECONNECT` (`55`) as `SQL_TRUE`, and both `SQLBrowseConnect`
  and `SQLBrowseConnectW` are exported regardless of the capability.
- The first browse call that passes validation binds a sidecar connection
  object with `alloc_connect` (and replays recorded pre-connect attributes like
  `connect`); every call in the sequence uses that same `connection_id`.
  Subsequent calls do not send another `alloc_connect`. The request carries
  the merged browse request string described below.
- A `success = false` reply maps through its diagnostics like an operation
  reply (reply `diagnostics` records in order when non-empty, else the
  `sql_state`/`error_message` fallback) and returns `SQL_ERROR`. Failure
  terminates the browse sequence, releases the sidecar binding, leaves the
  connection unconnected, and writes neither `OutConnectionString` nor
  `StringLength2Ptr`. A later `SQLBrowseConnect` starts a new first call.
- `success = true, complete = false` returns `SQL_NEED_DATA` (including with
  `01S00`/`01000` browse-time diagnostics) and writes the browse result string
  and its full length; the sequence stays active. `success = true,
  complete = true` returns `SQL_SUCCESS`, or `SQL_SUCCESS_WITH_INFO` when the
  reply carries warning diagnostics, marks the connection connected, clears the
  browse state, and writes the completed connection string. The connection is
  then usable like any other connection.
- A reply whose body is not `BrowseConnectResponse`, a malformed response, or
  an invalid response field is `SQL_ERROR`/`HY000` (unexpected response). A
  transport failure or missed login timeout follows the existing connect path
  (`HYT00` for a missed `SQL_ATTR_LOGIN_TIMEOUT`, otherwise `08001`); a
  failure terminates the sequence as above.

### Validation and gate order

The ANSI and wide entrypoints share every gate. `SQLBrowseConnectW` reads and
writes UTF-16LE and counts `StringLength1`, `BufferLength`, and
`StringLength2Ptr` in `SQLWCHAR` (16-bit) units.

First call, in order:

1. Handle resolution: a null, freed, unknown, or wrong-type handle is
   `SQL_INVALID_HANDLE`.
2. A connection with another connect operation in flight (`begin_connect`
   window) is `SQL_ERROR`/`HY010`; diagnostics are then cleared.
3. Argument checks before configuration or requests: a negative
   `StringLength1` other than `SQL_NTS` is `SQL_ERROR`/`HY090`. A negative
   `BufferLength` (any negative value, including `SQL_NTS`) is not an error;
   it is treated as no output buffer at the output step (see "Output string
   and truncation"), matching `SQLDriverConnect`/`SQLDriverConnectW`, and does
   not prevent the request or change the call's normal return code.
4. Configuration precheck, like `SQLDriverConnect`: a configuration
   discovery failure on the default location is the stored `IM002` or `IM001`
   before DSN resolution or any request; an explicit `DRIVER` keyword
   suppresses the ODBC.INI DSN lookup. A registered DSN is merged with the
   explicit keywords (explicit wins, first occurrence of repeated keywords
   wins); an absent or unregistered DSN is forwarded unchanged, not
   synthesized as `IM002`.
5. Already connected: `SQL_ERROR`/`08002` (after the configuration precheck).
6. First-call input: a null `InConnectionString`, or an empty string with no
   `DSN` or `DRIVER` keyword, is `SQL_ERROR`/`08001` with no request.
7. Capability: a sidecar without `supports_browse_connect` is
   `SQL_ERROR`/`HYC00` with no request.
8. Auth resolution and capability gate, before `alloc_connect`, any replay,
   or any `browse_connect` request:
   - Strict-parse the browse request string; when strict parsing fails, infer
     `Anonymous` and send no auth material (`auth = None`); the wire string is
     still `wire_connection_string(input)`, so all seven secret keys are
     dropped.
   - Otherwise call `infer_family`. An inference error (`PWD` without `UID`,
     a removed credential key, a sidecar-owned OAuth2 provider key, invalid
     or disagreeing integrated selectors, invalid certificate selectors) is
     `SQL_ERROR`/`IM001` with the existing inference diagnostic before any
     request; the diagnostic never echoes a value.
   - Material families (`Basic`, `Integrated`, `Certificate`, `OAuth2`,
     `ApiKey`, `Bearer`) against a sidecar without `supports_auth_material`
     are `SQL_ERROR`/`IM001` with
     `"The sidecar does not support <family> authentication"` (`<family>` is
     the `Family::name()`: `basic`, `api_key`, `bearer`, `oauth2`,
     `integrated`, or `certificate`). `UidOnly` and `Anonymous` do not require
     the material bit and send no material when it is absent (the redacted
     string still carries `UID` for `UidOnly`).
   - With `supports_auth_material` advertised, send `auth = Some(material)`
     for every inferred family, including `Anonymous` and `UidOnly`.
     `Integrated` also requires `supports_integrated_auth` and sends
     `allow_ui = true` (the browse completion mode); `Certificate` also
     requires `supports_certificate_auth`; `OAuth2` requires both
     `supports_auth_material` and `supports_auth_config`, builds its material
     only from a literal `OAuth2AccessToken` via `build_validated_material`,
     and performs no `auth_config` exchange or token acquisition. A
     provider-only OAuth2 request (no literal access token) is
     `SQL_ERROR`/`IM001` with
     `"the OAuth2 family requires OAuth2AccessToken"`.
9. Bind (`alloc_connect` plus pre-connect attribute replay) and send the first
   `browse_connect` request with
   `BrowseConnectRequest { connection_id, in_connection_string:
   wire_connection_string(input), auth }`.

Continuation calls (a sequence is active): handle, busy window (`HY010`),
clear diagnostics, then the same `StringLength1`/`BufferLength` argument
checks; no DSN resolution, configuration precheck, or `08002` check is
repeated, and the existing sidecar binding is reused. The continuation applies
the same auth resolution and capability gate (step 8 above) before sending:
on resolution/gate failure it posts `IM001`, returns `SQL_ERROR`, writes no
output or length, sends no `browse_connect` frame, terminates the sequence,
releases the binding (best-effort `free_connect`), and returns the connection
to the unconnected state. A later `SQLBrowseConnect` starts a new first call.
A continuation with a null input string reads as an empty request string and
is sent to the sidecar (the sidecar decides whether that is a recoverable
`01S00` or a failure).

- While a browse sequence is active, the other connect entrypoints
  (`SQLConnect`, `SQLConnectW`, `SQLDriverConnect`, `SQLDriverConnectW`)
  return `SQL_ERROR`/`HY010` before argument validation, prompting, or any
  request. `SQLBrowseConnect` continuation remains allowed.
- `SQLDisconnect` during an active browse sequence terminates the sequence,
  returns `SQL_SUCCESS` with no diagnostic, releases the sidecar binding, and
  returns the connection to the unconnected state; no browse completion
  request is sent. A later `SQLBrowseConnect` starts a new first call. With no
  active browse sequence and no open connection, `SQLDisconnect` keeps the
  existing `SQL_ERROR`/`08003` behavior.

### Output string and truncation

- `OutConnectionString` is written with the shared ANSI/wide string writers.
  `StringLength2Ptr` receives the untruncated byte count (ANSI) or
  `SQLWCHAR` unit count (wide) even when the output is truncated or null; a
  null `StringLength2Ptr` is guarded and not dereferenced.
- A null `OutConnectionString` or `BufferLength = 0` writes no text, reports
  the full length, adds no `01004`, and returns the call's normal code
  (`SQL_NEED_DATA` for a browse result, `SQL_SUCCESS` for completion).
- A negative `BufferLength` (any negative value, including `SQL_NTS`) is
  treated as no output buffer, matching `SQLDriverConnect`/`SQLDriverConnectW`:
  no text is written, `StringLength2Ptr` is still set to the full length when
  non-null, no `01004` diagnostic is posted, and the call's normal return code
  is returned (`SQL_NEED_DATA` for a browse result; `SQL_SUCCESS` or
  `SQL_SUCCESS_WITH_INFO` for completion). The browse sequence and connection
  state change exactly as for a normal (untruncated) reply.
- Browse-result truncation (`complete = false`): the buffer receives at most
  `BufferLength - 1` characters/units plus the NUL terminator, the full
  length is reported, diagnostic `01004` is posted, and the return code is
  `SQL_NEED_DATA` (the reference's `01004` row).
- Completed-string truncation (`complete = true`): the same copy and full
  length with diagnostic `01004`, returning `SQL_SUCCESS_WITH_INFO`; the
  connection is open.
- Wide truncation is pair-safe: it keeps whole `SQLWCHAR` units and drops a
  trailing high surrogate rather than splitting a surrogate pair, with the
  full UTF-16 unit count in `StringLength2Ptr` and the same `01004` warning
  and return code as above.
- `InConnectionString` uses the shared readers: `SQL_NTS` reads to the NUL
  terminator, a non-negative explicit length selects that prefix, and a null
  pointer reads as empty except for the first-call `08001` gate above.

### Function table and exports

- `sdk/src/odbc/functions.rs` sets
  `SQL_API_SQLBROWSECONNECT = 55, "SQL_API_SQLBROWSECONNECT", true`; it is
  reported supported in the individual, ODBC 3.x bitmap, and ODBC 2.x array
  selectors. `sdk/abi-tests/exported-symbols.txt` gains `SQLBrowseConnect`
  and `SQLBrowseConnectW`.
- The tree before this task has 65 supported ids, 93 exported symbols, and 30
  wide entrypoints. After adding both browse exports: 66 supported ids, 95
  exported symbols, 31 wide entrypoints. The count tests in
  `test-harness/tests/connection_get_functions.rs` and
  `sdk/abi-tests/tests/connect.rs` update to 66 (`set_bits`), 47 (`represented`,
  id 55 is below 100), and 95/31 in the docs. (The plan's 64/92 -> 65/94
  figures are stale; use the actual tree counts.)
- `SQLGetFunctions` for id 55 returns `SQL_SUCCESS`/`SQL_TRUE` regardless of
  the sidecar capability.

### Mock sidecar contract

- Advertisement: default `HelloResponse.supports_browse_connect = true`.
  `MOCK_SIDECAR_BROWSE_CONNECT=0` sets it false (and the mock answers no
  browse request because the host must not send one).
- Request order is frozen: `browse-fail` mode -> connection-open check ->
  auth validation/recording -> step logic.
- Structured auth on a browse request:
  - When `browse.auth` is present, validate it with `validate_auth`. A
    malformed material replies `success = false`, `sql_state = "HY000"`,
    `error_message` equal to the validation message (for example
    `"Basic.user is empty"`), `complete = false`, an empty out string, and no
    diagnostics. It records no `auth` line and does not advance the step.
  - Valid material is recorded with `record_auth` (the report's existing
    `auth <kind>` lines and non-secret detail lines). No credential value is
    ever written.
  - Basic material supplies the completed string's `PWD` from
    `Basic.password` and its `UID` from `Basic.user` when the wire string did
    not already record them (first occurrence wins). `ApiKey` and
    `AccessToken` never enter the completed string.
- Deterministic three-level sequence per connection id, state keyed by the
  connection id and kept across calls:
  - Step 0: record the submitted keywords (`SERVER`, `UID`, `PWD`,
    `DATABASE`, `DSN`, `DRIVER`; keywords case-insensitive, first occurrence
    wins) and reply `success = true, complete = false` with
    `SERVER:Server={db1,db2};UID:User=?;PWD:Password=?`.
  - Step 1: if `SERVER` is missing or blank, reply `success = true,
    complete = false` with the unchanged level-1 string and diagnostic
    `01S00`; do not advance. Otherwise record the new keywords and reply
    `success = true, complete = false` with
    `*DATABASE:Database={app,test}`.
  - Step 2 and later: reply `success = true, complete = true` with the
    completed string built from the recorded keywords and Basic material in
    fixed order `SERVER`, `UID`, `PWD`, `DATABASE` as `key=value;` (existing
    quoting; ignore `DSN`, `DRIVER`, and unknown keys), for example
    `SERVER=db1;UID=alice;PWD=secret;DATABASE=app;` from the wire string
    `SERVER=db1;UID=alice;DATABASE=app;` plus Basic `alice`/`secret`.
  - `MOCK_SIDECAR_BROWSE_WARN=1` adds warning `01000` (`"mock browse
    warning"`) to the completion reply.
- Failure: `MOCK_SIDECAR_MODE=browse-fail` makes every `browse_connect` reply
  `success = false`, with `sql_state` from `MOCK_SIDECAR_SQLSTATE` (default
  `08001`) and `error_message` from `MOCK_SIDECAR_MESSAGE` (default
  `"mock browse failure"`), and no out string. The mock does not advance the
  step.
- Report: log `request browse_connect`; pass the request text through
  `record_connection_string("browse_connect", ...)` (the
  `MOCK_SIDECAR_RECORD_CONNECTION_STRING` file) and the redacted report like
  `connect`; never print credentials or the raw connection string. The redactor
  still replaces any of the seven secret keys in a direct raw frame with
  `***`; after the host change, a host-originated browse wire string contains
  none of them.

## Captured scenario

The baseline runs through `odbc32.dll` and the installed SQL Server driver. A
browse flow against SQL Server's driver would enumerate network servers or
prompt, so no driver-owned browse sequence is captured and no dialog or server
enumeration is attempted. Only one headlessly safe Driver Manager observation
is added at the end of `ConnectionLifecycle` in
`tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs`:

- `browse_connect_dsn_not_found` - an unregistered `DSN=` on the first
  `SQLBrowseConnect` is rejected by the Driver Manager with
  `SQL_ERROR`/`IM002` before the driver sees the call (the reference's IM002
  DM row); no dialog or network enumeration.

Fixture changes: `Odbc32.cs` gains the ANSI `SQLBrowseConnect` P/Invoke
wrapper and `ScenarioContext.cs` gains `BrowseConnect`, which records
`kind = browse_connect`, `dbc`, input classification, and `outputLength`
(never the connection string) and allocates/frees the output buffer.
`REQUIRED_SCENARIOS` gains `browse_connect_dsn_not_found`;
`function_baseline_replay.rs` adds `SQLBrowseConnect` to `KNOWN_CALLS` only
(not `SUPPORTED_CALLS`).

## Expected outcomes (capture)

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `browse_connect_dsn_not_found` `SQLBrowseConnect` | `SQL_ERROR` | `IM002` | `return`, `sql_state` |

The scenario matches only `return` and `sql_state`; diagnostic record 1 is
captured as the first record and message text stays unmatched.

## Host-conformance expectations

The baseline cannot exercise flex's browse state machine, capability gate,
truncation, or failure mapping. These are frozen as host, unit, and ABI tests.

### Host tests

In `test-harness/tests/connection_browse_connect.rs`, using the mock sidecar:

- `browse_connect_completes_multi_level_sequence` - `DSN=mock;` then step 1 then step 2 returns `SQL_NEED_DATA` at each level with the mock's browse result strings and finally `SQL_SUCCESS` with the completed string; the connection is open.
- `browse_connect_sequence_uses_same_connection_id` - the mock sees one `alloc_connect` and the same `connection_id` on every `browse_connect` request in the sequence.
- `browse_connect_recoverable_attribute_error_returns_need_data` - step 1 without `SERVER` returns `SQL_NEED_DATA` with diagnostic `01S00` and the unchanged level string; resubmitting with `SERVER` continues and completes.
- `browse_connect_completion_warning_returns_success_with_info` - `MOCK_SIDECAR_BROWSE_WARN=1` completes with `SQL_SUCCESS_WITH_INFO`/`01000` and the completed connection string.
- `browse_connect_w_mirrors_ansi` - the wide form runs the same three levels in UTF-16LE with `SQLWCHAR`-unit lengths and the same completed string.
- `browse_connect_w_pair_safe_truncation` - a wide browse result whose unit count includes a surrogate pair truncates at a whole-unit boundary without splitting the pair, reports the full unit count, and returns `SQL_NEED_DATA`/`01004`.
- `browse_connect_unsupported_capability_returns_hyc00` - `MOCK_SIDECAR_BROWSE_CONNECT=0` returns `SQL_ERROR`/`HYC00` and the mock report has no `alloc_connect`, `browse_connect`, or `connect` request.
- `browse_connect_invalid_handle_returns_invalid_handle` - a null, freed, or wrong-type handle returns `SQL_INVALID_HANDLE`.
- `browse_connect_already_connected_returns_08002` - a connected DBC returns `SQL_ERROR`/`08002`.
- `browse_connect_first_call_null_input_returns_08001` - a null first-call input string is `SQL_ERROR`/`08001` with no request.
- `browse_connect_first_call_empty_input_returns_08001` - an empty first-call string (no `DSN` or `DRIVER`) is `SQL_ERROR`/`08001` with no request.
- `browse_connect_negative_string_length_returns_hy090` - a negative `StringLength1` other than `SQL_NTS` is `SQL_ERROR`/`HY090`.
- `browse_connect_w_negative_string_length_returns_hy090` - the wide form applies the same `HY090` check.
- `browse_connect_negative_buffer_length_is_no_output_buffer` - any negative `BufferLength` (including `SQL_NTS`) on a browse result returns `SQL_NEED_DATA`, writes no text, sets `StringLength2Ptr` when non-null, posts no `01004`, and leaves the browse sequence active; on completion it returns the normal `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`, writes no text, sets the length, and leaves the connection open.
- `browse_connect_w_negative_buffer_length_is_no_output_buffer` - the wide form applies the same no-output-buffer rule in `SQLWCHAR` units, including the browse-result and completion return codes and state.
- `browse_connect_browse_result_truncation_returns_need_data_01004` - a short ANSI output buffer on a browse result keeps `BufferLength - 1` characters plus NUL, reports the full byte count, posts `01004`, and returns `SQL_NEED_DATA`.
- `browse_connect_null_output_returns_length_only` - a null output buffer on a browse result returns `SQL_NEED_DATA`, reports the full length, and writes nothing.
- `browse_connect_completed_truncation_returns_success_with_info_01004` - a short output buffer on completion truncates with `01004`/`SQL_SUCCESS_WITH_INFO`, reports the full length, and leaves the connection open.
- `browse_connect_failure_maps_sqlstate_and_diagnostic` - `MOCK_SIDECAR_MODE=browse-fail` with `MOCK_SIDECAR_SQLSTATE=28000` maps the failure to `SQL_ERROR`/`28000` with the message, leaves the connection unconnected, and leaves output/length untouched.
- `browse_connect_other_connect_entrypoints_hy010_during_sequence` - while a browse sequence is active, `SQLConnect`, `SQLDriverConnect`, and `SQLDriverConnectW` return `SQL_ERROR`/`HY010` before prompting or sending a request; the browse continuation still works.
- `browse_connect_disconnect_terminates_sequence` - `SQLDisconnect` during an active sequence returns `SQL_SUCCESS`, leaves the connection unconnected (`SQLDisconnect` again is `08003`), sends no completion request, and a later browse starts a new first call.
- `browse_connect_first_call_resolves_registered_dsn` - a registered DSN is merged with explicit keywords (explicit wins) before the first `browse_connect` request; the recorded request keeps the merged non-secret values (`Server`, `Database`, `UID`, `DRIVER`) and drops `PWD` (no `PWD`, no `***`), while the report records `auth basic` for the DSN's `UID`/`PWD`.
- `browse_connect_explicit_driver_suppresses_dsn_resolution` - an explicit `DRIVER` suppresses the ODBC.INI lookup and no DSN-entry value is merged into the first request.
- `browse_connect_config_failed_dbc_reports_stored_error` - a configuration discovery failure returns the stored `IM002`/`IM001` before any browse request.
- `browse_connect_redacts_secret_wire_keys` (updated) - `auth-both` + record knob; per family (`basic`, `api_key`, `bearer`, `oauth2`, `certificate`, `integrated`) one browse call yields one wire line keeping non-secret keys and dropping all seven secret keys and sentinels; the report records the family's `auth` line (`auth basic`, `auth api_key X-Api-Key`, `auth bearer`, `auth oauth2`, certificate source/key_file/`password=present`, `auth integrated allow_ui=true`).
- `browse_connect_sends_structured_auth_material` - default mode + record knob; the three-level `UID`/`PWD` sequence completes with `PWD=secret` in the completed string, the report records `auth basic`, and every wire line drops `PWD` and the secret.
- `browse_connect_material_family_without_material_bit_is_im001` - `auth-none`; first calls for Basic, ApiKey, and Bearer return `SQL_ERROR`/`IM001` with `"The sidecar does not support <family> authentication"`, no sentinel in diagnostics, no additional `alloc_connect`, and no `browse_connect`; a continuation carrying Basic material returns `IM001`, sends no second `browse_connect`, releases the binding (`free_connect` +1, `SQLDisconnect` is `08003`), and a later `DSN=mock;` starts a new first call (`alloc_connect` +1, `browse_connect` count 2, level one).
- `browse_connect_unparseable_string_is_redacted_and_sends_no_material` - default mode + record knob; a string with a bare segment plus `UID` and all secret keys returns `SQL_NEED_DATA`, records no `auth` line, and the wire line keeps `DSN`/bare/`UID` while dropping all seven secret keys and sentinels.
- `browse_connect_uid_only_and_anonymous_send_no_secret` - default mode + record knob; anonymous and `UID`-only three-level sequences complete (`SERVER=db1;DATABASE=app;` and `COMPLETED_NO_PWD`), the report records `auth anonymous` and `auth uid_only` with no secret/PWD/ApiKey/AccessToken, and all six wire lines drop those keys.
- `browse_connect_auth_inference_error_is_im001` - `PWD` without `UID`, removed `BearerToken`, and disagreeing integrated selectors return `SQL_ERROR`/`IM001` with the existing inference message before any `alloc_connect` or `browse_connect`; diagnostics never echo the value.
- `browse_connect_oauth2_material_rules` - `auth-material-only` with a literal token is `IM001` (needs both auth bits); `auth-both` with provider secrets but no literal `OAuth2AccessToken` is `IM001` naming `OAuth2AccessToken`, sends no `auth_config` and no `browse_connect`, and diagnostics never echo the secret.
- `browse_connect_integrated_and_certificate_bits_are_required` - default mode (`supports_auth_material`, no integrated/certificate bit) maps integrated and certificate inputs to `IM001` with the family message before any request.

`test-harness/tests/mock_default_auth.rs`:

- `default_mode_browse_connect_with_basic_material_records_basic_and_completes_with_pwd` - raw three-level browse with Basic material on the final request; the completed string includes `PWD=secret`, the report records `auth basic`, the wire request omits `PWD`, and no secret reaches the report.
- `default_mode_rejects_malformed_basic_browse_material_with_hy000` - raw browse with empty `Basic.user` replies `success = false`, `HY000`, `Basic.user is empty`, `complete = false`, empty out string, no diagnostics, and no `auth` line or step advance; a follow-up request returns level one.

### Unit tests

- `sql_browse_connect_is_supported_in_all_selectors` in `sdk/src/odbc/functions.rs` - id 55 is defined and supported in the individual, ODBC 3.x bitmap, and ODBC 2.x array answers.
- `browse_connect_string_lengths_use_shared_helpers` in `sdk/src/odbc/ffi/strings.rs` - the browse call sites use the shared ANSI/wide readers and writers (explicit prefix, `SQL_NTS`, truncation, pair-safe wide handling).
- `sdk/src/odbc/auth/echo.rs` - remove the two `browse_wire_connection_string_*` tests; `wire_connection_string_*` keeps the seven-key coverage.
- `crates/flex-odbc-proto` - the Debug test covers `BrowseConnectRequest.auth` and proves a secret sentinel in the material is absent from the rendering.
- `sdk/src/odbc/connect.rs` - update the browse send-site coverage to assert `BrowseConnectRequest.in_connection_string == wire_connection_string(input)` and the inferred structured `auth` (including `auth = None` on strict-parse failure and the family capability gates).

### Headless ABI tests

In `sdk/abi-tests/tests/connect.rs` (the ABI DLL has no test seams; never prompts):

- `browse_connect_unsupported_sidecar_hyc00` - with `MOCK_SIDECAR_BROWSE_CONNECT=0`, `SQLBrowseConnect` returns `SQL_ERROR`/`HYC00` and no browse request is sent.
- `browse_connect_invalid_handle` - a null or wrong-type handle returns `SQL_INVALID_HANDLE`.
- `browse_connect_get_functions_supported` - `SQLGetFunctions` reports id 55 `SQL_TRUE` in the individual, ODBC 3.x bitmap, and ODBC 2.x array selectors, matching the updated 66/47 counts.
- `browse_connect_through_the_dll` - the default mock's three-level flow completes through the exported `SQLBrowseConnect` and returns `SQL_SUCCESS` with the completed string.
- `browse_connect_with_uid_and_pwd_completes_through_the_dll` - the default mock completes a `UID`/`PWD` browse sequence through the DLL with the completed string containing `PWD`, proving the structured Basic material completed the flow.
- `browse_connect_pwd_sentinel_never_reaches_the_sidecar` (in `sdk/abi-tests/tests/wire_redaction.rs`, `auth-both` + record knob) - per-family browse calls (Basic `UID`/`PWD`, ApiKey, Bearer, OAuth2, Certificate, Integrated) keep no secret sentinel and none of the seven secret keys in the recorded `browse_connect` wire text; a Basic and an API-key call prove structured auth reached the sidecar.

## Replay plan

- This structured-auth wire change adds no SQL Server capture: no new
  scenario, no `test-data/expected/*` baseline edit, no `REQUIRED_SCENARIOS`
  change, and no `PENDING_REPLAY` change.
- The existing captured scenario remains `browse_connect_dsn_not_found`,
  classified `flex`/`dm`: the Driver Manager produces `IM002` before the
  driver sees the call; reference-only, never replayed. It stays in
  `REQUIRED_SCENARIOS` and `KNOWN_CALLS`, not `SUPPORTED_CALLS`;
  `replayable_scenarios_are_the_expected_set` does not change.
- `PENDING_REPLAY` entries this change adds or removes: none. The flex host,
  mock, unit, and ABI tests above are host/ABI conformance tests, never
  golden scenarios and never replayed.
- Per-scenario outcome:
  - `browse_connect_dsn_not_found` - `flex`/`dm`, DM-produced `IM002`,
    reference-only, never replayed; unchanged by this wire change.
- Assertions: `step_matches` with the captured `return` and `sql_state` for
  the one scenario; no message text is asserted.

## Conflicts / pending

- **Negative `BufferLength` resolved:** the reference marks the `BufferLength`
  `HY090` row "(DM)" for a negative value. By architect decision this spec
  matches the actual shipped `SQLDriverConnect`/`SQLDriverConnectW` behavior
  (`test-harness/tests/connection_driver_connect_negative_buffer.rs`, #847)
  and the pending rule draft
  `docs/archive/agent-changes/driver-connect-negative-buffer-length-rule.md`: a
  negative `BufferLength` is no output buffer (no text, length set, no
  `01004`, normal return code, state unchanged), not `SQL_ERROR`. The host
  tests above assert that rule for `SQLBrowseConnect`/`SQLBrowseConnectW`.
- **Stale plan counts:** the plan's 64 supported ids / 92 exported symbols to
  65/94 is stale; the actual tree counts are 65/93/30 to 66/95/31 and this
  spec uses the actual counts.
- **Coverage gap:** the SQL Server baseline cannot capture a full browse
  flow (the installed driver enumerates servers or prompts), so only the
  headless DM `IM002` observation is captured; the browse state machine,
  capability gate, truncation, failure mapping, and wide form are host/unit
  or ABI tests. This is a coverage gap, not a reference/capture conflict.
- **Reference nuance:** the reference's `01004` row for `SQLBrowseConnect`
  says the function returns `SQL_NEED_DATA`; the completed-string truncation
  rule is not explicit in that row, so this spec freezes
  `SQL_SUCCESS_WITH_INFO`/`01004` on completion.
- **Mixed-family browse input resolved:** the host inference precedence is
  `Certificate` > `Integrated` > `OAuth2` > `ApiKey` > `Bearer` > `Basic` >
  `UidOnly` > `Anonymous`, so one mixed input sends only the highest-precedence
  family's material and drops the lower families' credentials with the wire
  redaction. The redaction tests therefore use one family-compatible input per
  family instead of one combined string.
- **Browse PWD residual closed:** `DEF-2026-12-24-browse-connect-pwd-residual`
  is resolved by `BrowseConnectRequest.auth = 3` and
  `wire_connection_string` for `in_connection_string`. The architect updates
  `docs/archive/deferred/open.md` and the tracking item; no host expectation keeps
  `PWD`, `ApiKey`, or `AccessToken` in the wire string.
- Part 2's missing-UID prompt resolution is recorded in
  `docs/test-specs/phase-6/sql-driver-connect-prompt-modes.md`; the deferred
  open item `DEF-2026-12-22-sql-driver-connect-pwd-without-uid-non-prompt` is
  closed and marked resolved in `docs/archive/deferred/archive/2026-12.md` under task
  `sql-browse-connect`.
