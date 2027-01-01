# SQLDriverConnect DriverCompletion modes and prompting (Phase 6, ADR 0005 phase 3b and ADR 0039)

Task: `6-setup-prompt-modes` (original matrix), fix task
`driver-connect-complete-credential-prompt` (ADR 0039), and merged task
`sql-browse-connect` (missing-UID prompt). Branch:
`fix/driver-connect-complete-credential-prompt` for the fix; the missing-UID
change lands on `feat/sql-browse-connect`.

Scope: `driver_connect` and `driver_connect_w` honor all four
`DriverCompletion` values, the null-`WindowHandle` rule, the shared setup
engine's `Mode::ConnectPrompt` dialog, `SQL_NO_DATA` on cancel, and the
completed `OutConnectionString`. ADR 0039 supersedes ADR 0005 decision 7 and
adds the COMPLETE/COMPLETE_REQUIRED missing-password prompt, the sidecar
`28000` retry-once, and the provider's additive `flags.editable_keys` field;
the remaining ADR 0005 decisions (including null-`WindowHandle` `IM008` and the
`OutConnectionString` rules) stand. Phase 3a (DSN resolution and the merged
string) is landed; this phase changes neither the resolver nor the existing
captures.

Normative sources, in order: the Microsoft ODBC reference (digest below) and
ADR 0039 (`docs/adr/0039-driver-connect-credential-prompt.md`) decisions 1-5,
consequences, and test matrix; ADR 0005 §5-§7 and §9 for the parts ADR 0039
does not supersede. Where this spec freezes a host detail the ADRs leave open,
this spec is the fixture.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17

`SQLConnect` shares the DSN resolution and has no `DriverCompletion`; its
phase-3a behavior is unchanged. The digest below is from the SQLDriverConnect
page.

## Reference digest

Verbatim from the SQLDriverConnect page above. Do not paraphrase.

### Arguments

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

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

### SQLSTATE

When **SQLDriverConnect** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with an *fHandleType* of SQL\_HANDLE\_DBC and an *hHandle* of *ConnectionHandle*. The following table lists the SQLSTATE values commonly returned by **SQLDriverConnect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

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
| IM003 | Specified driver could not be loaded | The driver listed in the data source specification in the system information or specified by the **DRIVER** keyword was not found or could not be loaded for some other reason. |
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

### Comments (connection string syntax)

A connection string has the following syntax:

*connection-string* ::= *empty-string*[;] | *attribute*[;] | *attribute*; *connection-string*

*empty-string* ::=*attribute* ::= *attribute-keyword*=*attribute-value* | DRIVER=[{]*attribute-value*[}]

*attribute-keyword* ::= DSN | UID | PWD | *driver-defined-attribute-keyword*

*attribute-value* ::= *character-string*

*driver-defined-attribute-keyword* ::= *identifier*

where *character-string* has zero or more characters; *identifier* has one or more characters; *attribute-keyword* is not case-sensitive; *attribute-value* may be case-sensitive; and the value of the **DSN** keyword does not consist solely of blanks.

Because of connection string and initialization file grammar, keywords and attribute values that contain the characters **[]{}(),;?\*=!@** not enclosed with braces should be avoided. The value of the **DSN** keyword cannot consist only of blanks and should not contain leading blanks. Because of the grammar of the system information, keywords and data source names cannot contain the backslash (\\) character.

Applications do not have to add braces around the attribute value after the **DRIVER** keyword unless the attribute contains a semicolon (;), in which case the braces are required. If the attribute value that the driver receives includes braces, the driver should not remove them but they should be part of the returned connection string.

A DSN or connection string value enclosed with braces ({}) containing any of the characters **[]{}(),;?\*=!@** is passed intact to the driver. However, when using these characters in a keyword, the Driver Manager returns an error when working with file DSNs but passes the connection string to the driver for regular connection strings. Avoid using embedded braces in a keyword value.

The connection string may include any number of driver-defined keywords. Because the **DRIVER** keyword does not use information from the system information, the driver must define enough keywords so that a driver can connect to a data source using only the information in the connection string. (For more information, see "Driver Guidelines," later in this section.) The driver defines which keywords are required to connect to the data source.

The following table describes the attribute values of the **DSN**, **FILEDSN**, **DRIVER**, **UID**, **PWD**, and **SAVEFILE** keywords.

| Keyword | Attribute value description |
| --- | --- |
| **DSN** | Name of a data source as returned by **SQLDataSources** or the data sources dialog box of **SQLDriverConnect**. |
| **FILEDSN** | Name of a .dsn file from which a connection string will be built for the data source. These data sources are called file data sources. |
| **DRIVER** | Description of the driver as returned by the **SQLDrivers** function. For example, Rdb or SQL Server. |
| **UID** | A user ID. |
| **PWD** | The password corresponding to the user ID, or an empty string if there is no password for the user ID (PWD=;). |
| **SAVEFILE** | The file name of a .dsn file in which the attribute values of keywords used in making the present, successful connection should be saved. |

For information about how an application chooses a data source or driver, see [Choosing a Data Source or Driver](../develop-app/choosing-a-data-source-or-driver).

If any keywords are repeated in the connection string, the driver uses the value associated with the first occurrence of the keyword. If the **DSN** and **DRIVER** keywords are included in the same connection string, the Driver Manager and the driver use whichever keyword appears first.

The **FILEDSN** and **DSN** keywords are mutually exclusive: whichever keyword appears first is used, and the one that appears second is ignored. The **FILEDSN** and **DRIVER** keywords, on the other hand, are not mutually exclusive. If any keyword appears in a connection string with **FILEDSN**, then the attribute value of the keyword in the connection string is used rather than the attribute value of the same keyword in the .dsn file.

