# SQLConnectW (Phase 5)

## Reference

- [SQLConnect function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17)
- [Unicode](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode?view=sql-server-ver17)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR` and `SQL_NTS`.

This is a **reference-derived spec**. There is no SQL Server capture for the wide
entrypoint and CI has no SQL Server, so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json` is unchanged. The precedent is
`docs/test-specs/phase-5/sql-driver-connect-w.md`. The test of record is the
direct-FFI ABI test; the capture-based replay set is unchanged.

The target is `SQLConnectW` only. The ANSI `SQLConnect` is already landed
(`sdk/src/odbc/ffi/connection.rs`) and is the behavioral template: the wide form
changes only the boundary encoding (UTF-16LE instead of the active code page).
`SQLConnect` has no output arguments, so `SQLConnectW` adds no echo, truncation,
or output-length behavior; it builds the same `DSN`/`UID`/`PWD` connection string
with `quote_value` and calls the shared `connect()`. `read_wide_string` already
exists in `sdk/src/odbc/ffi/strings.rs` and is covered by the `wide_*` unit tests
the `SQLDriverConnectW` fixture added.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLConnect(  
   SQLHDBC        ConnectionHandle,  
   SQLCHAR *      ServerName,  
   SQLSMALLINT    NameLength1,  
   SQLCHAR *      UserName,  
   SQLSMALLINT    NameLength2,  
   SQLCHAR *      Authentication,  
   SQLSMALLINT    NameLength3);  
