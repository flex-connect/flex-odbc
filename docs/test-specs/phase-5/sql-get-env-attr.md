# SQLGetEnvAttr (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetenvattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetenvattr-function?view=sql-server-ver17
  (the attribute list and defaults the getter page points to)
- Both pages fetched 2026-12-08 for this digest.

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

The `SQL_ATTR_ODBC_VERSION` and `SQL_ATTR_OUTPUT_NTS` rows are verbatim
(2026-12-08); the pooling rows are abbreviated because the driver does not
implement them.

| *Attribute* | *ValuePtr*contents |
| --- | --- |
| SQL\_ATTR\_ODBC\_VERSION (ODBC 3.0) | A 32-bit integer that determines whether certain functionality exhibits ODBC *2.x* behavior or ODBC *3.x* behavior. The following values are used to set the value of this attribute: SQL\_OV\_ODBC3\_80 = The Driver Manager and driver exhibit the following ODBC 3.8 behavior: - The driver returns and expects ODBC *3.x* codes for date, time, and timestamp.- The driver returns ODBC *3.x* SQLSTATE codes when **SQLError**, **SQLGetDiagField**, or **SQLGetDiagRec** is called.- The *CatalogName* argument in a call to **SQLTables** accepts a search pattern.- The Driver Manager supports C data type extensibility. For more information about C data type extensibility, see [C Data Types in ODBC](../develop-app/c-data-types-in-odbc). For more information, see [What's New in ODBC 3.8](../what-s-new-in-odbc-3-8). SQL\_OV\_ODBC3 = The Driver Manager and driver exhibit the following ODBC *3.x* behavior: - The driver returns and expects ODBC *3.x* codes for date, time, and timestamp.- The driver returns ODBC *3.x* SQLSTATE codes when **SQLError**, **SQLGetDiagField**, or **SQLGetDiagRec** is called.- The *CatalogName* argument in a call to **SQLTables** accepts a search pattern.- The Driver Manager does not support C data type extensibility. SQL\_OV\_ODBC2 = The Driver Manager and driver exhibit the following ODBC *2.x* behavior. This is especially useful for an ODBC *2.x* application working with an ODBC *3.x* driver. - The driver returns and expects ODBC *2.x* codes for date, time, and timestamp.- The driver returns ODBC *2.x* SQLSTATE codes when **SQLError**, **SQLGetDiagField**, or **SQLGetDiagRec** is called.- The *CatalogName* argument in a call to **SQLTables** does not accept a search pattern.- The Driver Manager does not support C data type extensibility. An application must set this environment attribute before it calls any function that has an SQLHENV argument, or the call will return SQLSTATE HY010 (Function sequence error). It is driver-specific whether additional behavior exists for these environmental flags. - For more information, see [Declaring the Application's ODBC Version](../develop-app/declaring-the-application-s-odbc-version) and [Behavioral Changes](../develop-app/behavioral-changes). |
| SQL\_ATTR\_OUTPUT\_NTS (ODBC 3.0) | A 32-bit integer that determines how the driver returns string data. If SQL_TRUE, the driver returns string data null-terminated. If SQL_FALSE, the driver does not return string data null-terminated. This attribute defaults to SQL_TRUE. A call to **SQLSetEnvAttr** to set it to SQL_TRUE returns SQL_SUCCESS. A call to **SQLSetEnvAttr** to set it to SQL_FALSE returns SQL_ERROR and SQLSTATE HYC00 (Optional feature not implemented). |
| SQL\_ATTR\_CONNECTION\_POOLING (ODBC 3.8) | A 32-bit SQLUINTEGER value that enables or disables connection pooling at the environment level. ... SQL_ATTR_CONNECTION_POOLING is implemented inside the Driver Manager. A driver does not need to implement SQL_ATTR_CONNECTION_POOLING. |
| SQL\_ATTR\_CP\_MATCH (ODBC 3.0) | A 32-bit SQLUINTEGER value that determines how a connection is chosen from a connection pool. ... |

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

## Scope

Host-local: `SQLGetEnvAttr` reads the environment's stored attribute state and
sends no sidecar frame, like `SQLGetStmtAttr`. The value it returns for
`SQL_ATTR_ODBC_VERSION` is the `Env.odbc_version` field in
`sdk/src/odbc/handles/env.rs`, set by `SQLSetEnvAttr` in
`sdk/src/odbc/ffi/env.rs`. No proto/wire request, mock-sidecar change, or sample
change applies, and no SQL Server capture can assert a host-defined value.