If the **FILEDSN** keyword is used, the keywords specified in a .dsn file are used to create a connection string. (For more information, see "File Data Sources," later in this section.) The **UID** keyword is optional; a .dsn file may be created with only the **DRIVER** keyword. The **PWD** keyword is not stored in a .dsn file. The default directory for saving and loading a .dsn file will be a combination of the path specified by **CommonFileDir** in HKEY\_LOCAL\_MACHINE\SOFTWARE\Microsoft\ Windows\CurrentVersion and "ODBC\\DataSources". (If CommonFileDir were "C:\\Program Files\\Common Files", the default directory would be "C:\\Program Files\\Common Files\\ODBC\\Data Sources".)

Note

A .dsn file can be manipulated directly by calling the [SQLReadFileDSN](sqlreadfiledsn-function) and [SQLWriteFileDSN](sqlwritefiledsn-function) functions in the installer DLL.

If the **SAVEFILE** keyword is used, the attribute values of keywords used in making the present, successful connection will be saved as a .dsn file with the name of the attribute value of the **SAVEFILE** keyword. The **SAVEFILE** keyword must be used in conjunction with the **DRIVER** keyword, the **FILEDSN** keyword, or both, or the function returns SQL\_SUCCESS\_WITH\_INFO with SQLSTATE 01S09 (Invalid keyword). The **SAVEFILE** keyword must appear before the **DRIVER** keyword in the connection string, or the results will be undefined.

### Driver Guidelines (DriverCompletion paragraph)

Based on the value of *DriverCompletion*, the driver prompts the user for connection information, such as the user ID and password, and connects to the data source:

- SQL\_DRIVER\_PROMPT: The driver displays a dialog box, using the values from the connection string and system information (if any) as initial values. When the user exits the dialog box, the driver connects to the data source. It also constructs a connection string from the value of the **DSN** or **DRIVER** keyword in \**InConnectionString* and the information returned from the dialog box. It places this connection string in the \**OutConnectionString* buffer.
- SQL\_DRIVER\_COMPLETE or SQL\_DRIVER\_COMPLETE\_REQUIRED: If the connection string contains enough information, and that information is correct, the driver connects to the data source and copies \**InConnectionString* to \**OutConnectionString*. If any information is missing or incorrect, the driver takes the same actions as it does when *DriverCompletion* is SQL\_DRIVER\_PROMPT, except that if *DriverCompletion* is SQL\_DRIVER\_COMPLETE\_REQUIRED, the driver disables the controls for any information not required to connect to the data source.
- SQL\_DRIVER\_NOPROMPT: If the connection string contains enough information, the driver connects to the data source and copies \**InConnectionString* to \**OutConnectionString*. Otherwise, the driver returns SQL\_ERROR for **SQLDriverConnect**.

On successful connection to the data source, the driver also sets \**StringLength2Ptr* to the length of the output connection string that is available to return in \**OutConnectionString*.

If the user cancels a dialog box presented by the Driver Manager or the driver, **SQLDriverConnect** returns SQL\_NO\_DATA.

For information about how the Driver Manager and the driver interact during the connection process, see [SQLConnect Function](sqlconnect-function).

## Frozen matrix (architect decision)

These are the fixture. `driver_connect` and `driver_connect_w` are identical at
the boundary (the wide form is UTF-16LE with `SQLWCHAR`-unit counts). ADR 0039
supersedes ADR 0005 decision 7 and freezes decisions 1-5 below.

### DriverCompletion values

`SQL_DRIVER_NOPROMPT` = 0, `SQL_DRIVER_COMPLETE` = 1, `SQL_DRIVER_PROMPT` =
2, `SQL_DRIVER_COMPLETE_REQUIRED` = 3 (Windows SDK). Any other value is
`SQL_ERROR`/`HY110`, checked driver-side before anything else so a direct-FFI
caller gets it without the Driver Manager. The reference marks HY110 "(DM)";
the driver-side check is a host choice mirroring the DM.

### Mode matrix

| Mode | Dialog | Condition |
|---|---|---|
| `SQL_DRIVER_NOPROMPT` | never | existing missing schema-required values after DSN + explicit merge -> `SQL_ERROR`/`08001` naming them in schema order; no sidecar connect request. A supplied `UID` without `PWD` is forwarded and the sidecar's `28000` is returned without prompting when `PWD` is not schema-required; when `PWD` is schema-required the existing `08001` applies. |
| `SQL_DRIVER_COMPLETE` | when a prompt condition below holds | schema-required values missing (existing rule), OR the missing-password condition (decision 1), OR the missing-UID condition (task `sql-browse-connect`), OR a sidecar `connect` `28000` retry-once (decision 2). Otherwise connect without a dialog, including other sidecar failures. |
| `SQL_DRIVER_PROMPT` | always | unchanged: prefilled even when the string is complete; does not apply the `28000` retry-once. |
| `SQL_DRIVER_COMPLETE_REQUIRED` | same conditions as COMPLETE | same prompt and retry conditions as COMPLETE; the prompt is `required_only` and non-required controls stay disabled except `editable_keys`. |

- When the application string carries an explicit `DRIVER`, the DSN lookup is
  suppressed (`connect-dsn-resolution.md` §G): "DSN + explicit merge" in the
  table means the explicit application keywords only, with no DSN-entry values.
  The matrix itself is unchanged.
- "Required" means schema-required. With no setup schema configured there are
  no schema-required values, so COMPLETE and COMPLETE_REQUIRED never prompt
  from that rule (this preserves the shipped `driver.properties` behavior and
  the phase-3a captures). PROMPT always prompts, including with no schema, and
  then fails `IM008` if no schema can be loaded (see the prompt path). The
  missing-password, missing-UID, and `28000` retry rules also require a
  configured schema: the missing-password and `28000` retry rules need a
  declared `PWD` property, and the missing-UID rule needs a declared user
  property (keyed `UID`, ASCII case-insensitive). Without the schema or the
  required declared property, the existing `IM001` or sidecar `28000` is
  returned without prompting (no `IM008` on these paths).
- `NOPROMPT` with no schema keeps the existing behavior: an empty string is
  `08001`, and an absent DSN is the byte-exact raw echo.
