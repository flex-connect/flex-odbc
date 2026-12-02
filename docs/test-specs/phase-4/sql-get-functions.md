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

## Scope of this slice

`SQLGetFunctions` is host-local: it reports the driver's own supported-function
surface and never crosses the process boundary. No sidecar or protocol change
is needed. The capture is the SQL Server driver seen through the Windows
Driver Manager; its values are driver-specific and are recorded for reference
only. The host's table is pinned by a host-only conformance test.

## Reference-derived rules

- **Syntax.** `SQLRETURN SQLGetFunctions(SQLHDBC ConnectionHandle,
  SQLUSMALLINT FunctionId, SQLUSMALLINT *SupportedPtr)`.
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
- **`SQLCancelHandle`.** `SQL_API_SQLCANCELHANDLE` (1550) is a valid ODBC 3.8
  `FunctionId` and is reported supported only when the driver supports both
  `SQLCancel` and `SQLCancelHandle`.
- **Diagnostics.** The reference lists `HY095` (DM: invalid `FunctionId`),
  `HY010` (DM: called before `SQLConnect`/`SQLBrowseConnect`/
  `SQLDriverConnect`, or mid-browse / with streamed-parameter data pending),
  `HY117`, `HYT01`, `08S01`, `HY001`, `HY013`, `HY000`, and `01000`.
  `SQL_INVALID_HANDLE` is the null/bogus-handle return.
- **Return codes.** `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`.

## Scenarios

All scenarios live in
`tools/sqlserver-baseline/Scenarios/FunctionsScenarios.cs` (`Scenarios.Functions`)
and are appended to `Catalog.All` after `Scenarios.Execute`.

- `get_functions_supported` — connected DBC, individual `SQL_API_SQLFETCH`
  (13); the SQL Server driver reports `SQL_TRUE`.
- `get_functions_unsupported` — connected DBC, individual
  `SQL_API_SQLCANCELHANDLE` (1550). It is a valid ODBC 3.8 `FunctionId` that
  the SQL Server driver does not advertise (it is absent from the captured
  ODBC3 bitmap), so the DM accepts the id and reports `SQL_FALSE`.
  `SQL_API_SQLPRIVATEDRIVERS` (79) was probed first but the Windows DM
  screens it as `HY095`; see Conflicts.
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
| `get_functions_unsupported` | `supported` 0, `SQL_FALSE` |
| `get_functions_odbc3_all` | 78 supported symbols (including the DM-implemented `SQL_API_SQLGETFUNCTIONS`, `SQL_API_SQLDATASOURCES`, `SQL_API_SQLDRIVERS`; `SQL_API_SQLCANCELHANDLE` absent; `SQL_API_SQLCOMPLETEASYNC` and `SQL_API_SQLALLOCHANDLESTD` present) |
| `get_functions_all` | 56 supported symbols (ODBC 2.x and earlier only; the high-range ODBC 3.x IDs are not representable) |

## Host policy the coder must pin

The host's answers are its own, not SQL Server's. A host-only direct-FFI
conformance test pins them:

- **Individual FunctionId.** `SQL_SUCCESS` with `SQL_TRUE` for each exported
  entrypoint the host actually supports; `SQL_SUCCESS` with `SQL_FALSE` for a
  defined `FunctionId` the host does not implement. Every `SQL_API_*` value
  defined by the Windows SDK headers is a valid id; only an undefined value is
  `HY095`. In particular `SQL_API_SQLCANCELHANDLE` (1550) is defined and the
  host does not implement it, so it must be `SQL_SUCCESS`/`SQL_FALSE` (matching
  the capture), not `HY095`.
