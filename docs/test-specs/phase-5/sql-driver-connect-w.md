# SQLDriverConnectW (Phase 5)

## Reference

- [SQLDriverConnect function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17)
- [Unicode](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode?view=sql-server-ver17)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
- Windows SDK `um/sql.h` / `um/sqlext.h` (10.0.26100.0) for `SQLWCHAR`, `SQL_NTS`, and the
  `SQL_DRIVER_*` completion values.

This is a **reference-derived spec**. There is no SQL Server capture for the wide
entrypoint and CI has no SQL Server, so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json` is unchanged. The precedent is
`docs/test-specs/phase-5/sql-attributes.md`. The tests of record are the direct-FFI
ABI test and the helper unit tests; the capture-based replay set is unchanged.

The target is `SQLDriverConnectW` only. The ANSI `SQLDriverConnect` is already
landed (`sdk/src/odbc/ffi/connection.rs`) and is the behavioral template: the wide
form changes only the boundary encoding (UTF-16LE instead of the active code page).

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_ERROR,
SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

### SQLSTATE

The function page's table, verbatim. The notation "(DM)" precedes SQLSTATEs the
reference attributes to the Driver Manager; the return code is SQL_ERROR unless
noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer \**OutConnectionString* was not large enough to return the entire connection string, so the connection string was truncated. The length of the untruncated connection string is returned in \**StringLength2Ptr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S00 | Invalid connection string attribute | An invalid attribute keyword was specified in the connection string (*InConnectionString*), but the driver was able to connect to the data source anyway. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | The driver did not support the specified value pointed to by the *ValuePtr* argument in **SQLSetConnectAttr** and substituted a similar value. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S08 | Error saving file DSN | The string in *\*InConnectionString* contained a **FILEDSN** keyword, but the .dsn file was not saved. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S09 | Invalid keyword | (DM) The string in *\*InConnectionString* contained a **SAVEFILE** keyword but not a **DRIVER** or a **FILEDSN** keyword. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
| 08002 | Connection name in use | (DM) The specified *ConnectionHandle* had already been used to establish a connection with a data source, and the connection was still open. |
| 08004 | Server rejected the connection | The data source rejected the establishment of the connection for implementation-defined reasons. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was attempting to connect failed before the **SQLDriverConnect** function completed processing. |
| 28000 | Invalid authorization specification | Either the user identifier or the authorization string, or both, as specified in the connection string (*InConnectionString*), violated restrictions defined by the data source. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the \*szMessageText* buffer describes the error and its cause. |
| HY000 | General error: Invalid file dsn | (DM) The string in \**InConnectionString* contained a FILEDSN keyword, but the name of the .dsn file was not found. |
| HY000 | General error: Unable to create file buffer | (DM) The string in \**InConnectionString* contained a FILEDSN keyword, but the .dsn file was unreadable. |
| HY001 | Memory allocation error | The Driver Manager was unable to allocate memory required to support execution or completion of the **SQLDriverConnect** function. The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The function was called, and before it completed execution, the [SQLCancelHandle function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLDriverConnect** function was called again on the *ConnectionHandle*. Or, the **SQLDriverConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) Another asynchronously executing function (not **SQLDriverConnect**) was called for the *ConnectionHandle* and was still executing when the **SQLDriverConnect** function was called. |
| HY013 | Memory management error | The **SQLDriverConnect** function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *StringLength1* was less than 0 and was not equal to SQL_NTS. (DM) The value specified for argument *BufferLength* was less than 0. |
| HY092 | Invalid attribute/option identifier | (DM) The *DriverCompletion* argument was SQL_DRIVER_PROMPT, and the *WindowHandle* argument was a null pointer. |
| HY110 | Invalid driver completion | (DM) The value specified for the argument *DriverCompletion* was not equal to SQL_DRIVER_PROMPT, SQL_DRIVER_COMPLETE, SQL_DRIVER_COMPLETE_REQUIRED, or SQL_DRIVER_NOPROMPT. (DM) Connection pooling was enabled, and the value specified for the argument *DriverCompletion* was not equal to SQL_DRIVER_NOPROMPT. |
| HYC00 | Optional feature not implemented | The driver does not support the version of ODBC behavior that the application requested. |
| HYT00 | Timeout expired | The login timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_LOGIN_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the specified data source name does not support the function. |
| IM002 | Data source not found and no default driver specified | (DM) The data source name specified in the connection string (*InConnectionString*) was not found in the system information, and there was no default driver specification. (DM) ODBC data source and default driver information could not be found in the system information. |
| IM003 | Specified driver could not be loaded | (DM) The driver listed in the data source specification in the system information or specified by the **DRIVER** keyword was not found or could not be loaded for some other reason. |
| IM004 | Driver's **SQLAllocHandle** on SQL_HANDLE_ENV failed | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with an *fHandleType* of SQL_HANDLE_ENV and the driver returned an error. |
| IM005 | Driver's **SQLAllocHandle** on SQL_HANDLE_DBC failed. | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with an *fHandleType* of SQL_HANDLE_DBC and the driver returned an error. |
| IM006 | Driver's **SQLSetConnectAttr** failed | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLSetConnectAttr** function and the driver returned an error. |
| IM007 | No data source or driver specified; dialog prohibited | No data source name or driver was specified in the connection string, and *DriverCompletion* was SQL_DRIVER_NOPROMPT. |
| IM008 | Dialog failed | The driver attempted to display its login dialog box and failed.*WindowHandle* was a null pointer, and *DriverCompletion* was not SQL_DRIVER_NO_PROMPT. |
| IM009 | Unable to load translation DLL | The driver was unable to load the translation DLL that was specified for the data source or for the connection. |
| IM010 | Data source name too long | (DM) The attribute value for the DSN keyword was longer than SQL_MAX_DSN_LENGTH characters. |
| IM011 | Driver name too long | (DM) The attribute value for the **DRIVER** keyword was longer than 255 characters. |
| IM012 | DRIVER keyword syntax error | (DM) The keyword-value pair for the **DRIVER** keyword contained a syntax error. (DM) The string in *\*InConnectionString* contained a **FILEDSN** keyword, but the .dsn file did not contain a **DRIVER** keyword or a **DSN** keyword. |
| IM014 | The specified DSN contains an architecture mismatch between the Driver and Application | (DM) 32-bit application uses a DSN connecting to a 64-bit driver; or vice versa. |
| IM015 | Driver's SQLDriverConnect on SQL_HANDLE_DBC_INFO_HANDLE failed | If a driver returns SQL_ERROR, the Driver Manager will return SQL_ERROR to the application and the connection will fail. For more information about SQL_HANDLE_DBC_INFO_TOKEN, see [Developing Connection-Pool Awareness in an ODBC Driver](../develop-driver/developing-connection-pool-awareness-in-an-odbc-driver). |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |
| S1118 | Driver does not support asynchronous notification | When the driver does not support asynchronous notification, you cannot set SQL_ATTR_ASYNC_DBC_EVENT or SQL_ATTR_ASYNC_DBC_RETCODE_PTR. |

SQLSTATEs this slice can produce: `01004`, `08001`, `08002`, `08S01`, `HY000`,
`HY090`, and `SQL_INVALID_HANDLE` (a return code, not an SQLSTATE). The table has
**no 08003, HY009, or HY024 row**, so this spec does not assign those states to
`SQLDriverConnectW`. `08002` is marked (DM) but the host already enforces it for
the ANSI entrypoint, and parity requires the same for the wide form.

### Argument rules

- *StringLength1* [Input] Length of \**InConnectionString*, in characters if the
  string is Unicode, or bytes if string is ANSI or DBCS.
- *OutConnectionString* [Output] Pointer to a buffer for the completed connection
  string. Upon successful connection to the target data source, this buffer
  contains the completed connection string. Applications should allocate at
  least 1,024 characters for this buffer.
  If *OutConnectionString* is NULL, *StringLength2Ptr* will still return the
  total number of characters (excluding the null-termination character for
  character data) available to return in the buffer pointed to by
  *OutConnectionString*.
- *BufferLength* [Input] Length of the \**OutConnectionString* buffer, in
  characters.
- *StringLength2Ptr* [Output] Pointer to a buffer in which to return the total
  number of characters (excluding the null-termination character) available to
  return in \**OutConnectionString*. If the number of characters available to
  return is greater than or equal to *BufferLength*, the completed connection
  string in \**OutConnectionString* is truncated to *BufferLength* minus the
  length of a null-termination character.
- *DriverCompletion* [Input] Flag that indicates whether the Driver Manager or
  driver must prompt for more connection information: SQL_DRIVER_PROMPT,
  SQL_DRIVER_COMPLETE, SQL_DRIVER_COMPLETE_REQUIRED, or SQL_DRIVER_NOPROMPT.

The function page contains no separate "Unicode" heading and no prose about
`SQL_NTS`; do not attribute either to it. `SQL_NTS` is `-3` in `um/sql.h`, and
the HY090 row above accepts it by excluding it from the invalid-length rule.
The unit definitions are on the Unicode Function Arguments page.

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

`SQLDriverConnectW`'s arguments are all character strings or string lengths, so
all three lengths are count-of-characters, i.e. **`SQLWCHAR` (16-bit word)
counts**: `StringLength1`, `BufferLength`, and `StringLength2Ptr`. A non-BMP
character encoded as a surrogate pair is two `SQLWCHAR`s and counts as two.
This is the entrypoint convention; it is distinct from `SQL_C_WCHAR` **target
buffers** (`SQLGetData`/`SQLBindCol`), whose `BufferLength` and indicator stay
byte-counted per the earlier architect decision in `docs/archive/deferred.md`.

`SQLDriverConnect` is named in that page's list of functions that support both
ANSI and Unicode versions. The octet exception in the quote is for functions
whose length could refer to nonstring data (the page's example is `SQLGetInfoW`),
not for this entrypoint's string lengths. The architect confirmed this reading
against the page on 2026-12-03.

## Host behavior contract

The wide entrypoint mirrors `SQLDriverConnect` exactly, with `SQLWCHAR` at the
boundary. It adds no protocol frame: the connection string is decoded to a Rust
`String`, sent as UTF-8 in the existing `ConnectRequest`, and the request is
echoed back re-encoded as UTF-16LE. The sidecar is not aware of the width.

Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_DBC, ...)`; a wrong handle type, a
   null handle, or a stale/freed token is `SQL_INVALID_HANDLE` with no
   diagnostic. A disconnected DBC is the normal input; it is not rejected.