- A null `WindowHandle` in any mode other than `NOPROMPT` is
  `SQL_ERROR`/`IM008`, unconditionally, even when the connection string is
  complete and even for the new prompt triggers. The reference's HY092 is the
  Driver Manager's own check; the direct-FFI driver uses `IM008` per ADR 0005
  §7. Both are recorded in "Conflicts / pending"; the HY092 capture deviation
  is in `docs/archive/deferred.md`.

### Missing-password prompt (ADR 0039 decision 1)

Applies only to `SQL_DRIVER_COMPLETE` and `SQL_DRIVER_COMPLETE_REQUIRED`. The
driver prompts when all three hold:

- **User ID supplied.** A non-blank value for the schema's user property (the
  property keyed `UID`, ASCII case-insensitive) or the `UID` keyword in the
  merged values.
- **Password missing or blank.** The schema property whose key is `PWD` (ASCII
  case-insensitive) is missing or blank, including an empty value and `PWD=;`.
- **No alternative authentication family.** The merged connection string the
  connect path forwards (resolved DSN + explicit, or explicit-only when an
  explicit `DRIVER` suppresses the DSN; not schema defaults) does not infer a
  credential family other than `Basic`, `UidOnly`, or `Anonymous` under the
  existing ADR 0009/0011 inference: integrated (`Trusted_Connection` /
  `Integrated Security`), certificate keys, OAuth2 keys, `ApiKey`/`ApiKeyName`,
  or `AccessToken`.

The merged values are the raw resolved DSN values + explicit application
keywords + schema defaults, not only schema-declared properties, so an
undeclared `UID` keyword is still seen. A schema without a `PWD` property does
not trigger the missing-password prompt. Other inference errors (a removed
credential key, a contradictory integrated selector, an invalid integrated
value, a certificate grammar error, an integrated+certificate conflict, a
sidecar-owned OAuth2 key, or any other non-`PWD`-without-`UID` inference
error) are not prompt triggers; the connect path reports its existing `IM001`
error. `PWD` without `UID` is the missing-UID condition below. Anonymous (no
`UID`/`PWD`) and non-password families never prompt from this rule.
`SQL_DRIVER_NOPROMPT` never prompts and `SQL_DRIVER_PROMPT` already prompts.

The prompt is the existing `Mode::ConnectPrompt` setup-engine dialog parented
to the caller's `HWND`, prefilled with the resolved DSN + explicit values +
schema defaults; the password is blank when missing or empty.

### Missing-UID prompt (task `sql-browse-connect`, closes `DEF-2026-12-22-sql-driver-connect-pwd-without-uid-non-prompt`)

Applies only to `SQL_DRIVER_COMPLETE` and `SQL_DRIVER_COMPLETE_REQUIRED`. The
driver prompts when all of these hold:

- A setup schema is configured and declares a user property (the property
  keyed `UID`, ASCII case-insensitive). Without a configured schema or
  without that declared user property, the existing `PWD`-without-`UID`
  inference error `IM001` is returned: no prompt, no `IM008`, and no `connect`
  request.
- The merged connection string the connect path forwards has `PWD` present
  and `UID` absent. "Forwarded" means the resolved DSN values + explicit
  application keywords, or explicit-only when an explicit `DRIVER` suppresses
  the DSN lookup; schema defaults are not part of this trigger decision.
  `PWD` is present even when its value is empty (`PWD=;`).
- `infer_family` reports the `PWD`-without-`UID` inference error (the
  `(uid_present = false, pwd_present = true)` Basic-family inference error).
  It does not trigger for the removed credential key, a sidecar-owned OAuth2
  key, a contradictory integrated selector, an invalid integrated value, a
  certificate grammar error, or an integrated+certificate conflict; those keep
  their existing non-prompt `IM001`.

Prompt behavior:

- Run `Mode::ConnectPrompt` parented to the caller's `HWND`, prefilled with
  the resolved DSN + explicit keywords + schema defaults, with the supplied
  `PWD` prefilled and masked (never logged or echoed raw in diagnostic/error
  text).
- `editable_keys = [schema_user_key, "PWD"]`, in that order, where
  `schema_user_key` is the declared schema property keyed `UID` (ASCII
  case-insensitive). This keeps the user ID and password editable under
  `required_only` and in the provider request.
- Cancel (provider or dialog) returns `SQL_NO_DATA` with no diagnostic,
  leaves the output buffer and `StringLength2Ptr` untouched, sends no
  `connect` request, and leaves the connection not open.
- After the user confirms, the completed prompted string is forwarded and
  echoed by the existing prompt path. If the user left the user property
  blank, that property is omitted from the completed string (like a blank
  `PWD`); the resulting `PWD`-without-`UID` string then reports the existing
  `IM001` inference error, with no second prompt and no `connect` request.
- A sidecar rejection after the prompt maps through the operation reply and
  must not prompt again. The `28000` retry-once does not run after the
  missing-UID prompt (a rejection, including `28000`, returns the sidecar
  error without a second dialog or provider invocation).
- `SQL_DRIVER_NOPROMPT` keeps the existing `IM001` inference error without
  prompting; `SQL_DRIVER_PROMPT` is unchanged (it already prompts in every
  case).

### Sidecar `28000` retry-once (ADR 0039 decision 2)

In `SQL_DRIVER_COMPLETE` and `SQL_DRIVER_COMPLETE_REQUIRED`, when the initial
connect attempt fails with SQLSTATE `28000` from the `connect` operation reply,
no prompt has been shown yet, the attempt is password-capable, and the
configured schema has a `PWD` property, the driver opens the prompt and retries
the connect once after the user confirms.

- **Trigger scope.** Only a `28000` from the `connect` operation reply (a
  credential rejection) triggers the retry; a `28000` from `auth_config` or an
  OAuth2 token acquisition does not. The attempt is password-capable when the
  host-inferred family is `Basic`, `UidOnly`, or `Anonymous` and the sidecar
  did not select a non-password family through `auth_config`. Without a
  configured schema or a `PWD` property, the driver returns the sidecar's
  `28000` without prompting (no `IM008` on the retry path).