```

The wide form `SQLConnectW` substitutes `SQLWCHAR *` for the three string
pointers; the three lengths stay `SQLSMALLINT`.

### Arguments

*ConnectionHandle* [Input] Connection handle.

*ServerName* [Input] Data source name. The data might be located on the same
computer as the program, or on another computer somewhere on a network. For
information about how an application chooses a data source, see [Choosing a
Data Source or Driver](../develop-app/choosing-a-data-source-or-driver).

*NameLength1* [Input] Length of \**ServerName* in characters.

*UserName* [Input] User identifier.

*NameLength2* [Input] Length of \**UserName* in characters.

*Authentication* [Input] Authentication string (typically the password).

*NameLength3* [Input] Length of \**Authentication* in characters.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or
SQL_STILL_EXECUTING.

### SQLSTATE

The function page's table, verbatim. The notation "(DM)" precedes SQLSTATEs the
reference attributes to the Driver Manager; the return code is SQL_ERROR unless
noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | The driver did not support the specified value of the *ValuePtr* argument in **SQLSetConnectAttr** and substituted a similar value. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
| 08002 | Connection name in use | (DM) The specified *ConnectionHandle* had already been used to establish a connection with a data source, and the connection was still open or the user was browsing for a connection. |
| 08004 | Server rejected the connection | The data source rejected the establishment of the connection for implementation-defined reasons. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was trying to connect failed before the function completed processing. |
| 28000 | Invalid authorization specification | The value specified for the argument *UserName* or the value specified for the argument *Authentication* violated restrictions defined by the data source. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | (DM) The Driver Manager was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The **SQLConnect** function was called, and before it completed execution, [SQLCancelHandle Function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLConnect** function was called again on the *ConnectionHandle*. Or, the **SQLConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function (not this one) was called for the *ConnectionHandle* and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *NameLength1*, *NameLength2*, or *NameLength3* was less than 0 but not equal to SQL\_NTS. (DM) The value specified for argument *NameLength1* exceeded the maximum length for a data source name. |
| HYT00 | Timeout expired | The query timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_LOGIN\_TIMEOUT. |
| HY114 | Driver does not support connection level asynchronous function execution | (DM) The application enabled the asynchronous operation on the connection handle before making the connection. However, the driver does not support asynchronous operations on the connection handle. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver specified by the data source name does not support the function. |
| IM002 | Data source not found and no default driver specified | (DM) The data source name specified in the argument *ServerName* was not found in the system information, nor was there a default driver specification. |
| IM003 | Specified driver could not be connected to | (DM) The driver listed in the data source specification in system information was not found or could not be connected to for some other reason. |
| IM004 | Driver's SQLAllocHandle on SQL\_HANDLE\_ENV failed | (DM) During **SQLConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with a *HandleType* of SQL\_HANDLE\_ENV and the driver returned an error. |
| IM005 | Driver's SQLAllocHandle on SQL\_HANDLE\_DBC failed | (DM) During **SQLConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with a *HandleType* of SQL\_HANDLE\_DBC and the driver returned an error. |
| IM006 | Driver's SQLSetConnectAttr failed | During **SQLConnect**, the Driver Manager called the driver's **SQLSetConnectAttr** function and the driver returned an error. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| IM009 | Unable to connect to translation DLL | The driver was unable to connect to the translation DLL that was specified for the data source. |
| IM010 | Data source name too long | (DM) *\*ServerName* was longer than SQL\_MAX\_DSN\_LENGTH characters. |
| IM014 | The specified DSN contains an architecture mismatch between the Driver and Application | (DM) 32-bit application uses a DSN connecting to a 64-bit driver; or vice versa. |
| IM015 | Driver's SQLConnect on SQL\_HANDLE\_DBC\_INFO\_HANDLE failed | If a driver returns SQL\_ERROR, the Driver Manager will return SQL\_ERROR to the application and the connection will fail. For more information about SQL\_HANDLE\_DBC\_INFO\_TOKEN, see [Developing Connection-Pool Awareness in an ODBC Driver](../develop-driver/developing-connection-pool-awareness-in-an-odbc-driver). |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |
| S1118 | Driver does not support asynchronous notification | When the driver does not support asynchronous notification, you cannot set SQL\_ATTR\_ASYNC\_DBC\_EVENT or SQL\_ATTR\_ASYNC\_DBC\_RETCODE\_PTR. |

SQLSTATEs this slice can produce: `08001`, `08002`, `HY000`, `HY090`,
`IM002`, and `SQL_INVALID_HANDLE` (a return code, not an SQLSTATE). The host
sets `IM002`, `HY090`, `08002`, and `08001` itself; a sidecar
`OperationResponse` rejection is mapped through `handle_operation`, so its own
state passes through (`HY000` when blank). The table has **no 08003, HY009, or
HY024 row**, so this spec does not assign those states to `SQLConnectW`;
`08003` belongs to `SQLDisconnect` and the statement-allocation functions.
`08S01` can only arrive as a sidecar-supplied operation state: the shared
`connect()` reports a transport failure as `08001`, matching the landed ANSI
path.

### Argument rules

- *NameLength1* [Input] Length of \**ServerName* in characters.
- *NameLength2* [Input] Length of \**UserName* in characters.
- *NameLength3* [Input] Length of \**Authentication* in characters.
- *ServerName* [Input] Data source name. The data might be located on the same
  computer as the program, or on another computer somewhere on a network.

The function page contains no separate "Unicode" heading and no prose about
`SQL_NTS`; do not attribute either to it. `SQL_NTS` is `-3` in `um/sql.h`, and
the HY090 row above accepts it by excluding it from the invalid-length rule.
The unit definitions are on the Unicode Function Arguments page; the page lists
**SQLConnect** among the functions that support both ANSI and Unicode versions.

### Unicode argument units

Verbatim from [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17):

> For Unicode functions that always return or take strings or length arguments,
> the arguments are passed as count-of-characters. For functions that return
> length information for server data, the display size and precision are
> described in number of characters. When a length (transfer size of the data)
> could refer to string or nonstring data, the length is described in octet
> lengths. For example, **SQLGetInfoW** will still take the length as
> count-of-bytes, but **SQLExecDirectW** will use count-of-characters.
>
> Count-of-characters refers to the number of bytes (octets) for ANSI functions
> and the number of WCHAR (16-bit words) for UNICODE functions. In particular, a
> double-byte character sequence (DBCS) or a multibyte character sequence (MBCS)
> can be composed of multiple bytes. A UTF-16 Unicode character sequence can be
> composed of multiple WCHARs.

From [Unicode](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode?view=sql-server-ver17):

> Currently, the only Unicode encoding that ODBC supports is UCS-2, which uses a
> 16-bit integer (fixed length) to represent a character.

`SQLConnectW`'s three length arguments are string lengths only, so all three are
count-of-characters, i.e. **`SQLWCHAR` (16-bit word) counts**. A non-BMP
character encoded as a surrogate pair is two `SQLWCHAR`s and counts as two. This
is the entrypoint convention; it is distinct from `SQL_C_WCHAR` **target
buffers** (`SQLGetData`/`SQLBindCol`), whose `BufferLength` and indicator stay
byte-counted per the earlier architect decision in `docs/archive/deferred.md`.

### Driver Manager guidelines (applicable)

Verbatim from the function page's "Driver Manager Guidelines" section:

> - If the data source name cannot be found or *ServerName* is a null pointer,
>   the Driver Manager locates the default data source specification and
>   connects to the associated driver. The Driver Manager passes to the driver
>   the *UserName* and *Authentication* arguments unmodified, and "DEFAULT" for
>   the *ServerName* argument.
> - If the data source name cannot be found or *ServerName* is a null pointer,
>   and the default data source specification does not exist, the Driver
>   Manager returns SQL\_ERROR with SQLSTATE IM002 (Data source name not found
>   and no default driver specified).

That resolution is the Driver Manager's, before the driver is called. flex-odbc
is the driver and its ABI tests, the harness, and direct-FFI callers bypass the
DM, so the host mirrors the landed ANSI `SQLConnect`: a null or empty
`ServerName` is `IM002` and no default-DSN lookup happens. See "Resolved
decisions" below.

## Host behavior contract

The wide entrypoint mirrors `SQLConnect` exactly, with `SQLWCHAR` at the
boundary. It decodes each input to a Rust `String`, builds the same connection
string, and calls the existing `connect()`. It adds no protocol frame: the
connection string is UTF-8 in the existing `ConnectRequest`, and the sidecar is
not aware of the width.

Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_DBC, ...)`; a wrong handle type, a
   null handle, or a stale/freed token is `SQL_INVALID_HANDLE` with no
   diagnostic. A disconnected DBC is the normal input; it is not rejected.