2. **Clear diagnostics.** The DBC's diagnostic records are cleared.
3. **Read the input string** (`read_wide_string`):
   - A null `InConnectionString` is an empty string, exactly as the ANSI
     `read_bytes` does; it falls through to the empty-string check in step 4.
   - `SQL_NTS` (`-3`) scans to the first NUL `SQLWCHAR`, bounded by the host's
     string limit; any other negative length is `SQL_ERROR`/`HY090`.
   - A non-negative length reads exactly that many `SQLWCHAR`s (it does not scan
     for a NUL); a length above the host limit is `SQL_ERROR`/`HY090`.
   - The WCHARs are decoded as UTF-16LE. Decoding uses the host's existing
     lossy convention (`String::from_utf16_lossy`, as in
     `convert/parameter.rs`); lone surrogates are not specified by the reference
     and are not tested.
4. **Connect** by reusing `connect(&dbc, &connection_string)` unchanged:
   - already connected -> `SQL_ERROR`/`08002`;
   - a string that trims to empty -> `SQL_ERROR`/`08001`;
   - a missing environment, an unexpected reply, or a transport failure ->
     `SQL_ERROR`/`08001` (a transport failure shuts the sidecar down);
   - a sidecar `OperationResponse.success == false` is mapped through
     `handle_operation` (its SQLSTATE, `HY000` when blank);
   - success sets the connection's connected flag.