- **Prefill.** Resolved DSN values + explicit application keywords + schema
  defaults, with `PWD` removed from the DSN and explicit maps (absent, not
  empty) and the schema's password property blank, so a wrong supplied or
  stored password is not shown or echoed into the dialog. The engine gains a
  `clear_keys` option (or equivalent) to remove a stored DSN password from the
  prefill.
- **Retry.** The retry forwards the completed prompted string under the same
  merge, quoting, and `OutConnectionString` rules as the pre-connect prompt.
  It forces a fresh sidecar connection binding (releasing the failed one) so
  `bind_connection` and `replay_pre_connect_attributes` run again and the
  autocommit mirror is replayed; the retry re-runs the full connect path,
  including `auth_config` when the sidecar advertises it. The sidecar accepts
  a second `connect` on a fresh connection.
- **Diagnostics.** Clear the failed attempt's diagnostic records before
  opening the retry prompt, so a cancel returns `SQL_NO_DATA` with no
  diagnostic and an untouched output buffer and length pointer; the connection
  is not open.
- **No second prompt.** A failure after the prompted attempt maps through the
  existing operation reply and must not re-open the dialog or re-invoke the
  provider. A `28000` on an initial connect that already followed a
  pre-connect prompt (the missing-password or missing-UID prompt, decision 1)
  does not prompt again.
- **Other modes.** `SQL_DRIVER_NOPROMPT` returns the sidecar's `28000` without
  prompting; `SQL_DRIVER_PROMPT` already prompted and does not prompt again.
- **Shared plumbing.** A shared helper (or new `ConnectPlan` variant) returns
  the resolved selection/password-capability and owns the retry prompt,
  `update_server_name`, and echo for both the ANSI and wide entrypoints.

### COMPLETE_REQUIRED editable controls (ADR 0039 decision 3)

In `SQL_DRIVER_COMPLETE_REQUIRED`, non-required unrelated controls stay
disabled, but the controls needed to connect stay editable. Add an additive,
defaulted `editable_keys: Vec<String>` (schema property keys that stay editable
under `required_only`, default empty) to the engine's `RunOptions` and
`DialogPlan` and to the provider request's `SetupFlags` (JSON array of strings,
`#[serde(default)]`; the schema version stays 1 and the contract id
`flex-odbc-setup/1` is unchanged). A provider ignores unknown flag fields and
an absent `editable_keys` defaults to empty; document this compatibility rule
in `docs/archive/setup-dialog-plan.md`.

- The missing-password prompt sets `editable_keys = ["PWD"]` (the user ID is
  already supplied).
- The missing-UID prompt sets `editable_keys = [schema_user_key, "PWD"]`,
  where `schema_user_key` is the declared schema property keyed `UID` (ASCII
  case-insensitive).
- The `28000` retry prompt sets `editable_keys = ["PWD", "UID"]` (the schema's
  user property key when declared; the user ID may be wrong).
- The dialog model enables a property when `!required_only ||
  property.required || editable_keys contains property.key`; every other
  non-required control stays disabled.
- `RunOptions::new` and `dialog_plan` initialize the field empty; the
  `provider_request`/`dialog_plan` signatures gain the parameter
  (`provider_request(mode, dsn, scope, hwnd, values, retry, required_only,
  editable_keys: &[String])`, `dialog_plan(mode, dsn, scope, values,
  required_only, editable_keys: &[String])`) and the struct-literal test
  callers (for example `test-harness/tests/setup_connection_tester.rs`) are
  updated.
- One shared password-property helper (key `PWD`, ASCII case-insensitive) is
  used by `plan_connect` and `DialogModel`.

### Prompt path

- Prompting runs the shared setup engine in `Mode::ConnectPrompt`. Engine
  identity: the `DRIVER` keyword, else the resolved DSN's `Driver=` value, per
  ADR 0005 §9; default `flex-odbc`. With an explicit `DRIVER` the DSN term is
  absent (`connect-dsn-resolution.md` §G), so identity is the explicit keyword.
  The engine is loaded lazily, only when a prompt is needed.
- The configured provider runs when present; otherwise the built-in Win32
  dialog runs, parented to the decimal `HWND`. The dialog shows a supplied
  `DSN` name read-only (the user cannot rename the source mid-connect) and
  omits the name row when the connection string supplies no `DSN`. The prompt
  has no DSN description field.
- Cancel (provider `action: "cancel"` or dialog cancel) returns `SQL_NO_DATA`
  with no diagnostic; the output buffer and `StringLength2Ptr` are untouched
  and the connection is not open.
- No setup schema configured and a prompt is required -> `IM008` (dialog
  failed), except the `28000` retry path with no schema or no `PWD` property,
  which returns the sidecar's `28000` without prompting. Schema I/O or parse
  errors, and provider crash/malformed response/timeout/contract error, are
  also `IM008`. Host validation still failing after the engine's one retry,
  and registry read errors, are `SQL_ERROR`/`08001`.
- A sidecar rejection after a successful prompt maps through the existing
  operation reply and must not re-open the dialog or re-invoke the provider.
- Prefill: resolved DSN values + explicit application keywords (winning) +
  schema defaults. With an explicit `DRIVER` the DSN lookup is suppressed
  (`connect-dsn-resolution.md` §G), so the DSN term is empty and only explicit
  keywords + schema defaults prefill. The `28000` retry prompt additionally
  clears `PWD` from the DSN and explicit maps (see above).

### OutConnectionString after a prompt (ADR 0039 decision 4)

- Start from the phase-3a merged keyword set: explicit application keywords
  keep input order and win; DSN-entry keywords fill gaps. With an explicit
  `DRIVER` there is no DSN merge (`connect-dsn-resolution.md` §G): start from
  the raw input's explicit keywords, and no DSN-entry value appears. Overlay
  every prompted/defaulted value, then append prompted keys not already present
  in schema document order.
