# SQLGetFunctions (Phase 4)

## Reference

- [SQLGetFunctions function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetfunctions-function?view=sql-server-ver17)
  — syntax, arguments, return codes, diagnostics, the two all-functions array
  formats, the `SQL_FUNC_EXISTS` macro, and the list of valid `FunctionId`
  values per conformance level.
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — the `SQL_API_*`
  defines, `SQL_API_ALL_FUNCTIONS` (0), `SQL_API_ODBC3_ALL_FUNCTIONS` (999),
  `SQL_API_ODBC3_ALL_FUNCTIONS_SIZE` (250), `SQL_TRUE`/`SQL_FALSE`, and the
  `SQL_FUNC_EXISTS` bit layout.

ANSI `SQLGetFunctions` only. There is no separate wide payload: the function
takes numerics and writes numeric arrays, so `SQLGetFunctionsW` does not exist
and the Driver Manager maps ANSI/Unicode callers as needed.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Syntax

```c
SQLRETURN SQLGetFunctions(
     SQLHDBC           ConnectionHandle,
     SQLUSMALLINT      FunctionId,
     SQLUSMALLINT *    SupportedPtr);
```

### Arguments

*ConnectionHandle* [Input] Connection handle.

*FunctionId* [Input] A **#define** value that identifies the ODBC function of
interest; **SQL_API_ODBC3_ALL_FUNCTIONS orSQL_API_ALL_FUNCTIONS**.
**SQL_API_ODBC3_ALL_FUNCTIONS** is used by an ODBC 3*.x* application to
determine support of ODBC 3*.x* and earlier functions. **SQL_API_ALL_FUNCTIONS**
is used by an ODBC 2*.x* application to determine support of ODBC 2*.x* and
earlier functions.

For a list of **#define** values that identify ODBC functions, see the tables
in "Comments."

*SupportedPtr* [Output] If *FunctionId* identifies a single ODBC function,
*SupportedPtr* points to a single SQLUSMALLINT value that is SQL_TRUE if the
specified function is supported by the driver, and SQL_FALSE if it is not
supported.

If *FunctionId* is SQL_API_ODBC3_ALL_FUNCTIONS, *SupportedPtr* points to a
SQLSMALLINT array with a number of elements equal to
SQL_API_ODBC3_ALL_FUNCTIONS_SIZE. This array is treated by the Driver Manager
as a 4,000-bit bitmap that can be used to determine whether an ODBC 3*.x* or
earlier function is supported. The SQL_FUNC_EXISTS macro is called to determine
function support. (See "Comments.") An ODBC 3*.x* application can call
**SQLGetFunctions** with SQL_API_ODBC3_ALL_FUNCTIONS against either an ODBC
3*.x* or ODBC 2*.x* driver.

If *FunctionId* is SQL_API_ALL_FUNCTIONS, *SupportedPtr* points to an
SQLUSMALLINT array of 100 elements. The array is indexed by **#define** values
used by *FunctionId* to identify each ODBC function; some elements of the array
are unused and reserved for future use. An element is SQL_TRUE if it identifies
an ODBC 2*.x* or earlier function supported by the driver. It is SQL_FALSE if it
identifies an ODBC function not supported by the driver or does not identify an
ODBC function.

The arrays returned in **SupportedPtr* use zero-based indexing.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE

When **SQLGetFunctions** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_DBC and a *Handle* of *ConnectionHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLGetFunctions** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) **SQLGetFunctions** was called before **SQLConnect**, **SQLBrowseConnect**, or **SQLDriverConnect**. (DM) **SQLBrowseConnect** was called for the *ConnectionHandle* and returned SQL_NEED_DATA. This function was called before **SQLBrowseConnect** returned SQL_SUCCESS_WITH_INFO or SQL_SUCCESS. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *ConnectionHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY095 | Function type out of range | (DM) An invalid *FunctionId* value was specified. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |

### Comments (applicable rules)