5. **Echo the request** only after `SQL_SUCCESS` (the ANSI path returns the
   connect code directly on any warning/error):
   - `StringLength2Ptr`, when non-null, receives the full UTF-16 code-unit count
     of the echoed string, excluding the NUL, capped at `SQLSMALLINT::MAX`. It is
     written even when the output pointer is null or `BufferLength` is 0.
   - A null `OutConnectionString` or `BufferLength == 0` writes no text and
     returns `SQL_SUCCESS`.
   - Otherwise copy at most `BufferLength - 1` `SQLWCHAR`s and write a
     terminating NUL `SQLWCHAR`.
   - Truncation is measured in `SQLWCHAR`s and is **pair-safe**: never split a
     UTF-16 surrogate pair. If the copy would end between a high surrogate and
     its low surrogate, back off one unit (copy one fewer `SQLWCHAR`) and write
     the NUL. A short buffer, including one whose only lost unit was the
     high surrogate and `BufferLength == 1`, is `SQL_SUCCESS_WITH_INFO` with
     `01004` on the DBC.
   - `BufferLength == 0` is `SQL_SUCCESS`: no text is written, and
     `StringLength2Ptr` still reports the full WCHAR count (the architect's
     confirmed parity rule).
   - A negative `BufferLength` (any negative value, not only `SQL_NTS`) is
     treated as no output buffer: no text is written, `StringLength2Ptr` is
     still set when non-null, and the connection result
     (`SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`) is returned so the connection
     stays open. The ANSI and wide entrypoints share this rule; the reference's
     `HY090` for a negative `BufferLength` is marked (DM). The shared
     `write_output_string`/`write_wide_output_string` helpers keep rejecting a
     negative length for their other callers; the connect entrypoints handle it
     themselves (architect decision, 2026-12-20).
