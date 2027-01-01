# FFI connection orchestration placement (`7-ffi-orchestration-placement`)

## Scope

A pure placement refactor. The connection/connect-prompt orchestration currently
in `sdk/src/odbc/ffi/connection.rs` (`connect`, `connect_precheck`,
`connect_forwarded`, `plan_connect`, `run_prompt`, and their small helpers) moves
into a `sdk/src/odbc/` domain module, leaving the four C-ABI entrypoints as thin
adapters. This spec freezes the orchestration's observable behavior so the move
cannot drift.

## Non-goals

- No behavior, wire, proto, SQLSTATE, or diagnostic-message change.
- No SQL Server capture. No scenario under `tools/sqlserver-baseline/` is added
  or changed, and `test-data/expected/` and the baseline JSON files are
  untouched. Every invariant here is decided by the ODBC reference or by host
  behavior that is not driver-defined.
- No new export and no `sdk/abi-tests/exported-symbols.txt` change.
- No prompting, DSN, or setup-engine change.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17

## Reference digest

Verbatim from the two pages above.

### SQLDriverConnect arguments

*ConnectionHandle* [Input] Connection handle.

*WindowHandle* [Input] Window handle. The application can pass the handle of the parent window, if applicable, or a null pointer if either the window handle is not applicable or **SQLDriverConnect** will not present any dialog boxes.

*InConnectionString* [Input] A full connection string (see the syntax in "Comments"), a partial connection string, or an empty string.

*StringLength1* [Input] Length of \**InConnectionString*, in characters if the string is Unicode, or bytes if string is ANSI or DBCS.

*OutConnectionString* [Output] Pointer to a buffer for the completed connection string. Upon successful connection to the target data source, this buffer contains the completed connection string. Applications should allocate at least 1,024 characters for this buffer.

If *OutConnectionString* is NULL, *StringLength2Ptr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *OutConnectionString*.

*BufferLength* [Input] Length of the \**OutConnectionString* buffer, in characters.

*StringLength2Ptr* [Output] Pointer to a buffer in which to return the total number of characters (excluding the null-termination character) available to return in \**OutConnectionString*. If the number of characters available to return is greater than or equal to *BufferLength*, the completed connection string in \**OutConnectionString* is truncated to *BufferLength* minus the length of a null-termination character.

*DriverCompletion* [Input] Flag that indicates whether the Driver Manager or driver must prompt for more connection information:

SQL\_DRIVER\_PROMPT, SQL\_DRIVER\_COMPLETE, SQL\_DRIVER\_COMPLETE\_REQUIRED, or SQL\_DRIVER\_NOPROMPT.

(For additional information, see "Comments.")

### SQLDriverConnect Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