**SQLGetFunctions** always returns that **SQLGetFunctions**,
**SQLDataSources**, and **SQLDrivers** are supported. It does this because these
functions are implemented in the Driver Manager. The Driver Manager will map an
ANSI function to the corresponding Unicode function if the Unicode function
exists and will map a Unicode function to the corresponding ANSI function if the
ANSI function exists.

The following is a list of valid values for *FunctionId* for functions
introduced in ODBC 3.8 or later:

| FunctionId Value |
| --- |
| SQL_API_SQLCANCELHANDLE [2] |

[2] **SQLCancelHandle** will be returned as supported only if the driver
supports both **SQLCancel** and **SQLCancelHandle**. If **SQLCancel** is
supported but **SQLCancelHandle** is not, the application can still call
**SQLCancelHandle** on a statement handle, because it will be mapped to
**SQLCancel**.

### SQL_FUNC_EXISTS macro

The SQL_FUNC_EXISTS(*SupportedPtr*, *FunctionID*) macro is used to determine
support of ODBC 3*.x* or earlier functions after **SQLGetFunctions** has been
called with a *FunctionId* argument of SQL_API_ODBC3_ALL_FUNCTIONS. The
application calls SQL_FUNC_EXISTS with the *SupportedPtr* argument set to the
*SupportedPtr* passed in *SQLGetFunctions*, and with the *FunctionID* argument
set to the **#define** for the function. SQL_FUNC_EXISTS returns SQL_TRUE if the
function is supported, and SQL_FALSE otherwise.

## Scope of this slice

`SQLGetFunctions` is no longer purely host-local: it consumes the sidecar's
existing `HelloResponse.unimplemented_functions` advertisement (field 13)
through the environment's capability state, so a sidecar-backed function the
sidecar declares unimplemented is reported `SQL_FALSE`. There is still no wire
change and `SQLGetFunctions` sends no request of its own; the advertisement
rides the handshake that already exists. Host-local functions remain
host-owned and stay `SQL_TRUE` even if the sidecar lists them. The capture is
the SQL Server driver seen through the Windows Driver Manager; its values are
driver-specific and are recorded for reference only. The host's table is pinned
by a host-only conformance test (`test-harness/tests/connection_get_functions.rs`),
and the mock sidecar drives the new override tests through
`MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS` (and `MOCK_SIDECAR_TYPE_INFO=0` for the
`SQLGetTypeInfo` gate).

## Reference-derived rules

- **Individual FunctionId.** `SupportedPtr` points to one `SQLUSMALLINT`:
  `SQL_TRUE` (1) if the driver supports the function, `SQL_FALSE` (0)
  otherwise.
- **`SQL_API_ODBC3_ALL_FUNCTIONS` (999).** `SupportedPtr` points to an array of
  `SQL_API_ODBC3_ALL_FUNCTIONS_SIZE` (250) `SQLSMALLINT`/`SQLUSMALLINT`
  elements — a 4,000-bit bitmap. `SQL_FUNC_EXISTS(pfExists, uwAPI)` reads word
  `uwAPI >> 4` and bit `uwAPI & 0x000F`:
  `((*(((UWORD *)pfExists) + ((uwAPI) >> 4)) & (1 << ((uwAPI) & 0x000F))) ?
  SQL_TRUE : SQL_FALSE)`. An ODBC 3.x application calls this selector against
  either a 3.x or a 2.x driver.
- **`SQL_API_ALL_FUNCTIONS` (0).** `SupportedPtr` points to a 100-element
  `SQLUSMALLINT` array indexed directly by `FunctionId`. It describes ODBC 2.x
  and earlier functions only; the high-range ODBC 3.x IDs (1001+) cannot be
  represented in the 100 elements. Unused/reserved elements are
  `SQL_FALSE`.
- **Zero-based indexing.** Both arrays are zero-based.
- **Driver Manager functions are always supported.** `SQLGetFunctions` always
  reports `SQLGetFunctions`, `SQLDataSources`, and `SQLDrivers` as supported,
  because the Driver Manager implements them. The DM also maps an ANSI function
  to its Unicode counterpart (and back) when the counterpart exists.