- Render `key=value;` with the existing brace-quoting; `DSN` first and `DRIVER`
  next; reserved keys (`DSN`, `DRIVER`, `UID`, `PWD`) upper-cased; values
  case-sensitive.
- Include `PWD` only when supplied or entered; a blank password is omitted;
  include the user property only when supplied or entered, and a blank user
  property is omitted (including after the missing-UID prompt); omit secret
  keywords when `SAVEFILE` is present; never persist or log secrets. A failed
  connect writes no output string.
- Truncation is the existing `01004`/`SQL_SUCCESS_WITH_INFO` behavior; a null
  `OutConnectionString` returns the untruncated length and writes no text.
- The wide form mirrors ANSI in UTF-16LE with `SQLWCHAR`-unit counts and
  pair-safe truncation.

### No wire or sidecar change (ADR 0039 decision 5)

No proto message, field, capability bit, or `PROTOCOL_VERSION` change; no
sidecar authentication-protocol change; no shipped sidecar sample change. The
setup provider JSON's additive `flags.editable_keys` field is the only
provider-contract change, documented in `docs/archive/setup-dialog-plan.md`.

### Mock sidecar fail-once contract (fixture)

The mock sidecar gains a fail-once connect mode for the retry path:
`MOCK_SIDECAR_MODE=connect-fail-once` makes the first `connect` request handled
by that sidecar process return a failure `OperationResponse` with
`success = false`, preserving `connect.connection_id`, with SQLSTATE from
`MOCK_SIDECAR_SQLSTATE` (default `28000` when unset) and message from
`MOCK_SIDECAR_MESSAGE` (default `"mock connection failure"`). Every later
`connect` handled by that sidecar process follows the normal success path. The
count is per sidecar process lifetime, not per connection id. Existing
`MOCK_SIDECAR_MODE=fail` with `MOCK_SIDECAR_SQLSTATE=28000` still fails every
`connect` with that SQLSTATE.

## Captured scenarios