6. **Ignore** `WindowHandle` and `DriverCompletion`, as the ANSI entrypoint does
   (the existing deferred entry in `docs/archive/deferred.md`: prompting and connection
   completion are out of scope, so every completion value behaves as
   `SQL_DRIVER_NOPROMPT`).

Out of scope: `FILEDSN`/`SAVEFILE` handling, DSN lookup, dialogs, output
connection-string normalization, and server-side completion. The sidecar echoes
no normalized string, so the host echoes the request.

### Wide helper contract (`sdk/src/odbc/ffi/strings.rs`)

Add helpers beside the ANSI ones, with the same error surface:

- `read_wide_string(pointer: *const SQLWCHAR, length: SQLINTEGER)
  -> Result<String, DriverError>`: null -> empty; `SQL_NTS` -> bounded NUL scan;
  negative other than `SQL_NTS` -> `DriverError::InvalidLength`; explicit length
  in `SQLWCHAR` units; above the bound -> `DriverError::StringTooLong`; decode as
  UTF-16LE (lossy). The existing `MAX_STRING_BYTES` bound applies to the WCHAR
  count (a host limit, not an ODBC rule).
- `write_wide_output_string(destination: *mut SQLWCHAR,
  buffer_length: SQLSMALLINT, source: &str, length_pointer: *mut SQLSMALLINT)
  -> SQLRETURN`: negative length -> `SQL_ERROR`; encode with `encode_utf16`;
  write the full unit count to `length_pointer`; null destination or length 0 ->
  `SQL_SUCCESS`; copy at most `buffer_length - 1` units plus a NUL unit;
  truncation is pair-safe (back off one unit rather than split a surrogate
  pair) and returns `SQL_SUCCESS_WITH_INFO`.