- **Driver vs Driver Manager.** The Driver Manager implements
  `SQLGetFunctions`; when a driver also exports it, the DM calls the driver's
  function. Direct-FFI callers (the harness and ABI tests) call the driver
  directly, so the host must implement the same contract itself.
- **Array values and `SQL_FALSE`.** For the individual selector and the
  ODBC 2.x array, `SQL_FALSE` is the answer for a defined function the driver
  does not support. `HY095` is reserved for an invalid `FunctionId` value (DM),
  not for a defined-but-unsupported function.
- **`SQLCancelHandle` (1550).** A valid ODBC 3.8 `FunctionId`. The reference
  rule is per-driver: report it supported only when the driver supports both
  `SQLCancel` and `SQLCancelHandle`. SQL Server supports `SQLCancel` but not
  `SQLCancelHandle`, so its capture reports `SQL_FALSE` (reference-only). The
  host exports both, so its own answer is `SQL_SUCCESS`/`SQL_TRUE`, pinned by
  the host-only test.
- **Diagnostics.** The reference lists `HY095` (DM: invalid `FunctionId`),
  `HY010` (DM: called before `SQLConnect`/`SQLBrowseConnect`/
  `SQLDriverConnect`, or mid-browse / with streamed-parameter data pending),
  `HY117`, `HYT01`, `08S01`, `HY001`, `HY013`, `HY000`, and `01000`.
  `SQL_INVALID_HANDLE` is the null/bogus-handle return.