2. **Clear diagnostics.** The DBC's diagnostic records are cleared.
3. **Read the three inputs in order** `ServerName`, `UserName`,
   `Authentication`, each with `read_wide_string(ptr, i32::from(length))`:
   - A null pointer is an empty string. The null check precedes the length
     check, so a null pointer with a negative length is empty, not `HY090`
     (ANSI `read_bytes` parity).
   - `SQL_NTS` (`-3`) scans to the first NUL `SQLWCHAR`, bounded by
     `MAX_STRING_UNITS` (524,288 units, a host limit). An unterminated buffer
     that reaches the bound is `StringTooLong` -> `SQL_ERROR`/`HY090`.
   - Any other negative length is `InvalidLength` -> `SQL_ERROR`/`HY090`.
   - A non-negative length reads exactly that many `SQLWCHAR`s (it does not scan
     for a NUL). `SQLSMALLINT` caps an explicit length at 32,767, below
     `MAX_STRING_UNITS`, so the explicit-length too-long branch is unreachable
     through this entrypoint; it remains in the shared reader.
   - The units are decoded as UTF-16LE with the host's existing lossy
     convention (`String::from_utf16_lossy`); lone surrogates are not specified
     by the reference and are not tested.
   - The read failure diagnostic is `HY090` with a host-defined message; the
     message text is not asserted.
   - Because the reads are ordered, a bad `UserName` or `Authentication` length
     is reported even when `ServerName` is empty.
4. **Empty DSN.** `server.trim().is_empty()` -> `SQL_ERROR`/`IM002`. This check
   is before `connect()`, so it wins over `08002` on an already-open DBC.