### SQLDriverConnect SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \**OutConnectionString* was not large enough to return the entire connection string, so the connection string was truncated. The length of the untruncated connection string is returned in \**StringLength2Ptr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S00 | Invalid connection string attribute | An invalid attribute keyword was specified in the connection string (*InConnectionString*), but the driver was able to connect to the data source anyway. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the specified value pointed to by the *ValuePtr* argument in **SQLSetConnectAttr** and substituted a similar value. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S08 | Error saving file DSN | The string in *\*InConnectionString* contained a **FILEDSN** keyword, but the .dsn file was not saved. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S09 | Invalid keyword | (DM) The string in *\*InConnectionString* contained a **SAVEFILE** keyword but not a **DRIVER** or a **FILEDSN** keyword. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
| 08002 | Connection name in use | (DM) The specified *ConnectionHandle* had already been used to establish a connection with a data source, and the connection was still open. |
| 08004 | Server rejected the connection | The data source rejected the establishment of the connection for implementation-defined reasons. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was attempting to connect failed before the **SQLDriverConnect** function completed processing. |
| 28000 | Invalid authorization specification | Either the user identifier or the authorization string, or both, as specified in the connection string (*InConnectionString*), violated restrictions defined by the data source. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*szMessageText* buffer describes the error and its cause. |
| HY000 | General error: Invalid file dsn | (DM) The string in \**InConnectionString* contained a FILEDSN keyword, but the name of the .dsn file was not found. |
| HY000 | General error: Unable to create file buffer | (DM) The string in \**InConnectionString* contained a FILEDSN keyword, but the .dsn file was unreadable. |
| HY001 | Memory allocation error | The Driver Manager was unable to allocate memory required to support execution or completion of the **SQLDriverConnect** function. The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The function was called, and before it completed execution, the [SQLCancelHandle function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLDriverConnect** function was called again on the *ConnectionHandle*. Or, the **SQLDriverConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) Another asynchronously executing function (not **SQLDriverConnect**) was called for the *ConnectionHandle* and was still executing when the **SQLDriverConnect** function was called. |
| HY013 | Memory management error | The **SQLDriverConnect** function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *StringLength1* was less than 0 and was not equal to SQL\_NTS. (DM) The value specified for argument *BufferLength* was less than 0. |
| HY092 | Invalid attribute/option identifier | (DM) The *DriverCompletion* argument was SQL\_DRIVER\_PROMPT, and the *WindowHandle* argument was a null pointer. |
| HY110 | Invalid driver completion | (DM) The value specified for the argument *DriverCompletion* was not equal to SQL\_DRIVER\_PROMPT, SQL\_DRIVER\_COMPLETE, SQL\_DRIVER\_COMPLETE\_REQUIRED, or SQL\_DRIVER\_NOPROMPT. (DM) Connection pooling was enabled, and the value specified for the argument *DriverCompletion* was not equal to SQL\_DRIVER\_NOPROMPT. |
| HYC00 | Optional feature not implemented | The driver does not support the version of ODBC behavior that the application requested. |
| HYT00 | Timeout expired | The login timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_LOGIN\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the specified data source name does not support the function. |
| IM002 | Data source not found and no default driver specified | (DM) The data source name specified in the connection string (*InConnectionString*) was not found in the system information, and there was no default driver specification. (DM) ODBC data source and default driver information could not be found in the system information. |
| IM003 | Specified driver could not be loaded | (DM) The driver listed in the data source specification in the system information or specified by the **DRIVER** keyword was not found or could not be loaded for some other reason. |
| IM004 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_ENV failed | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with an *fHandleType* of SQL\_HANDLE\_ENV and the driver returned an error. |
| IM005 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_DBC failed. | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with an *fHandleType* of SQL\_HANDLE\_DBC and the driver returned an error. |
| IM006 | Driver's **SQLSetConnectAttr** failed | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLSetConnectAttr** function and the driver returned an error. |
| IM007 | No data source or driver specified; dialog prohibited | No data source name or driver was specified in the connection string, and *DriverCompletion* was SQL\_DRIVER\_NOPROMPT. |
| IM008 | Dialog failed | The driver attempted to display its login dialog box and failed.*WindowHandle* was a null pointer, and *DriverCompletion* was not SQL\_DRIVER\_NO\_PROMPT. |
| IM009 | Unable to load translation DLL | The driver was unable to load the translation DLL that was specified for the data source or for the connection. |
| IM010 | Data source name too long | (DM) The attribute value for the DSN keyword was longer than SQL\_MAX\_DSN\_LENGTH characters. |
| IM011 | Driver name too long | (DM) The attribute value for the **DRIVER** keyword was longer than 255 characters. |
| IM012 | DRIVER keyword syntax error | (DM) The keyword-value pair for the **DRIVER** keyword contained a syntax error. (DM) The string in *\*InConnectionString* contained a **FILEDSN** keyword, but the .dsn file did not contain a **DRIVER** keyword or a **DSN** keyword. |
| IM014 | The specified DSN contains an architecture mismatch between the Driver and Application | (DM) 32-bit application uses a DSN connecting to a 64-bit driver; or vice versa. |
| IM015 | Driver's SQLDriverConnect on SQL\_HANDLE\_DBC\_INFO\_HANDLE failed | If a driver returns SQL\_ERROR, the Driver Manager will return SQL\_ERROR to the application and the connection will fail. For more information about SQL\_HANDLE\_DBC\_INFO\_TOKEN, see [Developing Connection-Pool Awareness in an ODBC Driver](../develop-driver/developing-connection-pool-awareness-in-an-odbc-driver). |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |
| S1118 | Driver does not support asynchronous notification | When the driver does not support asynchronous notification, you cannot set SQL\_ATTR\_ASYNC\_DBC\_EVENT or SQL\_ATTR\_ASYNC\_DBC\_RETCODE\_PTR. |