There is no wide form. Environment attributes are integer-valued, so the
reference's `SQLGetEnvAttrW` mention is boilerplate; `SQLGetEnvAttr` takes only
handles and numerics, and the reference's wide-entrypoint list does not include
it.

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
  the getter reports the reference's `HYC00` (valid attribute, not supported).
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
- `get_env_attr_valid_unsupported_attribute_is_hyc00` - `SQL_ATTR_CP_MATCH` (202, ODBC 3.0) is a valid environment attribute the driver does not support: `SQL_ERROR`/`HYC00`.
- `get_env_attr_unknown_attribute_is_hy092` - an undeclared id, a connection-attribute id, and the ODBC 3.8 `SQL_ATTR_CONNECTION_POOLING` (201) are `SQL_ERROR`/`HY092`.
- `get_env_attr_invalid_handle` - a null handle, a freed (stale) environment token, and a DBC token passed as the environment handle are all `SQL_INVALID_HANDLE`.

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
| `get_env_attr_valid_unsupported_attribute_is_hyc00` | CP-match id 202 | `SQL_ERROR` | `HYC00` | not asserted |
| `get_env_attr_unknown_attribute_is_hy092` | 12345 / connection-attr id / pooling id 201 | `SQL_ERROR` | `HY092` | not asserted |
| `get_env_attr_invalid_handle` | null / stale / DBC handle | `SQL_INVALID_HANDLE` | — | not asserted |

Every scenario is `none` / `portable`: host-local, no `ScenarioDefinition` and
no capture. The output buffer is not asserted on error because the reference
does not define its contents. `SQLSetEnvAttr` still forwards its successful
version set to the sidecar; the getter never does.

## Replay plan
- `DriverApi` methods needed: none. No `tools/sqlserver-baseline` scenario or
  function baseline is added, and `REQUIRED_SCENARIOS` is unchanged; the
  behavior is host-defined.
- Replay test location and scenario filter: a new
  `test-harness/tests/environment_attributes.rs` (SDK conformance, direct FFI)
  covers all twelve scenarios, using the harness FFI the way
  `connection_attributes.rs` and `statement_attributes.rs` do. The same states
  run through the real DLL and C ABI in `sdk/abi-tests/tests/exports.rs`
  (extend `allocates_sets_env_attr_and_frees_through_the_dll` or add an
  `environment_attributes_through_the_dll` test). No `--replay` scenario filter
  changes.
- Export/ABI bookkeeping for the coder: add `SQLGetEnvAttr` to
  `sdk/abi-tests/exported-symbols.txt`, `scripts/test.ps1`, and the roadmap
  ground-truth export count; `sdk/src/odbc/ffi/env.rs` exports the function
  under `guard_with_handle`, and unit tests there pin the policy.
- `PENDING_REPLAY` entries this spec adds or removes: none. The golden
  `flex`/`portable` set is unchanged, and no entry is pending.
- Assertions: plain Rust `assert_eq!` on the return code and
  `expect_sqlstate(SQL_HANDLE_ENV, env, "HY092"` / `"HYC00"`, ...)`, not
  `step_matches`. Read `SQL_ATTR_ODBC_VERSION` and `SQL_ATTR_OUTPUT_NTS` into a
  32-bit `SQLINTEGER`/`SQLUINTEGER`, with `BufferLength` set to its size and
  `StringLengthPtr` exercised as both null and non-null.
- Scenario outcomes: all twelve are `replay: none` / `portability: portable`
  (host-local, no `ScenarioDefinition`); none is replayed by `--replay` and
  none is pending. The invalid-handle scenario is a direct-FFI conformance
  assertion, not a DM-screened capture. Unit tests in
  `sdk/src/odbc/info.rs` and `sdk/src/odbc/ffi/env.rs` follow the same
  expectations, including the `SQL_OV_ODBC3_80` rejection.

## Conflicts / pending
- No reference/capture conflict: no capture exists for a host-defined value.
- The getter page assigns the always-`SQL_TRUE` `SQL_ATTR_OUTPUT_NTS` result to
  the Driver Manager. The host also serves direct-FFI callers, so it returns the
  documented `SQL_TRUE`; this stores no state and does not widen the setter.
- Pre-existing setter gap, outside this task and left unchanged: the landed
  `SQLSetEnvAttr` accepts only `SQL_ATTR_ODBC_VERSION`, so setting
  `SQL_ATTR_OUTPUT_NTS` to `SQL_TRUE` returns `HY092`, while the
  `SQLSetEnvAttr` reference says `SQL_SUCCESS` (and `SQL_FALSE` is `HYC00`).
  The getter reports the attribute's documented default; the setter asymmetry
  is flagged for the architect, not resolved here.
- The `docs/deferred.md` `SQLSetEnvAttr` unknown-attribute deviation (captured
  `HY011` vs host `HY092`) is Driver-Manager behavior and is unchanged; no
  scenario here replays it.
- `HY010` (not yet set) is `(DM)` and is not produced; the host defaults to
  `SQL_OV_ODBC3`.