5. **Build the connection string** exactly as ANSI: for `("DSN", server)`,
   `("UID", user)`, `("PWD", auth)`, append `KEY=quote_value(value);` only when
   the value is non-empty. `quote_value` braces a value containing `;`, `{`,
   `}`, or `=`, or with surrounding whitespace, doubling `}`. A null or empty
   `UserName`/`Authentication` is omitted entirely, so `ServerName = "mock"`
   with null credentials sends `DSN=mock;`.
6. **Connect** by reusing `connect(&dbc, &connection_string)` unchanged:
   - already connected -> `SQL_ERROR`/`08002`;
   - a string that trims to empty -> `SQL_ERROR`/`08001` (unreachable from
     `SQLConnectW`: a blank `ServerName` is `IM002` in step 4, and otherwise the
     string starts with `DSN=`; kept for parity);
   - a missing environment or an unexpected reply -> `SQL_ERROR`/`08001`;
   - a transport failure -> `SQL_ERROR`/`08001` and the sidecar is shut down;
   - a sidecar `OperationResponse.success == false` is mapped through
     `handle_operation` (its SQLSTATE, `HY000` when blank);
   - success sets the connection's connected flag.
7. **Return.** There are no output arguments: `SQLConnectW` writes nothing back
   and returns `SQL_SUCCESS` only on success.

Return set: `SQL_SUCCESS`, `SQL_ERROR`, `SQL_INVALID_HANDLE`. It cannot return
`SQL_SUCCESS_WITH_INFO` or `SQL_STILL_EXECUTING`, even though the reference's
Returns lists them: this slice has no output buffer or attribute substitution
that would post `01004`/`01S02`/`IM006`, and async is out of scope.