The SQL Server baseline goes through `odbc32.dll` and the installed SQL Server
driver. A driver-owned prompt cannot be captured (it would open the SQL Server
driver's dialog), so only these headlessly safe DM/driver observations are
added. All existing phase-3a captures stay byte-identical. ADR 0039 adds no
scenario to `tools/sqlserver-baseline/Scenarios/` and does not touch
`test-data/expected/`.

- `driver_connect_invalid_driver_completion` - `DriverCompletion = 4` is rejected by the Driver Manager with `HY110` before the driver sees the call.
- `driver_connect_noprompt_missing_required` - a DRIVER-only string under `NOPROMPT` never prompts; the installed driver answers `SQL_ERROR`/`08001` ("Neither DSN nor SERVER keyword supplied").

Fixture changes: `ScenarioContext.Connect` gains `driverCompletion` and
`windowHandle` parameters and `DriverOnlyConnectString()`; the completion mode
and a non-null window are recorded in the step args only when they differ from
the historical NOPROMPT/null defaults, so existing captures do not move.

## Expected outcomes (capture)

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `driver_connect_invalid_driver_completion` `SQLDriverConnect` | `SQL_ERROR` | `HY110` | `return`, `sql_state` |
| `driver_connect_noprompt_missing_required` `SQLDriverConnect` | `SQL_ERROR` | `08001` | `return`, `sql_state` |

Both assert diagnostic record 1 (`"first"`); message text stays unmatched.

## Host-conformance expectations

The captures cannot observe flex's driver-side matrix, the prompt, cancel, the
completed string, or the ADR 0039 credential rules. These are frozen as host
tests the coder adds in
`test-harness/tests/connection_driver_connect_prompt.rs`, using the mock
sidecar, the stub setup provider, and the `ScriptedDialog` seam from
`flex_odbc::setup::engine`. One line per test. The explicit-`DRIVER`
suppression tests are frozen in `connect-dsn-resolution.md` §H; the tests below
that seed a DSN without an explicit `DRIVER` are unchanged.

### Matrix and null HWND

- `driver_connect_noprompt_never_prompts` - NOPROMPT with a complete string connects and never invokes the provider or dialog.
- `driver_connect_noprompt_missing_required_08001_names_keys` - with a schema, missing required values after merge are `SQL_ERROR`/`08001`, the message names the keys in schema order, and no `connect` request is sent to the sidecar.
- `driver_connect_noprompt_unknown_dsn_forwards_unchanged` - an absent `DSN=` is forwarded byte for byte and does not synthesize `IM002` (phase-3a behavior; DM owns the capture).
- `driver_connect_complete_connects_when_no_required_missing` - COMPLETE with no schema-required values missing connects without a dialog, including with no schema configured.
- `driver_connect_complete_prompts_when_required_missing` - COMPLETE with a schema-required value missing runs the prompt.
- `driver_connect_complete_unknown_dsn_without_schema_connects` - an unknown DSN under COMPLETE with no schema has no required values and connects without a dialog.
- `driver_connect_complete_required_connects_when_no_required_missing` - COMPLETE_REQUIRED connects without a dialog when nothing required is missing.
- `driver_connect_complete_required_prompts_with_non_required_disabled` - COMPLETE_REQUIRED with a required value missing runs the prompt with a required-only flag in the dialog plan/model and the provider request; required fields stay enabled and prefilled, non-required controls are disabled.
- `driver_connect_prompt_always_prompts_even_when_complete` - PROMPT runs the dialog even with a complete string, prefilled from DSN + explicit keywords + schema defaults.
- `driver_connect_prompt_unknown_dsn_uses_driver_identity` - an unknown DSN under PROMPT still prompts, using the `DRIVER` keyword (or `flex-odbc` default) identity; the absent DSN supplies no values.
- `driver_connect_complete_null_window_im008` - COMPLETE with a null HWND is `SQL_ERROR`/`IM008`, even with a complete string.
- `driver_connect_complete_required_null_window_im008` - COMPLETE_REQUIRED with a null HWND is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_null_window_im008` - PROMPT with a null HWND is `SQL_ERROR`/`IM008` driver-side.
- `driver_connect_w_complete_null_window_im008` - the wide COMPLETE form applies the same unconditional IM008.
- `driver_connect_w_complete_required_null_window_im008` - the wide COMPLETE_REQUIRED form applies the same unconditional IM008.
- `driver_connect_w_prompt_null_window_im008` - the wide PROMPT form applies the same unconditional IM008.
- `driver_connect_invalid_completion_hy110` - a completion value outside 0..=3 is `SQL_ERROR`/`HY110` before any prompt, sidecar request, or output write.
- `driver_connect_w_invalid_completion_hy110` - the wide form applies the same driver-side HY110 check.

### Prompt path, cancel, and diagnostics

- `driver_connect_prompt_provider_configured_used` - a configured provider runs, receives the decimal HWND and the prefill, and its values complete the connection.
- `driver_connect_prompt_builtin_dialog_used_when_no_provider` - with no provider, the built-in dialog runs through the scripted seam.
- `driver_connect_prompt_provider_cancel_no_data` - provider `action: "cancel"` returns `SQL_NO_DATA`, posts no diagnostic, leaves the output buffer and `StringLength2Ptr` untouched, and leaves the connection unopened.
- `driver_connect_prompt_dialog_cancel_no_data` - dialog cancel has the same outcome.
- `driver_connect_w_prompt_cancel_no_data` - the wide form returns `SQL_NO_DATA` with the UTF-16LE output buffer and length pointer untouched.
- `driver_connect_prompt_without_schema_im008` - a required prompt with no configured schema is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_schema_io_error_im008` - an unreadable schema is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_schema_parse_error_im008` - an invalid schema is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_provider_crash_im008` - a nonzero exit is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_provider_malformed_im008` - malformed JSON is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_provider_timeout_im008` - a timeout is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_provider_contract_error_im008` - a wrong contract id is `SQL_ERROR`/`IM008`.
- `driver_connect_prompt_validation_retry_exhausted_08001` - host validation failing after the engine's one retry is `SQL_ERROR`/`08001`.
- `driver_connect_prompt_registry_read_error_08001` - a registry read error is `SQL_ERROR`/`08001`.
- `driver_connect_prompt_no_sidecar_spawn` - opening the prompt spawns no sidecar.
- `driver_connect_prompt_engine_loaded_lazily` - a NOPROMPT connect with no prompt never runs the dialog or the provider. (The schema is still read to enforce the schema-required `08001` rule above.)
- `driver_connect_sidecar_rejection_does_not_reprompt` - a sidecar rejection after a successful prompt maps through the operation reply and neither re-opens the dialog nor re-invokes the provider (invocation count stays 1).

### Completed OutConnectionString and wide form

- `driver_connect_prompt_completed_string_merge_order_and_quoting` - DSN first, DRIVER next, explicit keywords in input order, DSN fill-ins, prompted/defaulted values overlaid, prompted keys appended in schema document order, brace quoting and reserved-key upper-casing applied.
- `driver_connect_prompt_pwd_only_when_entered` - PWD appears only when supplied or entered and is never persisted.
- `driver_connect_prompt_does_not_persist` - a prompt writes no registry value.
- `driver_connect_prompt_truncation_01004` - a short buffer keeps `BufferLength - 1` characters plus a NUL, reports the untruncated count, and returns `SQL_SUCCESS_WITH_INFO`/`01004`.
- `driver_connect_prompt_null_output_length_only` - a null output buffer returns the untruncated length and writes no text.
- `driver_connect_prompt_w_mirrors_ansi` - the wide form produces the same string in UTF-16LE with `SQLWCHAR`-unit counts.
- `driver_connect_prompt_w_pair_safe_truncation` - wide truncation keeps whole units and does not split a surrogate pair.

### ADR 0039 credential prompting, retry-once, editable keys, and provider request

- `driver_connect_complete_dsn_uid_without_pwd_prompts` - COMPLETE with a DSN `UID` and no `PWD` prompts; a password entered in the prompt connects and appears in the echo.
- `driver_connect_complete_empty_pwd_prompts` - COMPLETE with `PWD=` empty prompts; the observed prefill has no/blank `PWD`, and the entered password connects and appears in the echo.
- `driver_connect_complete_prompt_password_entered_echo` - missing-password prompt with `Server=db;UID=user;` prefills `UID` and blanks `PWD`; the entered password connects and appears in `OutConnectionString`.
- `driver_connect_complete_prompt_cancel_no_data` - cancel of the missing-password prompt returns `SQL_NO_DATA` with no diagnostic and an untouched output buffer and length; no `connect` request is sent.
- `driver_connect_complete_28000_prompts_and_retries_once` - a sidecar `28000` on the initial `connect` in COMPLETE prompts and retries once; the retry succeeds, two `connect` requests are sent, and the entered password is in the echo.
- `driver_connect_complete_28000_retry_rejection_no_reprompt` - a rejection after the prompted retry returns the sidecar error without re-prompting (dialog/provider invocation count stays 1).
- `driver_connect_complete_28000_retry_cancel_no_data` - cancel of the retry prompt returns `SQL_NO_DATA` with no diagnostic, an untouched output buffer and length, and the connection not open.
- `driver_connect_complete_required_password_editable` - COMPLETE_REQUIRED keeps the password field editable and unrelated controls disabled; the `28000` retry also keeps the user property editable (`editable_keys` is `["PWD"]` for the missing-password prompt and `["PWD", "UID"]` for the retry).
- `driver_connect_noprompt_uid_without_pwd_28000_no_prompt` - NOPROMPT still returns `28000` without prompting.
- `driver_connect_prompt_unchanged` - PROMPT unchanged (always prompts, prefilled even when complete).
- `driver_connect_complete_anonymous_no_prompt` - an anonymous connection that connects does not prompt.
- `driver_connect_complete_integrated_oauth2_certificate_no_prompt` - integrated, OAuth2, and certificate connections do not prompt (missing-password rule and `28000` retry).
- `driver_connect_complete_28000_no_schema_or_no_pwd_property_returns_28000` - no schema or a schema without `PWD` returns `28000` without prompting.
- `driver_connect_complete_28000_retry_prefill_blanks_password` - the retry prefill has `PWD` absent/blank; a wrong supplied or stored password is not shown, forwarded, or echoed; a blank password is omitted from the completed string.
- `driver_connect_complete_28000_retry_replays_pre_connect_attributes` - a pre-connect `SQL_ATTR_AUTOCOMMIT=OFF` is replayed on the retry (fresh binding, `free_connect` and `set_attribute` requests, autocommit readback `OFF`).
- `driver_connect_complete_28000_retry_wide_mirrors_ansi` - the ANSI and wide COMPLETE retry forms both prompt once, connect, and produce the same completed string in their respective encodings.
- `driver_connect_complete_28000_retry_savefile_omits_secrets` - on the retry, `SAVEFILE` omits secret keywords such as `PWD` from the echo.
- `driver_connect_complete_28000_retry_does_not_persist` - the retry prompt writes no registry value.
- `driver_connect_complete_28000_retry_provider_request_editable_keys` - the provider request carries `flags.editable_keys` (`["PWD", "UID"]`), and `SetupFlags` defaults absent `editable_keys` to empty while ignoring unknown flag fields.
- `driver_connect_complete_28000_retry_auth_config_28000_no_prompt` - a `28000` from `auth_config` does not prompt or send a `connect` request.
- `driver_connect_complete_28000_retry_sidecar_selected_oauth2_no_prompt` - a sidecar-selected non-password OAuth2 family that fails `28000` does not prompt.
- `driver_connect_complete_28000_retry_anonymous_prompts` - an anonymous connection that fails `28000` prompts and retries once; the retry can enter `UID`/`PWD` and connects.
- `driver_connect_complete_28000_retry_second_28000_returns_error` - a second `28000` after the prompted retry returns the sidecar error without re-prompting and writes no output string.

### Missing-UID prompt (task `sql-browse-connect`)

All tests use the same mock/provider/ScriptedDialog fixture in
`test-harness/tests/connection_driver_connect_prompt.rs`; one line per test.

- `driver_connect_complete_pwd_without_uid_prompts` - COMPLETE with `PWD` present and `UID` absent prompts once, prefills the supplied password (masked) and schema defaults, and after the user enters a user ID connects once and echoes the completed string.
- `driver_connect_complete_required_pwd_without_uid_prompts` - COMPLETE_REQUIRED triggers the same missing-UID prompt with `required_only` and `editable_keys = [schema_user_key, "PWD"]`; the user ID stays editable.
- `driver_connect_complete_pwd_without_uid_cancel_no_data` - cancel of the missing-UID prompt returns `SQL_NO_DATA` with no diagnostic, untouched output buffer and length pointer, no `connect` request, and the connection not open.
- `driver_connect_complete_pwd_without_uid_blank_uid_im001` - leaving the user property blank omits it from the completed string and reports the existing `IM001` inference error with no second prompt and no `connect` request.
- `driver_connect_complete_removed_key_no_prompt_im001` - a removed credential key combined with the inference error stays non-prompt `IM001`.
- `driver_connect_complete_contradictory_selector_no_prompt_im001` - a contradictory integrated selector stays non-prompt `IM001`.
- `driver_connect_noprompt_pwd_without_uid_im001` - NOPROMPT with `PWD` present and `UID` absent returns `IM001` with no prompt and no `connect` request.
- `driver_connect_prompt_pwd_without_uid_prompts` - PROMPT is unchanged: it prompts once and completes, without applying the missing-UID trigger rule.
- `driver_connect_w_complete_pwd_without_uid_prompts` - the wide COMPLETE form runs the same missing-UID prompt and returns the completed string in UTF-16LE with `SQLWCHAR`-unit counts.
- `driver_connect_complete_pwd_without_uid_provider_request_editable_keys` - the provider request carries `flags.editable_keys` as `[schema_user_key, "PWD"]` using the declared schema property key spelling, with `flags.required_only` set for COMPLETE_REQUIRED; a schema with no declared user property does not prompt.
- `driver_connect_complete_pwd_without_uid_no_schema_or_user_property_im001` - COMPLETE with a configured provider seam but no setup schema, or with a schema that declares no user property keyed `UID`, returns `IM001` with no prompt, no `IM008`, and no `connect` request.
- `driver_connect_complete_dsn_pwd_without_uid_prompts` - a resolved DSN carrying `PWD` without `UID` triggers the missing-UID prompt.
- `driver_connect_complete_schema_default_pwd_without_uid_does_not_prompt` - a `PWD` present only in schema defaults does not trigger the prompt (the trigger uses the forwarded merged DSN + explicit string, not schema defaults).
- `driver_connect_complete_pwd_without_uid_28000_no_second_prompt` - a sidecar `28000` after the missing-UID prompt maps to the sidecar error without re-prompting and without running the `28000` retry-once (provider/dialog invocation count stays 1).

### Headless ABI tests

The ABI DLL is built without `test-seams`; these tests in
`sdk/abi-tests/tests/connect.rs` never trigger a prompt:

- `driver_connect_noprompt_uid_without_pwd_28000_no_prompt` - NOPROMPT with `UID` and no `PWD` against a `28000` sidecar returns `SQL_ERROR`/`28000` with no prompt.
- `driver_connect_complete_complete_string_connects_no_dialog` - COMPLETE with a complete string and no setup schema connects without a dialog.
- `driver_connect_complete_null_window_im008` - COMPLETE with a null HWND is `SQL_ERROR`/`IM008` unconditionally, even with a complete string.
- `driver_connect_complete_28000_no_schema_returns_28000` - COMPLETE with no setup schema and a `28000` connect failure returns `SQL_ERROR`/`28000` without prompting.
- `driver_connect_noprompt_pwd_without_uid_im001` - headless NOPROMPT with `PWD` present and `UID` absent returns `SQL_ERROR`/`IM001` without prompting or sending a `connect` request.
- `driver_connect_complete_pwd_without_uid_no_schema_or_user_property_im001` - headless COMPLETE with no setup schema and `PWD` without `UID` returns `SQL_ERROR`/`IM001` without prompting or `IM008`; the host test above also covers a configured schema with no declared user property.

## Replay plan

- `DriverApi` methods needed: none new. `driver_connect` and `connect` already
  exist in `test-harness/src/function_baseline_replay.rs`; the completion and
  window arguments are not part of the replay ABI and the new scenarios never
  replay.
- Replay test location and scenario filter:
  `test-harness/tests/function_baseline_replay.rs` replays every
  `replay == "flex" && portability == "portable"` scenario. Run
  `cargo test -q -p flex-odbc-test-harness --test function_baseline_replay -- --test-threads=1`
  and the catalog/coverage unit tests with
  `cargo test -q -p flex-odbc-test-harness --lib function_baseline -- --test-threads=1`.
- `PENDING_REPLAY` entries this spec adds or removes: none. ADR 0039 adds no
  SQL Server scenario to `tools/sqlserver-baseline/Scenarios/`, does not touch
  `test-data/expected/`, and adds no `REQUIRED_SCENARIOS` entry. No new
  flex/portable scenario is introduced, so
  `replayable_scenarios_are_the_expected_set` does not change.
- Per-scenario outcome:
  - `driver_connect_invalid_driver_completion` - `flex`/`dm`: DM-produced
    HY110; reference-only, never replayed. The driver-side HY110 is a host
    test.
  - `driver_connect_noprompt_missing_required` - `capture-only`/`server`: the
    SQL Server driver's own `08001` is server-specific; never replayed. Flex's
    schema-required `08001` is a host test.
  - All ADR 0039 host scenarios in
    `test-harness/tests/connection_driver_connect_prompt.rs`, the missing-UID
    scenarios above in that file, and all 6 ADR 0039/missing-UID ABI scenarios
    in `sdk/abi-tests/tests/connect.rs` are host or ABI conformance tests: not
    golden scenarios, not `PENDING_REPLAY` entries, and never replayed. They
    cover a driver-owned prompt, the mock sidecar's fail-once mode, and
    headless no-schema paths that the SQL Server baseline cannot capture. The
    existing phase-6 host tests likewise remain host-only.
- Assertions: `step_matches` with the captured `return` and `sql_state`
  (diagnostic "first"). The full capture produced only insertions; the
  existing phase-3a captures did not move.

## Conflicts / pending

- **Reference vs capture, resolved as a deviation:** the reference's HY092 row
  says the Driver Manager returns HY092 for `SQL_DRIVER_PROMPT` with a null
  `WindowHandle`. The installed 64-bit Windows Driver Manager returns
  `SQL_ERROR`/`HY024` ("[Microsoft][ODBC Driver Manager] Invalid argument
  value"), reproducing with both a complete and a DRIVER-only string. HY092 is
  a Driver Manager check that never reaches the driver, and the reference
  governs, so the capture is not an expectation. The
  `driver_connect_prompt_null_window` scenario is dropped and the deviation is
  recorded in `docs/archive/deferred.md` (observed DM HY024 vs reference HY092; needed:
  none — scenario dropped). The driver-side rule is unchanged: a null
  `WindowHandle` in any non-NOPROMPT mode is `SQL_ERROR`/`IM008` per ADR 0005
  §7, a host test (`driver_connect_prompt_null_window_im008` and its
  COMPLETE/wide siblings).
- **DM vs driver:** the reference marks HY092 (PROMPT + null HWND) and HY110
  (invalid completion) "(DM)". The direct-FFI flex driver checks both itself
  (IM008 and HY110) because the ABI tests and the harness call the DLL
  directly. That IM008 rule is unconditional for every non-NOPROMPT mode, even
  a COMPLETE call whose string is complete (ADR 0005 §7), so flex is stricter
  than the DM/SQL Server path above. The driver-side expectations are host
  tests, not replay.
- **PWD without UID non-prompt deviation (resolved):** the reference's
  COMPLETE/COMPLETE_REQUIRED rule says missing or incorrect information prompts
  the user. ADR 0039 decision 1 originally kept the ADR 0009 `PWD`-without-`UID`
  inference error (`IM001`) as a non-prompt trigger;
  `DEF-2026-12-22-sql-driver-connect-pwd-without-uid-non-prompt` recorded the
  gap. Task `sql-browse-connect` resolves it: COMPLETE and COMPLETE_REQUIRED
  prompt for `PWD` present without `UID` under the conditions above (with a
  configured schema), while every other inference error stays non-prompt
  `IM001`. The deferred item is closed in `docs/archive/deferred/open.md` and marked
  resolved in `docs/archive/deferred/archive/2026-12.md` with task
  `sql-browse-connect`. The `28000` retry-once still does not run after the
  missing-UID prompt or for any other inference error because no connect
  attempt is made.
- **Coverage gap:** the baseline cannot capture a driver-owned prompt, cancel,
  a completed `OutConnectionString`, the missing-UID prompt, or the
  credential-rejection retry; those are host-conformance and headless ABI
  assertions. This is a coverage gap, not a reference/capture conflict.
- Phase 3a's `driver_connect_registered_dsn_truncated_output` stays in the
  golden replay set; this spec adds no `PENDING_REPLAY` entry.
- The explicit-`DRIVER`/DSN suppression and its reference tension are recorded
  and resolved in `connect-dsn-resolution.md` (§G and "Conflicts / pending").
  This spec's DriverCompletion matrix, captures, and replay set are unchanged.