## Scenarios

No `ScenarioDefinition` is added: the behavior is host-local at the entrypoint,
the sidecar sees the same `connect` frame, and no SQL Server capture is
available. Each row below is a host test scenario, classified for replay.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `driver_connect_w_utf16_dsn_sql_nts` | A UTF-16 `DSN=mock;` with `SQL_NTS` connects and echoes the request. | none / portable (driver-owned; no capture exists) | ABI |
| `driver_connect_w_non_ascii_value` | A non-ASCII value (e.g. `café`) survives the UTF-16 -> UTF-8 -> UTF-16 boundary. | none / portable | ABI |
| `driver_connect_w_explicit_character_length` | `StringLength1` counts `SQLWCHAR`s: an explicit length selects a prefix and ignores trailing bytes. | none / portable | ABI |
| `driver_connect_w_truncation` | `BufferLength` counts `SQLWCHAR`s: a 5-unit buffer copies 4 units + NUL, reports the full unit count, and posts `01004`; truncation is pair-safe. | none / portable | ABI |
| `driver_connect_w_null_output_buffer` | A null output pointer still writes the full unit count and succeeds. | none / portable | ABI |
| `driver_connect_w_bad_input_length` | A negative `StringLength1` other than `SQL_NTS` is `SQL_ERROR`/`HY090`. | none / portable | ABI |
| `driver_connect_w_negative_output_length` | A negative `BufferLength` (any negative value, including `SQL_NTS`) writes no text, still sets `StringLength2Ptr`, and returns the connection result so the connection stays open (ANSI and wide share the rule; the reference `HY090` is (DM)). | none / portable | ABI |
| `driver_connect_w_zero_output_length` | `BufferLength == 0` writes no text, sets the length, and succeeds. | none / portable | ABI |
| `driver_connect_w_second_connect_while_open` | Reconnecting an open DBC is `SQL_ERROR`/`08002`. | none / portable | ABI |
| `driver_connect_w_empty_string` | An empty UTF-16 string is `SQL_ERROR`/`08001` (ANSI parity). | none / portable | ABI |
| `driver_connect_w_invalid_handle` | A null DBC and a stale/freed DBC are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates it before the driver) | ABI |
| `wide_nts_reads_to_the_nul` | The wide reader stops at the first NUL WCHAR. | none / portable | unit |
| `wide_explicit_length_is_honoured` | The wide reader reads exactly the explicit WCHAR count. | none / portable | unit |
| `wide_null_pointer_is_an_empty_string` | A null input is empty, not an error. | none / portable | unit |
| `wide_negative_length_other_than_nts_is_rejected` | `-5` is `InvalidLength`; `SQL_NTS` is not. | none / portable | unit |
| `wide_length_is_counted_in_wchar_units_not_bytes` | A surrogate pair is two units; byte counting would fail. | none / portable | unit |
| `wide_truncation_does_not_split_a_surrogate_pair` | A cut between a high and low surrogate backs off one unit and still reports `01004`. | none / portable | unit |
| `wide_output_truncates_with_info` | The writer truncates to `BufferLength - 1` units, NUL-terminates, and reports the full unit count. | none / portable | unit |
| `wide_output_reports_full_length` | A large buffer reports the untruncated unit count. | none / portable | unit |
| `wide_null_output_buffer_is_tolerated` | A null destination still reports the length. | none / portable | unit |
| `wide_negative_output_length_is_an_error` | A negative `BufferLength` is `SQL_ERROR`. | none / portable | unit |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLDriverConnectW` | valid UTF-16 DSN, `SQL_NTS` | `SQL_SUCCESS` | — | echo == input; `StringLength2Ptr` = unit count |
| `SQLDriverConnectW` | non-ASCII value | `SQL_SUCCESS` | — | echo == input UTF-16 |
| `SQLDriverConnectW` | explicit length, trailing junk | `SQL_SUCCESS` | — | echo == exact prefix |
| `SQLDriverConnectW` | `BufferLength` 5 for a 9-unit echo | `SQL_SUCCESS_WITH_INFO` | `01004` | 4 units + NUL; length 9 |
| `SQLDriverConnectW` | cut between a high and low surrogate | `SQL_SUCCESS_WITH_INFO` | `01004` | one fewer unit (pair intact) + NUL; full length |
| `SQLDriverConnectW` | null output pointer | `SQL_SUCCESS` | — | no text; length 9 |
| `SQLDriverConnectW` | `BufferLength` 0 | `SQL_SUCCESS` | — | no text; length 9 |
| `SQLDriverConnectW` | `StringLength1` = -5 | `SQL_ERROR` | `HY090` | none |
| `SQLDriverConnectW` | `BufferLength` = -1 or -3 (`SQL_NTS`) | `SQL_SUCCESS` | — | no text; length 9; connection stays open |
| `SQLDriverConnectW` | second connect on an open DBC | `SQL_ERROR` | `08002` | none |
| `SQLDriverConnectW` | empty connection string | `SQL_ERROR` | `08001` | none |
| `SQLDriverConnectW` | null / stale DBC | `SQL_INVALID_HANDLE` | — | none |
| `SQLDriverConnectW` | sidecar operation failure | `SQL_ERROR` | sidecar state (blank -> `HY000`) | none |
| `SQLDriverConnectW` | transport failure | `SQL_ERROR` | `08001` | sidecar shut down |
| `read_wide_string` | null pointer | `Ok("")` | — | — |
| `read_wide_string` | `SQL_NTS` | `Ok(text)` | — | — |
| `read_wide_string` | `-5` | `Err(InvalidLength)` | — | — |
| `write_wide_output_string` | short buffer | `SQL_SUCCESS_WITH_INFO` | — | `BufferLength - 1` units + NUL; full count |
| `write_wide_output_string` | null destination | `SQL_SUCCESS` | — | full count |
| `write_wide_output_string` | negative buffer length | `SQL_ERROR` | — | — |

## Test plan

### `sdk/abi-tests/tests/connect.rs::driver_connect_w_through_the_dll`

Mirror `allocates_sets_env_attr_and_frees_through_the_dll` (same
`CONFIG_ENV_LOCK`, temporary `driver.properties`, mock sidecar, env/attr/DBC
allocation and cleanup). Add:

- `type DriverConnectWFn = unsafe extern "system" fn(SqlHandle, SqlHandle,
  *mut u16, i16, *mut u16, i16, *mut i16, u16) -> SqlReturn;`
- a helper that encodes a `&str` with `encode_utf16()` and appends a 0 `u16`.

Assertions, in this order (use one DBC and disconnect between successful
connects, or two DBCs):

1. UTF-16 `DSN=mock;` with `StringLength1 = SQL_NTS` -> `SQL_SUCCESS`, echo
   equals the input, `StringLength2Ptr == 9`.
2. `DSN=café;` -> `SQL_SUCCESS`, echo equals the input UTF-16, length 9.
3. Buffer `DSN=mock;JUNK\0` with an explicit length of 9 -> `SQL_SUCCESS`, echo
   exactly `DSN=mock;`, length 9.
4. 9-unit echo into a 5-`SQLWCHAR` buffer -> `SQL_SUCCESS_WITH_INFO`, `01004`,
   first 4 units `DSN=` and unit 5 NUL, `StringLength2Ptr == 9`.
5. Null output pointer, length pointer non-null -> `SQL_SUCCESS`, length 9.
6. `StringLength1 = -5` -> `SQL_ERROR` and diagnostic `HY090`.
7. `BufferLength = -1` and `BufferLength = SQL_NTS` (`-3`) -> `SQL_SUCCESS`,
   no text written (output buffer untouched), `StringLength2Ptr == 9`, and the
   connection stays open (the next call is `08002`; disconnect succeeds). The
   ANSI and wide entrypoints share the rule; the reference `HY090` is (DM).
8. Second call on the open DBC -> `SQL_ERROR` and diagnostic `08002`.
9. Empty UTF-16 string with `SQL_NTS` -> `SQL_ERROR` and diagnostic `08001`.
10. Null DBC, then a freed DBC, -> `SQL_INVALID_HANDLE`.
11. `BufferLength = 0` with a non-null output buffer -> `SQL_SUCCESS`, buffer
    untouched, length 9.

### `sdk/src/odbc/ffi/strings.rs` unit tests

Mirror the ANSI tests by name and shape:

- `wide_nts_reads_up_to_the_nul` (`nts_reads_up_to_the_nul`)
- `wide_explicit_length_is_honoured` (`explicit_length_is_honoured`)
- `wide_null_pointer_is_an_empty_string` (`null_pointer_is_an_empty_string`)
- `wide_explicit_lengths_above_i16_max_are_accepted`
  (`explicit_lengths_above_i16_max_are_accepted`)
- `wide_negative_length_other_than_nts_is_rejected`
  (`negative_length_other_than_nts_is_rejected`)
- `wide_output_buffer_is_truncated_with_info`
  (`output_buffer_is_truncated_with_info`; assert WCHAR units, not bytes)
- `wide_output_buffer_reports_full_length` (`output_buffer_reports_full_length`)
- `wide_null_output_buffer_is_tolerated` (`null_output_buffer_is_tolerated`)
- `wide_negative_output_buffer_length_is_an_error`
  (`negative_output_buffer_length_is_an_error`)
- new: `wide_non_ascii_round_trips`,
  `wide_length_is_counted_in_wchar_units_not_bytes` (a surrogate pair), and
  `wide_truncation_does_not_split_a_surrogate_pair` (a cut between a high and
  low surrogate backs off one unit and still returns `SQL_SUCCESS_WITH_INFO`).

### ANSI tests this spec mirrors

- `test-harness/tests/process_lifecycle.rs::process_lifecycle` ->
  `run_ok_path` in `test-harness/src/lib.rs` (lines 2522-2654): `SQL_NTS`-free
  literal input and echo, second connection, reconnect `08002`, truncation
  `01004`, non-ASCII round trip, empty string `08001`, `SQLConnect` empty DSN
  `IM002`.
- `sdk/abi-tests/tests/connect.rs::allocates_sets_env_attr_and_frees_through_the_dll`:
  the ANSI `SQLDriverConnect` call with `-3` (`SQL_NTS`), 128-byte output, and
  `SQL_SUCCESS`; a negative `BufferLength` (`-1` and `-3`) connects with no
  text written, sets `StringLength2Ptr`, and leaves the connection open.
- `test-harness/tests/connection_driver_connect_negative_buffer.rs`: the SDK
  harness pins the same negative-`BufferLength` rule for ANSI and wide.
- Replay scenarios in `tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs`:
  `connect_reconnect`, `connect_truncated_output`, and
  `connect_empty_connection_string` (the last stays `PENDING_REPLAY` for the
  captured `IM002` vs host `08001` deviation; the wide form inherits `08001`
  through the shared `connect()`).

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, and
  `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLDriverConnect` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set).
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `connect_empty_connection_string` remains pending; the wide entrypoint does
  not change its capture or host result.
- Assertions: direct `assert_eq!` in the ABI test for return code, SQLSTATE via
  `SQLGetDiagRec`, and exact `u16` output; unit tests assert the helper results
  directly. No `step_matches` changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `SQLDriverConnectW` next to
  `SQLDriverConnect`. `sdk/abi-tests/tests/export_table.rs` compares the actual
  DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol automatically.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 36 exports" -> "the 37 exports"; add
  a `SQLDriverConnectW` row (reference-derived, ABI
  `driver_connect_w_through_the_dll`) and note the no-capture status.
- `docs/handoff.md`: "Implemented surface: 36 exports" -> 37 with
  `SQLDriverConnectW`; change "All `SQL...W` entrypoints (Phase 5)" to the
  remaining wide entrypoints, since this is the first.
- `DEVELOPMENT.md`: "the 36 exports" -> 37; the harness paragraph's connect
  coverage gains the wide form; refresh the per-file function/test counts
  (`odbc/ffi/` and `strings` grow by the two helpers).
- `sdk/src/odbc/functions.rs`: no table change. `SQL_API_SQLDRIVERCONNECT` (id
  41) covers the ANSI and wide symbols; the W export is a new symbol, not a new
  id.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)`; update the comment "36 exported entrypoints plus
  the two DM functions" to say 37 exported symbols over 36 supported ids (the
  W symbol shares id 41, so the bitmap is unchanged).