Out of scope: DM-side default-DSN resolution, DSN lookup and the
`IM001`/`IM003`/`IM004`/`IM005`/`IM006`/`IM009`/`IM010`/`IM014`/`IM015`
paths, dialogs, translation DLLs, connection pooling, and async
(`HY008`/`HY114`/`S1118`). `08003` and `HY024` are not produced (no rows on
the function's SQLSTATE table), and the HY090 clause about *NameLength1*
exceeding the maximum DSN length is a DM DSN-lookup rule the host does not
enforce (ANSI parity).

## Scenarios

No `ScenarioDefinition` is added: the behavior is host-local at the entrypoint,
the sidecar sees the same `connect` frame, and no SQL Server capture is
available. Each row below is a host test scenario, classified for replay.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `connect_w_utf16_dsn_sql_nts` | A UTF-16 `ServerName` with `SQL_NTS` connects; null `UserName`/`Authentication` are omitted, so the sidecar receives `DSN=mock;`. | none / portable (driver-owned; no capture exists) | ABI 1 |
| `connect_w_explicit_character_length` | `NameLength1` counts `SQLWCHAR`s: an explicit 4 selects `mock` from a longer buffer. | none / portable | ABI 2 |
| `connect_w_credentials_are_included` | `UserName`/`Authentication` become `UID=`/`PWD=` in the request string. | none / portable | ABI 3 |
| `connect_w_non_ascii_value` | `café` survives UTF-16 -> UTF-8 (`DSN=café;`). | none / portable | ABI 4 |
| `connect_w_surrogate_pair_counts_two_units` | A non-BMP name is two units; explicit `NameLength1` 2 decodes it and connects. | none / portable | ABI 5 |
| `connect_w_special_characters_are_quoted` | `quote_value` braces a value containing `;` and doubles `}`. | none / portable | ABI 6 |
| `connect_w_empty_server_name` | A null or empty `ServerName` is `IM002`; a null pointer ignores its length. | none / portable | ABI 7-8 |
| `connect_w_whitespace_server_name` | A whitespace-only name trims to empty and is `IM002`. | none / portable | ABI 9 |
| `connect_w_bad_argument_length` | Any negative `NameLength1/2/3` other than `SQL_NTS` is `HY090`; the ordered reads report a bad user length even with a valid server. | none / portable | ABI 10-11 |
| `connect_w_second_connect_while_open` | Reconnecting an open DBC is `08002`. | none / portable | ABI 12 |
| `connect_w_empty_server_on_open_dbc` | `IM002` is checked before `connect`, so it wins over `08002`. | none / portable | ABI 12 |
| `connect_w_invalid_handle` | A null DBC and a stale/freed DBC are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates it before the driver) | ABI 13 |
| `connect_w_sidecar_failure` | A sidecar rejection is mapped through `handle_operation` (blank -> `HY000`). | none / portable | inherited (`connect()`; ANSI `process_lifecycle`) |
| `connect_w_transport_failure` | A transport failure is `08001` and shuts the sidecar down. | none / portable | inherited (`connect()`; ANSI `process_lifecycle`) |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLConnectW` | UTF-16 `ServerName="mock"`, `SQL_NTS`, null user/auth | `SQL_SUCCESS` | — | report line `DSN=mock;` |
| `SQLConnectW` | explicit `NameLength1` = 4 | `SQL_SUCCESS` | — | report line `DSN=mock;` |
| `SQLConnectW` | `UserName="user"`, `Authentication="secret"` | `SQL_SUCCESS` | — | report line `DSN=mock;UID=user;PWD=secret;` |
| `SQLConnectW` | non-ASCII `ServerName="café"` | `SQL_SUCCESS` | — | report line `DSN=café;` |
| `SQLConnectW` | non-BMP name, explicit length 2 | `SQL_SUCCESS` | — | report line `DSN=😀;` (pair intact) |
| `SQLConnectW` | value needing braces (`a;b}`) | `SQL_SUCCESS` | — | report line `DSN={a;b}}};` (`}` doubled) |
| `SQLConnectW` | null `ServerName` (length ignored) | `SQL_ERROR` | `IM002` | none |
| `SQLConnectW` | empty `ServerName` (`""`, `SQL_NTS`) | `SQL_ERROR` | `IM002` | none |
| `SQLConnectW` | whitespace-only `ServerName` | `SQL_ERROR` | `IM002` | none |
| `SQLConnectW` | empty `ServerName` on an open DBC | `SQL_ERROR` | `IM002` (before `connect`) | none |
| `SQLConnectW` | `NameLength1/2/3` < 0, not `SQL_NTS` | `SQL_ERROR` | `HY090` | none |
| `SQLConnectW` | `SQL_NTS` scan exceeds `MAX_STRING_UNITS` | `SQL_ERROR` | `HY090` | none |
| `SQLConnectW` | second connect on an open DBC, non-empty server | `SQL_ERROR` | `08002` | none |
| `SQLConnectW` | null / stale / freed DBC | `SQL_INVALID_HANDLE` | — | none |
| `SQLConnectW` | sidecar operation failure | `SQL_ERROR` | sidecar state (blank -> `HY000`) | none |
| `SQLConnectW` | transport failure | `SQL_ERROR` | `08001` | sidecar shut down |

`read_wide_string` is already covered by the `strings.rs::wide_*` unit tests
(the `SQLDriverConnectW` fixture); this spec adds no reader test.

## Test plan

### `sdk/abi-tests/tests/connect.rs::connect_w_through_the_dll`

Mirror `allocates_sets_env_attr_and_frees_through_the_dll` (same
`CONFIG_ENV_LOCK`, temporary `driver.properties`, mock sidecar, env/attr/DBC
allocation and cleanup). Add:

- `type ConnectWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;`
- reuse the existing `wide(text)` helper (`common/mod.rs::wide`) and
  `diagnostic_state` (`common/mod.rs::diagnostic_state`).

`SQLConnectW` has no output buffer, so the decoded/built connection string is
asserted through the mock's existing report channel: set
`MOCK_SIDECAR_REPORT` to a temp file before allocating the environment (the mock
inherits the variable at spawn and appends one line per `connect`), and remove
the variable after the test under `CONFIG_ENV_LOCK`. Read the last line after
each successful connect. No mock change is needed.

Assertions, in this order (use one DBC and `SQLDisconnect` between successful
connects):

1. `ServerName="mock"`, `NameLength1 = SQL_NTS`, null user/auth ->
   `SQL_SUCCESS`; report line `DSN=mock;`.
2. `ServerName` buffer `"mock\0..."`, explicit `NameLength1 = 4` ->
   `SQL_SUCCESS`; report line `DSN=mock;`, then disconnect.
3. `ServerName="mock"`, `UserName="user"`, `Authentication="secret"` ->
   `SQL_SUCCESS`; report line `DSN=mock;UID=user;PWD=secret;`, then disconnect.
4. `ServerName="café"`, `SQL_NTS` -> `SQL_SUCCESS`; report line
   `DSN=café;`, then disconnect.
5. `ServerName="😀"` (surrogate pair), explicit `NameLength1 = 2` ->
   `SQL_SUCCESS`; report line `DSN=😀;`, then disconnect.
6. `ServerName="a;b}"`, `SQL_NTS` -> `SQL_SUCCESS`; report line
   `DSN={a;b}}};`, then disconnect.
7. Null `ServerName` with `NameLength1 = -5` -> `SQL_ERROR`, diagnostic
   `IM002` (null reads as empty; the null check precedes the length check).
8. `ServerName=""`, `SQL_NTS` -> `SQL_ERROR`, diagnostic `IM002`.
9. `ServerName="  "`, `SQL_NTS` -> `SQL_ERROR`, diagnostic `IM002`.
10. `ServerName="mock"`, `NameLength1 = -5` -> `SQL_ERROR`, diagnostic
    `HY090`.
11. `ServerName="mock"`, `UserName="user"`, `NameLength2 = -5` ->
    `SQL_ERROR`, diagnostic `HY090`.
12. Connect `"mock"`, then call again on the open DBC -> `SQL_ERROR`,
    diagnostic `08002`; while still open, call with an empty `ServerName` ->
    `SQL_ERROR`, diagnostic `IM002` (precedence); then disconnect.
13. Null DBC, then a freshly allocated and freed DBC -> `SQL_INVALID_HANDLE`.

Optional, only if the coder wants transport coverage in the ABI tier: a
`ServerName` whose built string contains `FAIL` makes the mock reject the
connect (default `MOCK_SIDECAR_SQLSTATE` `HY000`). The shared `connect()`
mapping is already covered by the ANSI `process_lifecycle` tier; do not add a
mock mode or a new helper for it.

### Unit tests

None. `read_wide_string` is covered by the `strings.rs::wide_*` tests; no new
helper is expected. If implementation needs one, the fixture is frozen: stop and
route the change through the architect as a new fixture commit.

### ANSI tests this spec mirrors

- `test-harness/src/lib.rs::run_ok_path` (lines 2628-2654): `SQLConnect` with
  server `mock`, user `user`, auth `secret` succeeds; an empty server is
  `SQL_ERROR`/`IM002`.
- `sdk/abi-tests/tests/connect.rs::driver_connect_w_through_the_dll`: the
  direct-FFI wide test pattern (`wide`, `diagnostic_state`, disconnect between
  successful calls, null and freed handle cases).
- The SDK `DriverApi::connect` helper and `SqlConnectFn` show the call shape;
  no scenario is added to `tools/sqlserver-baseline/Scenarios/`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, and `KNOWN_CALLS`
  are unchanged; the replay runner keeps driving ANSI `SQLDriverConnect` and
  `SQLConnect` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set).
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `connect_empty_connection_string` remains pending (captured `IM002` vs host
  `08001` for ANSI `SQLDriverConnect`); `SQLConnectW` does not change its
  capture or host result.
- Assertions: direct `assert_eq!` in the ABI test for the return code and
  `diagnostic_state` for the SQLSTATE; there is no output buffer to compare.
  No `step_matches` changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `SQLConnectW` next to
  `SQLConnect`. `sdk/abi-tests/tests/export_table.rs` compares the actual DLL
  export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol automatically. Add `ConnectWFn` and the `connect_w_through_the_dll`
  test.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 37 exports" -> "the 38 exports"; add
  a `SQLConnectW` row (reference-derived, ABI `connect_w_through_the_dll`,
  UTF-16LE `ServerName`/`UserName`/`Authentication`, `SQLWCHAR`-counted
  `NameLength1/2/3`, `IM002`/`HY090`/`08002`/`08001`, no output arguments) and
  extend the no-capture note to name both wide entrypoints.
- `docs/handoff.md`: "Implemented surface: 37 exports" -> 38 with
  `SQLConnectW`; change "the first Phase 5 wide entrypoint (`SQLDriverConnectW`)
  is in place" to two wide entrypoints, and keep "the remaining wide entrypoints
  remain".
- `DEVELOPMENT.md`: "the 37 exports" -> 38; the ABI row's test count `20` ->
  21; the harness connect paragraph gains the wide `SQLConnectW` direct-FFI
  coverage. Unit-test counts do not change (no new unit tests).
- `docs/archive/roadmap.md`: Phase 5 ledger line gains the wide `SQLConnectW` beside the
  wide `SQLDriverConnectW`.
- `sdk/src/odbc/ffi/mod.rs`: add `SQLConnectW` to the `connection` re-export
  list beside `SQLConnect`.
- `sdk/src/odbc/functions.rs`: no table change. `SQL_API_SQLCONNECT` (id 7)
  covers the ANSI and wide symbols; the W export is a new symbol, not a new id,
  and the ODBC3 bitmap stays 38 set bits.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)`; update the comment to "38 exported symbols over
  36 supported ids (the two W symbols share ids 7 and 41)".