### SQLConnect arguments

*ConnectionHandle* [Input] Connection handle.

*ServerName* [Input] Data source name. The data might be located on the same computer as the program, or on another computer somewhere on a network. For information about how an application chooses a data source, see [Choosing a Data Source or Driver](../develop-app/choosing-a-data-source-or-driver).

*NameLength1* [Input] Length of \**ServerName* in characters.

*UserName* [Input] User identifier.

*NameLength2* [Input] Length of \**UserName* in characters.

*Authentication* [Input] Authentication string (typically the password).

*NameLength3* [Input] Length of \**Authentication* in characters.

### SQLConnect Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

### SQLConnect SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the specified value of the *ValuePtr* argument in **SQLSetConnectAttr** and substituted a similar value. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
| 08002 | Connection name in use | (DM) The specified *ConnectionHandle* had already been used to establish a connection with a data source, and the connection was still open or the user was browsing for a connection. |
| 08004 | Server rejected the connection | The data source rejected the establishment of the connection for implementation-defined reasons. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was trying to connect failed before the function completed processing. |
| 28000 | Invalid authorization specification | The value specified for the argument *UserName* or the value specified for the argument *Authentication* violated restrictions defined by the data source. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-defined SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | (DM) The Driver Manager was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The **SQLConnect** function was called, and before it completed execution, [SQLCancelHandle Function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLConnect** function was called again on the *ConnectionHandle*. Or, the **SQLConnect** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function (not this one) was called for the *ConnectionHandle* and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *NameLength1*, *NameLength2*, or *NameLength3* was less than 0 but not equal to SQL\_NTS. (DM) The value specified for argument *NameLength1* exceeded the maximum length for a data source name. |
| HYT00 | Timeout expired | The query timeout period expired before the connection to the data source completed. The timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_LOGIN\_TIMEOUT. |
| HY114 | Driver does not support connection level asynchronous function execution | (DM) The application enabled the asynchronous operation on the connection handle before making the connection. However, the driver does not support asynchronous operations on the connection handle. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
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

### Applicable reference rules

- A null `WindowHandle` is allowed when `SQLDriverConnect` will not present a
  dialog (`SQL_DRIVER_NOPROMPT`). A non-NOPROMPT mode with a null window is the
  `IM008` row; the same page's `HY092` row names only `SQL_DRIVER_PROMPT`. The
  host applies `IM008` to every non-NOPROMPT mode (ADR 0005 §7; recorded as a
  resolved reference tension in `docs/archive/deferred.md`, 2026-12-06).
- An invalid `DriverCompletion` is `HY110`; the page marks it (DM), so the host
  must enforce it for direct-FFI callers.
- When the user cancels a driver dialog, `SQLDriverConnect` returns
  `SQL_NO_DATA`.
- `NOPROMPT` with insufficient information is `SQL_ERROR`; `COMPLETE` and
  `COMPLETE_REQUIRED` prompt only when information is missing, and
  `COMPLETE_REQUIRED` disables controls for non-required information; `PROMPT`
  always displays the dialog.
- If the connection string contains the **DRIVER** keyword, the driver cannot
  retrieve information about the data source from the system information. If it
  contains **DSN**, the driver retrieves that data source and uses the
  information to augment the connection string; application values win over the
  system-information values.
- On success the driver sets `StringLength2Ptr` to the untruncated output
  length; a short buffer truncates (`01004`).
- An empty connection string is a valid input for `SQLDriverConnect`; when no
  data source can be established the driver reports `08001`.
- `SQLConnect` with an empty/absent `ServerName` is `IM002` (the host rule) and
  a reconnect on an already-open handle is `08002`.

## Scenarios

One line per invariant. The pre-refactor tree is the characterization oracle for
placement: none of these may change. New rows are marked **(new)** and live in
`test-harness/tests/connection_driver_connect_prompt.rs`.

| # | Invariant | Pinned by |
| --- | --- | --- |
| 1 | Config failure (`IM002` missing / `IM001` unusable) is reported on the DBC before DSN resolution, the empty-string check, and any request; argument errors (`HY090`) precede it; repeats are idempotent; the four entrypoints and both widths agree | unit: `connect_config_failed_dbc_returns_im002`, `connect_config_failed_dbc_returns_im001`, `connectw_config_failed_dbc_returns_im002`, `driver_connect_config_failed_dbc_returns_im002`, `driver_connectw_config_failed_dbc_returns_im001`, `config_failure_precedes_dsn_resolution`, `driver_connect_argument_error_precedes_config_failure`, `connect_empty_server_on_config_failed_dbc_returns_stored_state`, `driver_connect_empty_string_on_config_failed_dbc_is_im002`, `repeated_connect_on_config_failed_dbc_is_idempotent`, `config_failed_dbc_has_no_record_before_connect`; ABI: `config_missing_file_surfaces_im002_on_connect`, `config_invalid_property_surfaces_im001_on_connect`, `config_grammar_failures_surface_im001_on_connect`, `config_unsupported_protocol_surfaces_im001_on_connect`, `config_stale_keys_are_ignored_on_connect`, `config_missing_file_surfaces_im002_through_wide_diag`, `config_invalid_property_surfaces_im001_through_wide_diag`, `config_failure_precedes_empty_connection_string`, `config_failed_handles_free_without_a_sidecar` |
| 2 | Empty connection string on `SQLDriverConnect`/`SQLDriverConnectW` is `08001` naming the empty string, with no request and an untouched output buffer | `run_ok_path` (shared lifecycle used by `grpc_fixture`, `process_lifecycle`, `grpc_conformance`); **(new)** `driver_connect_noprompt_empty_string_is_08001_empty_connection`, `driver_connect_w_noprompt_empty_string_is_08001_empty_connection` |
| 3 | Reconnect while open is `08002` and sends no request, on `SQLDriverConnect` and `SQLConnect` | `run_ok_path`; ABI `driver_connect_w_through_the_dll`, `connect_w_through_the_dll`; **(new)** `driver_connect_reconnect_while_open_is_08002` |
| 4 | A missing environment in `connect_precheck`/`connect_forwarded` is `08001` | Reference-only defensive branch. Unreachable through public entrypoints because an ENV with a live DBC cannot be freed (`HY010`), so no test can pin it; the coder must preserve it verbatim. |
| 5 | A known `DSN` on `SQLDriverConnect`/`SQLDriverConnectW` resolves against ODBC.INI, merges stored values, forwards the completed string, and echoes it (`DSN`, `DRIVER`, application values, stored values) | **(new)** `driver_connect_noprompt_resolves_a_known_dsn_and_echoes_the_completed_string`, `driver_connect_w_noprompt_resolves_a_known_dsn_and_echoes_the_completed_string`; `driver_connect_noprompt_unknown_dsn_forwards_unchanged`; `connect_resolution_unchanged_by_driver_suppression`, `connect_w_resolution_unchanged_by_driver_suppression`; unit `resolve_merges_the_registry_entry_and_completes_the_string`, `resolve_prefers_explicit_values_and_the_first_occurrence` |
| 6 | An explicit `DRIVER` (any position, case-insensitive, blank included) suppresses the DSN lookup entirely: raw forward and echo, no DSN prefill, no DSN-only required value | `driver_connect_noprompt_explicit_driver_forwards_raw_and_echoes_raw`, `driver_connect_w_explicit_driver_suppresses_lookup`, `driver_connect_prompt_explicit_driver_prefill_omits_dsn_values`, `driver_connect_prompt_explicit_driver_completed_string_omits_dsn_values`, `driver_connect_complete_explicit_driver_echoes_raw_when_complete`, `driver_connect_complete_explicit_driver_prompts_when_dsn_only_required_missing`, `driver_connect_noprompt_explicit_driver_dsn_only_required_08001`; unit `resolve_skips_registry_when_driver_is_explicit`, `resolve_blank_driver_still_suppresses_lookup`, `resolve_detects_driver_case_insensitively`, `resolve_driver_position_does_not_matter` |
| 7 | `NOPROMPT` with a schema-required value missing is `08001` naming the keys in document order, with no bridge request | `driver_connect_noprompt_missing_required_08001_names_keys`, `driver_connect_noprompt_explicit_driver_dsn_only_required_08001` |
| 8 | `COMPLETE` and `COMPLETE_REQUIRED` connect without prompting when nothing required is missing, and prompt when it is; `COMPLETE_REQUIRED` disables non-required controls | `driver_connect_complete_connects_when_no_required_missing`, `driver_connect_complete_prompts_when_required_missing`, `driver_connect_complete_required_connects_when_no_required_missing`, `driver_connect_complete_required_prompts_with_non_required_disabled`, `driver_connect_complete_unknown_dsn_without_schema_connects`; **(new)** `driver_connect_complete_empty_string_prompts_instead_of_08001` (the plan runs before the empty-string check) |
| 9 | `PROMPT` always prompts, even with a complete string, and the completed string is forwarded | `driver_connect_prompt_always_prompts_even_when_complete`, `driver_connect_prompt_terminal_connect_still_spawns_and_connects`, `driver_connect_prompt_unknown_dsn_uses_driver_identity`, `driver_connect_prompt_builtin_dialog_used_when_no_provider`, `driver_connect_prompt_provider_configured_used` |
| 10 | A prompt cancel is `SQL_NO_DATA` with no diagnostic, no output write, and no request, ANSI and wide | `driver_connect_prompt_dialog_cancel_no_data`, `driver_connect_prompt_provider_cancel_no_data`, `driver_connect_w_prompt_cancel_no_data` |
| 11 | An invalid `DriverCompletion` is `HY110` with no request, ANSI and wide | `driver_connect_invalid_completion_hy110`, `driver_connect_w_invalid_completion_hy110` |
| 12 | A null `WindowHandle` in any non-NOPROMPT mode is `IM008` with no output write; `NOPROMPT` accepts null | `driver_connect_complete_null_window_im008`, `driver_connect_complete_required_null_window_im008`, `driver_connect_prompt_null_window_im008`, `driver_connect_w_complete_null_window_im008`, `driver_connect_w_complete_required_null_window_im008`, `driver_connect_w_prompt_null_window_im008` (via `assert_null_window_im008`); `driver_connect_noprompt_never_prompts` |
| 13 | Echo and truncation: a null output pointer still writes only `StringLength2Ptr`; a short buffer truncates pair-safely with `01004`; a warning connect still echoes, ANSI and wide | `driver_connect_prompt_truncation_01004`, `driver_connect_prompt_w_pair_safe_truncation`, `driver_connect_prompt_null_output_length_only`, `driver_connect_prompt_w_mirrors_ansi`, `driver_connect_warning_success_still_writes_echo`; `run_ok_path` (truncation, non-ASCII echo) |
| 14 | ANSI/wide parity for the shared orchestration: same DSN merge, empty-string, reconnect, completion, null-window, and truncation behavior | wide rows in 2, 3, 5, 10, 11, 12, 13; ABI `driver_connect_w_through_the_dll`, `connect_w_through_the_dll`; unit `connectw_config_failed_dbc_returns_im002`, `driver_connectw_config_failed_dbc_returns_im001` |
| 15 | The setup-engine seam used by the prompt is unchanged: engine loaded lazily, no sidecar spawn for a prompt, no persistence, retry/validation and provider/registry errors map to `IM008`/`08001`, completed-string merge order and quoting, `PWD` only when entered, a sidecar rejection does not re-prompt | `driver_connect_prompt_engine_loaded_lazily`, `driver_connect_prompt_no_sidecar_spawn`, `driver_connect_prompt_does_not_persist`, `driver_connect_prompt_validation_retry_exhausted_08001`, `driver_connect_prompt_registry_read_error_08001`, `driver_connect_prompt_without_schema_im008`, `driver_connect_prompt_schema_io_error_im008`, `driver_connect_prompt_schema_parse_error_im008`, `driver_connect_prompt_provider_crash_im008`, `driver_connect_prompt_provider_malformed_im008`, `driver_connect_prompt_provider_timeout_im008`, `driver_connect_prompt_provider_contract_error_im008`, `driver_connect_prompt_completed_string_merge_order_and_quoting`, `driver_connect_prompt_pwd_only_when_entered`, `driver_connect_sidecar_rejection_does_not_reprompt`; `setup_engine` `connect_prompt_returns_explicit_secret_and_never_writes`, `provider_request_carries_dsn_scope_and_hwnd_end_to_end`; `setup_connection_tester` `a_successful_test_spawns_connects_and_reaps_one_sidecar`, `a_connect_failure_maps_the_sqlstate_and_still_reaps`, `a_discovery_or_spawn_failure_is_an_inline_failure` |
| 16 | `SQLConnect`/`SQLConnectW` build the `DSN`/`UID`/`PWD` string and share the same precheck/resolve path: empty server is `IM002`, known DSN merges, config failure wins | `run_ok_path` (empty DSN `IM002`); `connect_resolution_unchanged_by_driver_suppression`, `connect_w_resolution_unchanged_by_driver_suppression`; unit `connect_config_failed_dbc_returns_im002`, `connectw_config_failed_dbc_returns_im002`, `connect_empty_server_on_config_failed_dbc_returns_stored_state` |

## Expected outcomes

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| config-failed DBC, any connect entrypoint | `SQL_ERROR` | `IM002`/`IM001` | state and no request |
| `SQLDriverConnect`/`W`, empty input, no schema | `SQL_ERROR` | `08001` | state, message names empty string, no request |
| reconnect on open DBC (`SQLDriverConnect` or `SQLConnect`) | `SQL_ERROR` | `08002` | state, no additional request |
| missing environment (defensive) | `SQL_ERROR` | `08001` | not publicly reachable |
| known DSN, NOPROMPT | `SQL_SUCCESS` | n/a | completed string forwarded and echoed |
| explicit `DRIVER`, NOPROMPT | `SQL_SUCCESS` | n/a | raw string forwarded and echoed, no DSN values |
| missing required value, NOPROMPT | `SQL_ERROR` | `08001` | message names required keys, no request |
| `COMPLETE`/`COMPLETE_REQUIRED`, required missing | `SQL_SUCCESS` | n/a | exactly one prompt, completed string forwarded |
| `PROMPT`, complete input | `SQL_SUCCESS` | n/a | exactly one prompt |
| prompt cancelled | `SQL_NO_DATA` | none | no diagnostic, output untouched, no request |
| invalid completion | `SQL_ERROR` | `HY110` | output untouched, no request |
| non-NOPROMPT, null window | `SQL_ERROR` | `IM008` | output untouched, no request |
| truncating echo | `SQL_SUCCESS_WITH_INFO` | `01004` | untruncated length, pair-safe |

## Replay plan

- `DriverApi` methods needed: none added. This is not a SQL Server baseline and
  adds no scenario under `tools/sqlserver-baseline/Scenarios/`.
- Replay test location and scenario filter: the characterization suite is
  `test-harness/tests/connection_driver_connect_prompt.rs`, run with
  `cargo test -q -p flex-odbc-test-harness --test connection_driver_connect_prompt -- --test-threads=1`.
  The adjacent tiers named above run as:
  `--test setup_engine`, `--test setup_connection_tester`, and
  `cargo test -q -p flex-odbc --lib -- --test-threads=1 ffi::connection::tests`.
  The shared lifecycle rows are covered by `--test grpc_fixture`,
  `--test process_lifecycle`, and `--test grpc_conformance`.
- `PENDING_REPLAY` entries this spec adds or removes: none. No baseline JSON
  changes, so no classification moves.
- Assertions: every new test drives only `SQLDriverConnect`,
  `SQLDriverConnectW`, `SQLConnect`, or `SQLConnectW` and asserts return codes,
  the `SQLGetDiagRec` SQLSTATE/message, the echoed buffer, and the mock's
  request report. None names a private helper, so all survive the move.
- Every row above is green on the pre-refactor tree; the new six tests were run
  locally with the filters in this plan (61 passed, 0 failed).

## Conflicts / pending

- None. No capture contradicts the reference; no `docs/archive/deferred.md` entry is
  added by this task. The only reference tension (PROMPT + null window: `HY092`
  row versus `IM008` row) is already resolved in favour of the driver-side
  `IM008` rule (ADR 0005 §7; `docs/archive/deferred.md`, 2026-12-06).
- Row 4 (missing environment) remains a defensive branch with no public
  entrypoint reach; it is carried by code review during the move, not by a test.