- **Return codes.** `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.

## Sidecar-unimplemented override

A sidecar advertises the functions it does not implement in
`HelloResponse.unimplemented_functions` (field 13, already on the wire). The
host consumes that advertisement through the environment's capability state:
`SidecarCapabilities.unimplemented` is a `FunctionBitmap` built at handshake
(`FunctionBitmap::from_names`), `FunctionBitmap::contains` is the id predicate,
and `Environment::unimplemented_functions()` is the existing names accessor.
`SQLGetFunctions` sends no new request; the override is computed host-side from
the handshake state.

**Rule.** Report `SQL_FALSE` for a defined function id only when it is BOTH
(a) in the host's sidecar-backed set below and (b) listed in the sidecar's
`unimplemented_functions`. Host-local functions stay `SQL_TRUE` even if the
sidecar lists them: intersect only sidecar-backed ids; do not report
`SQL_FALSE` for host-local functions the DLL implements.

**Sidecar-backed set** (ids verified against `sdk/src/odbc/functions.rs` and
the `CallAttribution::Sidecar` classifier in
`test-harness/src/function_baseline_replay.rs`):

| Function | Id | Gate |
|---|---|---|
| `SQLPrepare` | 19 | always sidecar-backed |
| `SQLColumns` | 40 | always sidecar-backed |
| `SQLSpecialColumns` | 52 | always sidecar-backed |
| `SQLStatistics` | 53 | always sidecar-backed |
| `SQLTables` | 54 | always sidecar-backed |
| `SQLColumnPrivileges` | 56 | always sidecar-backed |
| `SQLDescribeParam` | 58 | always sidecar-backed |
| `SQLForeignKeys` | 60 | always sidecar-backed |
| `SQLPrimaryKeys` | 65 | always sidecar-backed |
| `SQLProcedureColumns` | 66 | always sidecar-backed |
| `SQLProcedures` | 67 | always sidecar-backed |
| `SQLSetPos` | 68 | always sidecar-backed |
| `SQLTablePrivileges` | 70 | always sidecar-backed |
| `SQLGetConnectAttr` | 1007 | always sidecar-backed |
| `SQLGetStmtAttr` | 1014 | always sidecar-backed |
| `SQLSetConnectAttr` | 1016 | always sidecar-backed |
| `SQLSetStmtAttr` | 1020 | always sidecar-backed |
| `SQLGetTypeInfo` | 47 | only when the sidecar advertises `supports_type_info`; otherwise the host-local fallback implements it and it stays `SQL_TRUE` |

**Host-local / host-pre-round-trip functions stay `SQL_TRUE` even if listed:**
`SQLGetFunctions`, `SQLDataSources`, `SQLDrivers`, `SQLFetch`, `SQLFetchScroll`,
`SQLExtendedFetch`, `SQLGetData`, `SQLExecDirect`, `SQLExecute`, `SQLGetInfo`,
`SQLCancel`, `SQLCancelHandle`, `SQLAllocHandle`, `SQLFreeHandle`,
`SQLSetEnvAttr`, `SQLGetEnvAttr`, `SQLGetDiagRec`, `SQLGetDiagField`,
`SQLBindCol`, `SQLBindParameter`, `SQLNumResultCols`, `SQLDescribeCol`,
`SQLColAttribute`, `SQLRowCount`, `SQLNumParams`, `SQLNativeSql`, `SQLEndTran`,
`SQLGetCursorName`, `SQLSetCursorName`, `SQLCloseCursor`, `SQLFreeStmt`, and the
descriptor functions. `SQLGetInfo` is `HostPreRoundTrip` (host-local for most
InfoTypes) and is not declarable; it stays `SQL_TRUE`.

**Selectors.** The override applies to all three selectors:

- the individual `FunctionId` query;
- the `SQL_API_ODBC3_ALL_FUNCTIONS` (999) 250-word bitmap (clear the bit for an
  overridden id);
- the `SQL_API_ALL_FUNCTIONS` (0) 100-element array (for ids below 100; ids at
  or above 100 are absent by construction, so the attribute pass-through ids
  1007/1014/1016/1020 never appear there).

**No-op cases.** An empty list, a host-only or idle-closed environment (no
sidecar), or an unknown/undefined name in the list changes nothing. Bare names
are matched case-insensitively (`SQLColumns`, `sqlcolumns`), and an uppercase
`SQL_API_` prefix is accepted (`SQL_API_SQLCOLUMNS`); the prefix check is
case-sensitive, so `sql_api_sqlcolumns` does not map (existing
`FunctionBitmap::from_names` behavior).

## Scenarios

All scenarios live in
`tools/sqlserver-baseline/Scenarios/FunctionsScenarios.cs` (`Scenarios.Functions`)
and are appended to `Catalog.All` after `Scenarios.Execute`.

- `get_functions_supported` — connected DBC, individual `SQL_API_SQLFETCH`
  (13); the SQL Server driver reports `SQL_TRUE`.
- `get_functions_unsupported` — connected DBC, individual
  `SQL_API_SQLCANCELHANDLE` (1550). The SQL Server driver does not advertise it
  (it is absent from the captured ODBC3 bitmap), so the DM accepts the id and
  reports `SQL_FALSE`; the value is reference-only. The host exports both
  `SQLCancel` and `SQLCancelHandle`, so the reference requires `SQL_TRUE`; the
  host-only test pins that. `SQL_API_SQLPRIVATEDRIVERS` (79) is screened by the
  Windows DM as `HY095` (see Conflicts), so 1550 is the DM-accepted defined id
  SQL Server reports unsupported.
- `get_functions_invalid_id` — connected DBC, individual `FunctionId` 9999
  (not 0/999); the DM returns `SQL_ERROR`/`HY095`.
- `get_functions_odbc3_all` — connected DBC, `SQL_API_ODBC3_ALL_FUNCTIONS`
  (999); records the supported symbols from the 250-word bitmap.
- `get_functions_all` — connected DBC, `SQL_API_ALL_FUNCTIONS` (0); records
  the supported symbols from the 100-element ODBC 2.x array.
- `get_functions_before_connect` — allocated but not connected DBC; the DM
  returns `SQL_ERROR`/`HY010`.
- `get_functions_after_disconnect` — connect, disconnect, then call; the
  connection is back in the allocated state, so the DM returns
  `SQL_ERROR`/`HY010`.
- `get_functions_null_handle` — `SQLGetFunctions(NULL, ...)`; the DM returns
  `SQL_INVALID_HANDLE`.

## Expected outcomes

Captured from the SQL Server ODBC driver (`SQLSRV32.DLL` 10.00.26100) through
the Windows Driver Manager. The `Match` column is the fixture's matcher
policy; `result` is recorded for reference and is never matched.

| Scenario | FunctionId | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|
| `get_functions_supported` | 13 (`SQL_API_SQLFETCH`) | `SQL_SUCCESS` | — | return | flex / portable |
| `get_functions_unsupported` | 1550 (`SQL_API_SQLCANCELHANDLE`) | `SQL_SUCCESS` | — | return | flex / portable |
| `get_functions_invalid_id` | 9999 | `SQL_ERROR` | `HY095` | return, sql_state | flex / dm |
| `get_functions_odbc3_all` | 999 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_functions_all` | 0 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_functions_before_connect` | 13 | `SQL_ERROR` | `HY010` | return, sql_state | flex / dm |
| `get_functions_after_disconnect` | 13 | `SQL_ERROR` | `HY010` | return, sql_state | flex / dm |
| `get_functions_null_handle` | 13 | `SQL_INVALID_HANDLE` | — | return | flex / dm |

Values recorded for reference only (never matched):

| Scenario | Captured output |
|---|---|
| `get_functions_supported` | `supported` 1, `SQL_TRUE` |
| `get_functions_unsupported` | `supported` 0, `SQL_FALSE`; the host answers `SQL_TRUE` (it exports both `SQLCancel` and `SQLCancelHandle`) |
| `get_functions_odbc3_all` | 78 supported symbols (including the DM-implemented `SQL_API_SQLGETFUNCTIONS`, `SQL_API_SQLDATASOURCES`, `SQL_API_SQLDRIVERS`; `SQL_API_SQLCANCELHANDLE` absent; `SQL_API_SQLCOMPLETEASYNC` and `SQL_API_SQLALLOCHANDLESTD` present) |
| `get_functions_all` | 56 supported symbols (ODBC 2.x and earlier only; the high-range ODBC 3.x IDs are not representable) |

## Host policy the coder must pin

The host's answers are its own, not SQL Server's. A host-only direct-FFI
conformance test pins them:

- **Individual FunctionId.** `SQL_SUCCESS` with `SQL_TRUE` for each exported
  entrypoint the host actually supports; `SQL_SUCCESS` with `SQL_FALSE` for a
  defined `FunctionId` the host does not implement. `sdk/src/odbc/functions.rs`
  is the source of truth for the valid-id set: the SDK-defined `SQL_API_*`
  values, excluding `SQL_API_LOADBYORDINAL` (199), which is a loader ordinal
  rather than a function id; an id outside that table is `HY095`. In
  particular `SQL_API_SQLCANCELHANDLE` (1550) is defined and the
  host implements both `SQLCancel` and `SQLCancelHandle`, so the reference
  requires `SQL_SUCCESS`/`SQL_TRUE`. That differs from the captured SQL Server
  `SQL_FALSE`; the capture's `supported` value is reference-only, and only the
  return code is matched. The host-only test's defined-but-unimplemented ids
  (`SQLMORERESULTS`, `SQLALLOCHANDLESTD`, `SQLPRIVATEDRIVERS`) answer
  `SQL_FALSE`.
- **`SQL_API_ODBC3_ALL_FUNCTIONS`.** Return `SQL_SUCCESS` and fill all 250
  words: set bit `id & 0xF` of word `id >> 4` for every supported `FunctionId`
  (the host's exported surface, plus the DM-implemented functions below); clear
  the rest. `SQL_API_SQLCANCELHANDLE` (word 96, bit 14) must be set.
- **`SQL_API_ALL_FUNCTIONS`.** Return `SQL_SUCCESS` and fill all 100
  `SQLUSMALLINT` elements: element `[id] = SQL_TRUE` for each supported id in
  `0..=99`, `SQL_FALSE` otherwise. Functions whose id is 100 or above cannot be
  represented in this array and are omitted, so 1550 is absent by construction.
- **DM-implemented functions.** The reference requires `SQLGetFunctions`
  (44), `SQLDataSources` (57), and `SQLDrivers` (71) to be reported supported
  in both formats, because the Driver Manager implements them. The capture
  agrees (all three are in both captured lists).
- **Sidecar-unimplemented override.** The host consumes
  `HelloResponse.unimplemented_functions` through the environment's capability
  state (`SidecarCapabilities.unimplemented`, a `FunctionBitmap` built at
  handshake; `FunctionBitmap::contains` is the id predicate;
  `Environment::unimplemented_functions()` is the existing names accessor). No
  protocol or sidecar request is added by `SQLGetFunctions`. The intersection
  rule, sidecar-backed id table, selector coverage, and no-op cases are in
  "Sidecar-unimplemented override" above.
- **Unit tests in `sdk/src/odbc/functions.rs`.** Pin the intersection:
  - a sidecar-backed id listed in the bitmap answers `SQL_FALSE` in the
    individual selector, the ODBC3 bitmap, and the ODBC2 array (for ids below
    100);
  - a host-local id listed in the bitmap stays `SQL_TRUE` in all three
    selectors;
  - an undefined/unknown name in the list is ignored (no id changes);
  - an empty bitmap leaves the supported surface unchanged;
  - the `supports_type_info` gate for `SQLGetTypeInfo` (47): listed and
    `supports_type_info` true → `SQL_FALSE`; listed and `supports_type_info`
    false → `SQL_TRUE` (host-local fallback).
- **ABI tests in `sdk/abi-tests/`.** Use the mock sidecar's
  `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS` env var (set before ENV allocation) to
  verify through the DLL: the individual per-function query, the
  `SQL_API_ODBC3_ALL_FUNCTIONS` (999) bitmap, and the `SQL_API_ALL_FUNCTIONS`
  (0) array for a sidecar-backed id; a listed host-local id stays `SQL_TRUE`;
  an unknown name changes nothing; and the `SQLGetTypeInfo` gate with
  `MOCK_SIDECAR_TYPE_INFO=0` (withheld `supports_type_info`) keeps 47
  `SQL_TRUE` while the default mock (advertised) reports it `SQL_FALSE` when
  listed.
- **DM-screened paths.** Direct-FFI callers also see the host's own behavior:
  a null/bogus handle is `SQL_INVALID_HANDLE`; an unconnected or
  after-disconnect connection is `SQL_ERROR`/`HY010` (the reference's
  before-connect rule); an undefined `FunctionId` is `SQL_ERROR`/`HY095`.
  These are pinned by the host-only test because the DM screens them in the
  capture.
- **Values are not portable.** The captured lists (56 and 78 symbols) are the
  SQL Server driver's surface; they are recorded but never asserted against
  SQL Server.

## Replay plan

- **`DriverApi` method.** `DriverApi::get_functions(&self, dbc, function_id)`
  in `test-harness/src/lib.rs` calls the entrypoint with a mutable
  `SQLUSMALLINT` output buffer sized by the selector (1 element for an
  individual id, `SQL_API_ODBC3_ALL_FUNCTIONS_SIZE` for 999, 100 for 0) and
  returns the return code plus the buffer; `test-harness/src/function_baseline_replay.rs`
  calls it. The capture never matches the buffer.
- **Call decoding.** Step args are `handle` (`"dbc"`/`"null"`), `functionId`
  (numeric, authoritative), `functionName` (symbol; mapped to the same number
  for validation/readability), and `array` (`"SQL_API_ODBC3_ALL_FUNCTIONS"` or
  `"SQL_API_ALL_FUNCTIONS"`) for the two array shapes.
- **Replay test location/filter.** The runner in
  `test-harness/src/function_baseline_replay.rs` replays every
  `replay == "flex" && portability == "portable"` scenario. `SQLGetFunctions`
  is in `SUPPORTED_CALLS` and `KNOWN_CALLS` and has an `execute_step` arm; the
  four flex/portable scenarios are in the golden list.
- **`PENDING_REPLAY`.** No entries are added or removed. The entrypoint has
  landed, so there is no pending dependency.
- **Mock/sidecar.** The replay scenarios are unchanged and the mock sidecar
  needs no change for them. The mock sidecar drives the new override tests
  through its existing `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS` env var (and
  `MOCK_SIDECAR_TYPE_INFO=0` for the `SQLGetTypeInfo` gate); no new scenario or
  capture is added.
- **Assertions.** `step_matches`; `match` is `["return"]` for the successful
  individual/array scenarios and `["return", "sql_state"]` for the DM-screened
  sequence errors. No `result` field is matched.

Per-scenario replay outcome:

| Scenario | Outcome |
|---|---|
| `get_functions_supported` | green (`SQL_SUCCESS`) |
| `get_functions_unsupported` | green (`SQL_SUCCESS`; host returns `SQL_TRUE`, not matched) |
| `get_functions_invalid_id` | never replays (dm); host-only test pins `HY095` |
| `get_functions_odbc3_all` | green (`SQL_SUCCESS`) |
| `get_functions_all` | green (`SQL_SUCCESS`) |
| `get_functions_before_connect` | never replays (dm); host-only test pins `HY010` |
| `get_functions_after_disconnect` | never replays (dm); host-only test pins `HY010` |
| `get_functions_null_handle` | never replays (dm); host-only test pins `SQL_INVALID_HANDLE` |

## Conflicts / pending

- **`SQL_API_SQLCANCELHANDLE` is a per-driver capability difference, not a
  reference/capture conflict.** The reference reports 1550 supported only when
  the driver supports both `SQLCancel` and `SQLCancelHandle`. SQL Server
  supports `SQLCancel` but not `SQLCancelHandle`, so its captured `SQL_FALSE`
  is reference-consistent and stays reference-only. The host exports both, so
  its own `SQL_TRUE` is also reference-consistent; the host-only test pins it.
- **`SQL_API_SQLPRIVATEDRIVERS` (79) is DM-screened as `HY095`.** The Windows
  Driver Manager rejects 79 as an out-of-range function type rather than
  answering `SQL_FALSE`. The scenario
  therefore uses `SQL_API_SQLCANCELHANDLE` (1550), which the DM accepts and the
  SQL Server driver reports unsupported. This is not a reference conflict: the
  reference marks `HY095` as the DM's invalid-id answer and lists 1550 as a
  valid ODBC 3.8 id. `sdk/src/odbc/functions.rs` is the host's valid-id
  source of truth, and the host-only test pins the sampled supported and
  unsupported ids plus the error paths, so the direct-FFI answer for 79 is a
  host decision (`SQL_FALSE`), not a capture assertion.
- **Captured function lists are not portable.** The 56-symbol ODBC 2.x array
  and 78-symbol ODBC3 bitmap describe the SQL Server driver; the host's own
  surface differs. The lists are recorded but never matched.
- **No reference/capture conflict found.** The always-supported
  `SQLGetFunctions`/`SQLDataSources`/`SQLDrivers` rule, the `HY095` invalid-id
  answer, the `HY010` before-connect/after-disconnect sequence error, and the
  `SQL_INVALID_HANDLE` null-handle return all agree with the reference.
- **ADR 0015 refinement (deliberate, not a reference/capture conflict).**
  ADR 0015 says "`SQLGetFunctions` stays host-owned and reports driver
  support". This slice refines that: host-local functions remain host-owned
  and stay `SQL_TRUE`; sidecar-backed ids follow the sidecar's
  `HelloResponse.unimplemented_functions` declaration and report `SQL_FALSE`
  when the sidecar declares them unimplemented. The reference's per-driver
  support answer is still honored — the driver's support surface now reflects
  the connected sidecar's declared gaps — and no capture or SQLSTATE changes.
