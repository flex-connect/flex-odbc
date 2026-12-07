# SQLGetInfo (Phase 4)

## Reference

- [SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  — syntax, arguments, return codes, diagnostics, the character-vs-numeric
  buffer rules, and the "Information Types" table.
- [SQLGetData function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  — `SQL_GETDATA_EXTENSIONS` bits (`SQL_GD_ANY_COLUMN` 0x1,
  `SQL_GD_ANY_ORDER` 0x2, `SQL_GD_BLOCK` 0x4, `SQL_GD_BOUND` 0x8).
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0) — the numeric
  InfoType defines and the `SQL_GD_*` bit values. The tool already cites the
  Windows SDK headers for its numeric defines (see `Odbc32.cs`).

The reference page named `appendixes/sqlgetinfo-information-types` in the
task returns HTTP 404; the InfoType descriptions are on the function page's
"Information Types" table, which is the source used here.

ANSI `SQLGetInfo` only. `SQLGetInfoW` is Phase 5 and out of scope.

## Scope of this slice

The host implements these eight information types:

| InfoType | Value | Output | Owner |
|---|---|---|---|
| `SQL_ACTIVE_STATEMENTS` (ODBC 2.0 alias) | 1 | `SQLUSMALLINT` | host |
| `SQL_DRIVER_NAME` | 6 | character string | host |
| `SQL_DRIVER_VER` | 7 | character string | host |
| `SQL_DBMS_NAME` | 17 | character string | sidecar (forwarded) |
| `SQL_DBMS_VER` | 18 | character string | sidecar (forwarded) |
| `SQL_MAX_CONCURRENT_ACTIVITIES` | 1 | `SQLUSMALLINT` | host |
| `SQL_DRIVER_ODBC_VER` | 77 | character string | host |
| `SQL_GETDATA_EXTENSIONS` | 81 | `SQLUINTEGER` bitmask | host |

Every other InfoType is answered `SQL_ERROR`/`HYC00` in this slice. This is the
reference's answer for driver-specific values the driver does not support and
matches the captured InfoType 9999. The reference's default-value rule for
ODBC-3.5-defined-but-unimplemented types, and the `HY096` distinction for
ODBC-reserved values the supported version does not define, are deferred
(`docs/deferred.md`).

`SQL_DBMS_NAME` and `SQL_DBMS_VER` cross the process boundary through a new
`get_info` request; the host forwards them to the sidecar. Everything else is
host-local.

Captured SQL Server values are driver/back-end specific and are **not**
asserted: every scenario matches only `return` (plus `sql_state` where an error
or warning is the point). The values the host must return are pinned by a
host-only conformance test the coder writes (see "Host-only conformance test").

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/InfoScenarios.cs`
and are appended to `Catalog.All` after `Bind`.

- `get_info_driver_name` — connected, `SQL_DRIVER_NAME`, 256-byte buffer;
  success returns a character string.
- `get_info_driver_ver` — `SQL_DRIVER_VER`; character string.
- `get_info_driver_odbc_ver` — `SQL_DRIVER_ODBC_VER`; character string the
  driver controls (the DM does not rewrite it).
- `get_info_dbms_name` — `SQL_DBMS_NAME`; character string from the sidecar.
- `get_info_dbms_ver` — `SQL_DBMS_VER`; character string from the sidecar.
- `get_info_getdata_extensions` — `SQL_GETDATA_EXTENSIONS`; `SQLUINTEGER`
  bitmask, `BufferLength` 4.
- `get_info_max_concurrent_activities` — `SQL_MAX_CONCURRENT_ACTIVITIES`;
  `SQLUSMALLINT`, `BufferLength` 2.
- `get_info_active_statements` — the ODBC 2.0 alias for
  `SQL_MAX_CONCURRENT_ACTIVITIES`; also `SQLUSMALLINT`. The rename kept the
  value, so both names send InfoType 1; the step records the alias symbol the
  scenario intends.
- `get_info_name_truncated` — `SQL_DRIVER_NAME` in a 4-byte buffer; the
  driver keeps three bytes plus the terminator and returns
  `SQL_SUCCESS_WITH_INFO`/`01004` with the untruncated length.
- `get_info_buffer_length_zero` — `SQL_DRIVER_NAME` with `BufferLength` 0; the
  capture is `SQL_SUCCESS` with no text and the available length (no SQLSTATE).
- `get_info_null_info_value` — `SQL_DRIVER_NAME` with a null `InfoValuePtr`;
  the reference defines success with only `StringLengthPtr` written.
- `get_info_invalid_info_type` — InfoType 9999; the capture is
  `SQL_ERROR`/`HYC00` (see Conflicts).
- `get_info_before_connect` — allocated but not connected DBC; DM-screened
  `08003`. The host answers host-owned values before the first connect for the
  DM's classification probe; see Connection state and the host-only test.
- `get_info_after_disconnect` — connect, disconnect, then `SQLGetInfo`;
  DM-screened `08003`.
- `get_info_negative_buffer_length` — `SQL_DRIVER_NAME` with
  `BufferLength` -1; DM-screened `HY090`.
- `get_info_invalid_handle` — null connection handle; DM-screened
  `SQL_INVALID_HANDLE`.

## Expected outcomes

Captured from the SQL Server ODBC driver (`SQLSRV32.DLL` 10.00.26100 in this
environment). The `Match` column is the fixture's matcher policy; `result`
is never matched.

| Scenario | InfoType | Buffer | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|---|
| `get_info_driver_name` | 6 | 256 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_info_driver_ver` | 7 | 256 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_info_driver_odbc_ver` | 77 | 256 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_info_dbms_name` | 17 | 256 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_info_dbms_ver` | 18 | 256 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_info_getdata_extensions` | 81 | 4 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_info_max_concurrent_activities` | 1 | 2 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_info_active_statements` | 1 | 2 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_info_name_truncated` | 6 | 4 | `SQL_SUCCESS_WITH_INFO` | `01004` | return, sql_state | flex / portable |
| `get_info_buffer_length_zero` | 6 | 0 | `SQL_SUCCESS` | — | return | flex / portable |
| `get_info_null_info_value` | 6 | 256 (null ptr) | `SQL_SUCCESS` | — | return | flex / portable |
| `get_info_invalid_info_type` | 9999 | 256 | `SQL_ERROR` | `HYC00` | return, sql_state | flex / portable |
| `get_info_before_connect` | 6 | 256 | `SQL_ERROR` | `08003` | return, sql_state | flex / dm |
| `get_info_after_disconnect` | 6 | 256 | `SQL_ERROR` | `08003` | return, sql_state | flex / dm |
| `get_info_negative_buffer_length` | 6 | -1 | `SQL_ERROR` | `HY090` | return, sql_state | flex / dm |
| `get_info_invalid_handle` | 6 | 256 | `SQL_INVALID_HANDLE` | — | return | flex / dm |

Values recorded for reference only (never matched):

| Scenario | Captured value |
|---|---|
| `get_info_driver_name` | `"SQLSRV32.DLL"`, length 12 |
| `get_info_driver_ver` | `"10.00.26100"`, length 11 |
| `get_info_driver_odbc_ver` | `"03.52"`, length 5 |
| `get_info_dbms_name` | `"Microsoft SQL Server"`, length 20 |
| `get_info_dbms_ver` | `"16.00.4245"`, length 10 |
| `get_info_getdata_extensions` | 4 (`SQL_GD_BLOCK`), `stringLength` 4 |
| `get_info_max_concurrent_activities` | 1, `stringLength` 2 |
| `get_info_active_statements` | 1, `stringLength` 2 |
| `get_info_name_truncated` | text `"SQL"`, `stringLength` 24 (DM wide-byte artifact) |
| `get_info_buffer_length_zero` | text `""`, `stringLength` 24 (DM wide-byte artifact) |
| `get_info_null_info_value` | `stringLength` 24 (DM wide-byte artifact) |

## Reference-derived rules

- **Output formats.** `SQL_DRIVER_NAME`, `SQL_DRIVER_VER`,
  `SQL_DBMS_NAME`, `SQL_DBMS_VER`, and `SQL_DRIVER_ODBC_VER` are
  null-terminated character strings. `SQL_MAX_CONCURRENT_ACTIVITIES` and its
  ODBC 2.0 alias `SQL_ACTIVE_STATEMENTS` are `SQLUSMALLINT` values.
  `SQL_GETDATA_EXTENSIONS` is an `SQLUINTEGER` bitmask.
- **BufferLength.** Used only for character output; must not be negative.
  For numeric output it is ignored and the driver assumes the C width named by
  the InfoType.
- **StringLengthPtr.** The total number of bytes available excluding the
  terminator, even when `InfoValuePtr` is NULL. On character truncation the
  driver writes `BufferLength - 1` bytes plus a terminator and reports the
  untruncated length with `SQL_SUCCESS_WITH_INFO`/`01004`.
- **Null InfoValuePtr.** Reference-defined: no value is written, but
  `StringLengthPtr` still receives the available length; the return is
  `SQL_SUCCESS`.
- **Connection state.** Forwarded values (`SQL_DBMS_NAME`, `SQL_DBMS_VER`)
  need an open connection; before connect and after disconnect the reference's
  `08003` applies. Host-owned values are available on an
  allocated-but-never-connected DBC because the Windows DM probes
  `SQL_DRIVER_ODBC_VER` before connect to classify the driver as ODBC 3.x;
  this is a documented DM-required deviation from the reference's
  open-connection rule. After a successful connect and a later disconnect,
  `08003` applies again. The Windows DM screens its own pre-connect paths.
- **Error precedence.** A negative `BufferLength` is `HY090` for character
  output with a non-null `InfoValuePtr` (DM-screened); numeric output and a
  null `InfoValuePtr` ignore `BufferLength`. A null handle is
  `SQL_INVALID_HANDLE` (DM-screened). Values in the ODBC-reserved range that
  the supported version does not define are `HY096`; driver-specific values
  the driver does not support are `HYC00`.
- **Default values.** For an information type defined by the supported ODBC
  version that does not apply, the driver returns `"N"`, an empty string, `0`,
  or `0L`. Deferred in this slice (see Conflicts).

## Replay plan

- **`DriverApi` surface.** The coder chooses the shape of
  `DriverApi::get_info`; the harness needs a call taking the DBC handle, the
  numeric InfoType, a mutable output buffer, `BufferLength`, and returning the
  return code plus the `StringLengthPtr` value (and reading the buffer as the
  InfoType's C width).
- **Call decoding.** The step args are `handle` (`"dbc"`/`"null"`),
  `infoType` (the numeric value, authoritative), `infoTypeName` (the symbolic
  name; map it to the same number for readability/validation),
  `bufferLength`, and `infoValue: "null"` when a null `InfoValuePtr` was
  passed. `diagnostic` records which diagnostic record the asserted SQLSTATE
  came from, as elsewhere. Numeric reads use `SQLUSMALLINT` (2 bytes) for
  InfoType 1 and `SQLUINTEGER` (4 bytes) for InfoType 81; character reads use
  `BufferLength`.
- **Replay test location/filter.** The existing runner in
  `test-harness/src/function_baseline_replay.rs` replays every
  `replay == "flex" && portability == "portable"` scenario. Add `"SQLGetInfo"`
  to `SUPPORTED_CALLS` and an `execute_step` arm when the entrypoint lands;
  the capture already lists it in `KNOWN_CALLS`.
- **PENDING_REPLAY.** No explicit entries are added by this fixture commit.
  `SQLGetInfo` is in `KNOWN_CALLS` but not `SUPPORTED_CALLS`, so all twelve
  flex/portable scenarios are auto-pending on the missing mapping and the
  harness tests stay green.
- **Mock/sidecar.** `SQL_DBMS_NAME`/`SQL_DBMS_VER` are forwarded to the
  sidecar; the mock sidecar must answer the new `get_info` request for those
  two scenarios to replay. Host-local types never cross the wire.
- **Assertions.** `step_matches`; `match` is `["return"]` for success and
  `["return", "sql_state"]` for the truncation, invalid-type, and error
  scenarios. No `result` field is matched.

Per-scenario replay outcome:

| Scenario | Now | After `SQLGetInfo` lands |
|---|---|---|
| `get_info_driver_name` | pending (no mapping) | green |
| `get_info_driver_ver` | pending | green |
| `get_info_driver_odbc_ver` | pending | green |
| `get_info_dbms_name` | pending | green (needs mock `get_info`) |
| `get_info_dbms_ver` | pending | green (needs mock `get_info`) |
| `get_info_getdata_extensions` | pending | green |
| `get_info_max_concurrent_activities` | pending | green |
| `get_info_active_statements` | pending | green |
| `get_info_name_truncated` | pending | green |
| `get_info_buffer_length_zero` | pending | green |
| `get_info_null_info_value` | pending | green |
| `get_info_invalid_info_type` | pending | green (the host returns HYC00 for an unsupported InfoType) |
| `get_info_before_connect` | never replays (dm) | never replays; host-only test pins host-owned values succeeding pre-connect and forwarded values `08003` |
| `get_info_after_disconnect` | never replays (dm) | never replays; host-only test pins `08003` |
| `get_info_negative_buffer_length` | never replays (dm) | never replays; host-only test pins `HY090` |
| `get_info_invalid_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |

## Host-only conformance test

The coder writes a direct-FFI conformance test (for example
`test-harness/tests/connection_get_info.rs`) that pins the host-defined values
and the DM-screened reference behavior, because the SQL Server capture cannot
portably assert them:

- `SQL_DRIVER_NAME` → `"flex_odbc.dll"`.
- `SQL_DRIVER_VER` → the crate version in `##.##.####` form (the workspace
  version is `0.1.0`, so `"00.01.0000"`), optionally with a description
  appended.
- `SQL_DRIVER_ODBC_VER` → `"03.52"` (the project's ODBC 3.5 conformance
  target; the reference's `"03.00"` example is for an ODBC 3.0 driver).
- `SQL_GETDATA_EXTENSIONS` → `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER == 3`.
- `SQL_MAX_CONCURRENT_ACTIVITIES` and `SQL_ACTIVE_STATEMENTS` (both InfoType
  1) → `SQLUSMALLINT` `1` (roadmap D17).
- Character semantics: a too-small buffer is `SQL_SUCCESS_WITH_INFO`/`01004`
  with the untruncated **ANSI** byte length in `StringLengthPtr`; a null
  `InfoValuePtr` is `SQL_SUCCESS` with the length and no value; `BufferLength`
  0 is `SQL_SUCCESS` with the length and no text.
- Numeric semantics: `BufferLength` is ignored; the buffer is read as
  `SQLUSMALLINT`/`SQLUINTEGER` by InfoType.
- Unimplemented InfoTypes → `SQL_ERROR`/`HYC00` in this slice.
- Direct-FFI error paths the DM screens: forwarded values on an
  unconnected/after-disconnect connection → `SQL_ERROR`/`08003`; host-owned
  values are available before the first connect (the DM classification probe)
  and are `08003` after a later disconnect; a negative `BufferLength` on
  character output with a non-null `InfoValuePtr` → `SQL_ERROR`/`HY090`
  (numeric output and a null `InfoValuePtr` ignore it); null connection handle
  → `SQL_INVALID_HANDLE`.

## Conflicts / pending

- **Numeric InfoType values in the plan were wrong.** The task named
  `SQL_MAX_CONCURRENT_ACTIVITIES` as 23 and `SQL_ACTIVE_STATEMENTS` as 0.
  `um/sql.h` defines `SQL_MAX_CONCURRENT_ACTIVITIES` as 1 and `um/sqlext.h`
  defines `SQL_ACTIVE_STATEMENTS` as 1; 0 is `SQL_MAX_DRIVER_CONNECTIONS` and
  23 is `SQL_CURSOR_COMMIT_BEHAVIOR`. Capturing 0/23 measured the wrong
  information types. The tool now uses 1 for both, per the reference/header
  rule of truth. The two names share one ABI value, so the two scenarios are
  the same driver call; both are kept and each records the symbol it intends.
- **`SQL_MAX_CONCURRENT_ACTIVITIES` width.** The scenario list said
  `SQLUINTEGER`; the reference says `SQLUSMALLINT`. The capture reads
  `SQLUSMALLINT` (2 bytes).
- **InfoType 9999 → HYC00, not HY096.** The capture and the reference agree
  (driver-specific value → `HYC00`). Decision (architect): the host answers
  every unimplemented InfoType with `SQL_ERROR`/`HYC00` in this slice, so
  `get_info_invalid_info_type` replays green. The ODBC-defined default-value
  rule and the `HY096` case for ODBC-reserved-undefined values are deferred in
  `docs/deferred.md`; no capture change is needed.
- **DM `StringLengthPtr` wide-byte artifact.** Truncation, zero-buffer, and
  null-`InfoValuePtr` reads report 24 (UTF-16 bytes) where the reference wants
  12 (ANSI bytes). Same artifact as SQLColAttribute; `result` is not matched
  and the host should implement the reference's ANSI count. Recorded in
  `docs/deferred.md`.
- **DM-screened paths are reference-only.** `08003` (before connect, after
  disconnect), `HY090` (negative buffer), and `SQL_INVALID_HANDLE` (null
  handle) are produced by the Windows Driver Manager and never reach the
  driver; those scenarios are `portability: "dm"` and never replay. Direct-FFI
  callers still need the host behavior, so the host-only test pins it.
- **Default values for unimplemented InfoTypes are deferred.** See
  `docs/deferred.md`.
- **Captured values are not portable.** `"SQLSRV32.DLL"`, `"10.00.26100"`,
  `"03.52"`, `"Microsoft SQL Server"`, `"16.00.4245"`, the
  `SQL_GETDATA_EXTENSIONS` value 4 (`SQL_GD_BLOCK`), and the driver's
  activity limit are recorded but never asserted.