- **`SQL_API_ODBC3_ALL_FUNCTIONS`.** Return `SQL_SUCCESS` and fill all 250
  words: set bit `id & 0xF` of word `id >> 4` for every supported `FunctionId`
  (the host's exported surface, plus the DM-implemented functions below); clear
  the rest.
- **`SQL_API_ALL_FUNCTIONS`.** Return `SQL_SUCCESS` and fill all 100
  `SQLUSMALLINT` elements: element `[id] = SQL_TRUE` for each supported id in
  `0..=99`, `SQL_FALSE` otherwise. Functions whose id is 100 or above cannot be
  represented in this array and are omitted.
- **DM-implemented functions.** The reference requires `SQLGetFunctions`
  (44), `SQLDataSources` (57), and `SQLDrivers` (71) to be reported supported
  in both formats, because the Driver Manager implements them. The capture
  agrees (all three are in both captured lists).
- **Host-local, no sidecar.** No protocol or sidecar request is added.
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

- **`DriverApi` method.** Add `get_functions(dbc, function_id, output)` to
  `DriverApi`: call the entrypoint with a mutable `SQLUSMALLINT` output buffer
  sized by the selector (1 element for an individual id,
  `SQL_API_ODBC3_ALL_FUNCTIONS_SIZE` for 999, 100 for 0) and return the return
  code (plus the buffer if the runner wants to decode it; the capture never
  matches it).
- **Call decoding.** Step args are `handle` (`"dbc"`/`"null"`), `functionId`
  (numeric, authoritative), `functionName` (symbol; map it to the same number
  for validation/readability), and `array` (`"SQL_API_ODBC3_ALL_FUNCTIONS"` or
  `"SQL_API_ALL_FUNCTIONS"`) for the two array shapes.
- **Replay test location/filter.** The existing runner in
  `test-harness/src/function_baseline_replay.rs` replays every
  `replay == "flex" && portability == "portable"` scenario. Add
  `"SQLGetFunctions"` to `SUPPORTED_CALLS` and an `execute_step` arm when the
  entrypoint lands; this fixture commit already lists it in `KNOWN_CALLS`.
- **`PENDING_REPLAY`.** No explicit entries are added. `SQLGetFunctions` is in
  `KNOWN_CALLS` but not `SUPPORTED_CALLS`, so the four flex/portable scenarios
  are auto-pending on the missing mapping and the harness tests stay green.
- **Mock/sidecar.** The call is host-local, so the mock sidecar needs no
  change.
- **Assertions.** `step_matches`; `match` is `["return"]` for the successful
  individual/array scenarios and `["return", "sql_state"]` for the DM-screened
  sequence errors. No `result` field is matched.

Per-scenario replay outcome:

| Scenario | Now | After `SQLGetFunctions` lands |
|---|---|---|
| `get_functions_supported` | pending (no mapping) | green (`SQL_SUCCESS`) |
| `get_functions_unsupported` | pending | green (`SQL_SUCCESS`; host returns `SQL_FALSE`, not matched) |
| `get_functions_invalid_id` | never replays (dm) | never replays; host-only test pins `HY095` |
| `get_functions_odbc3_all` | pending | green (`SQL_SUCCESS`) |
| `get_functions_all` | pending | green (`SQL_SUCCESS`) |
| `get_functions_before_connect` | never replays (dm) | never replays; host-only test pins `HY010` |
| `get_functions_after_disconnect` | never replays (dm) | never replays; host-only test pins `HY010` |
| `get_functions_null_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Conflicts / pending

- **`SQL_API_SQLPRIVATEDRIVERS` (79) is DM-screened as `HY095`.** The unsupported
  probe was first authored with 79 (a `sqlext.h` define), but the Windows
  Driver Manager rejects it as an out-of-range function type rather than
  answering `SQL_FALSE`. The scenario now uses
  `SQL_API_SQLCANCELHANDLE` (1550), which the DM accepts and the driver reports
  unsupported. This is not a reference conflict: the reference marks `HY095`
  as the DM's invalid-id answer and lists 1550 as a valid ODBC 3.8 id. The
  host's own valid-id set (every SDK-defined `SQL_API_*`) is pinned by the
  host-only test, so the direct-FFI answer for 79 is a host decision, not a
  capture assertion.
- **Captured function lists are not portable.** The 56-symbol ODBC 2.x array
  and 78-symbol ODBC3 bitmap describe the SQL Server driver; the host's own
  surface differs. The lists are recorded but never matched.
- **No reference/capture conflict found.** The always-supported
  `SQLGetFunctions`/`SQLDataSources`/`SQLDrivers` rule, the `HY095` invalid-id
  answer, the `HY010` before-connect/after-disconnect sequence error, and the
  `SQL_INVALID_HANDLE` null-handle return all agree with the reference.