- `docs/archive/roadmap.md`: update the Phase 5 ledger line and the "wide entrypoints
  remain" wording if the coder records this landing.

## Resolved decisions / deferred

Items 1, 2, and 4 below were confirmed by the architect on 2026-12-03 against
the reference; item 3 was revised on 2026-12-20. There is no open question for
this spec.

1. **Units: WCHAR counts.** `StringLength1`, `BufferLength`, and
   `StringLength2Ptr` are `SQLWCHAR` (16-bit word) counts. The function page
   says *BufferLength* is "in characters"; the Unicode Function Arguments page
   defines count-of-characters as "the number of WCHAR (16-bit words) for
   UNICODE functions", and `SQLDriverConnect` is in that page's ANSI/Unicode
   function list. The octet exception is for functions like `SQLGetInfoW` whose
   length can refer to nonstring data. This is not the `SQL_C_WCHAR`
   target-buffer byte convention in `docs/archive/deferred.md`; that decision is about C
   data buffers, not entrypoint length arguments.
2. **Null input: ANSI parity, no `HY009`.** A null `InConnectionString` is an
   empty string and returns `08001`. The `SQLDriverConnect` SQLSTATE table has
   no `HY009` row; do not invent one.
3. **Negative output `BufferLength`: no output buffer.** Any negative
   `BufferLength` (not only `SQL_NTS`) is treated as no output buffer: no text
   is written, `StringLength2Ptr` is still set when non-null, and the
   connection result (`SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`) is returned so the
   connection stays open. The ANSI and wide entrypoints share the rule; the
   reference's `HY090` is marked (DM). The shared `write_output_string`/
   `write_wide_output_string` helpers keep rejecting a negative length for
   their other callers; the connect entrypoints handle it themselves (architect
   decision, 2026-12-20).
4. **`SQL_NTS` stays.** The ANSI path accepts it and the W form must match.
   `SQL_NTS` is `-3` in `um/sql.h`; the HY090 row accepts it by excluding it.
   The function page has no Unicode section and no `SQL_NTS` prose; the unit
   rules come from the Unicode Function Arguments page.

Notes kept for parity:

- `BufferLength == 0` is `SQL_SUCCESS` with the full WCHAR count reported; the
  reference's truncation sentence ("greater than or equal to BufferLength")
  could be read as `01004`, but parity wins and the architect confirmed it.
- Truncation is pair-safe: never split a surrogate pair; back off one unit and
  still return `01004`.
- `08002` is a (DM) row but the host enforces it for ANSI and will for W; the
  capture also asserts it.
- `DriverCompletion`/`WindowHandle` stay ignored; the existing open deferred
  entry covers prompting and connection completion.
- `connect_empty_connection_string` remains `PENDING_REPLAY` (captured `IM002`
  vs host `08001`); the W form inherits `08001` through the shared `connect()`
  and does not change that entry.