- No baseline, generated CSV, proto, or sample changes. No `sdk/` behavior
  change beyond the new `SQLConnectW` export in
  `sdk/src/odbc/ffi/connection.rs`.

## Resolved decisions / deferred

1. **Units: WCHAR counts.** `NameLength1`, `NameLength2`, and `NameLength3` are
   `SQLWCHAR` (16-bit word) counts. The function page says each is "in
   characters"; the Unicode Function Arguments page defines that as WCHAR for
   Unicode functions, and `SQLConnect` is in that page's ANSI/Unicode list. This
   is not the `SQL_C_WCHAR` target-buffer byte convention in `docs/archive/deferred.md`.
2. **Null / empty `ServerName`: ANSI parity, `IM002`.** The reference's
   Driver Manager guidelines resolve a null `ServerName` to the default DSN or
   `IM002` before the driver sees it. Direct-FFI callers and the ABI tests
   bypass the DM, and the landed ANSI host reads the null as empty and returns
   `IM002`; the wide form matches. No default-DSN lookup is added.
3. **`08003` and `HY024` are not assigned.** They have no row on the
   `SQLConnect` SQLSTATE table. `08003` belongs to `SQLDisconnect` and statement
   allocation; `HY024` belongs to the attribute setters.
4. **`SQL_NTS` stays.** The ANSI path accepts it and the W form must match.
   `SQL_NTS` is `-3` in `um/sql.h`; the HY090 row accepts it by excluding it.
   The function page has no Unicode section and no `SQL_NTS` prose; the unit
   rules come from the Unicode Function Arguments page.
5. **`08002` is a (DM) row but the host enforces it**, as it does for ANSI
   `SQLConnect` and `SQLDriverConnect`; parity requires the same for the wide
   form.
6. **`SQL_SUCCESS_WITH_INFO` / `SQL_STILL_EXECUTING` are unreachable here.**
   The reference's Returns lists them for the DM's attribute and async paths;
   this slice has neither.
7. **No transport/SQLSTATE `08S01` mapping change.** The shared `connect()`
   reports transport failure as `08001`, and that is out of scope for this
   function.

## Conflicts / pending

- None. No reference/capture conflict: there is no capture for this entrypoint.
