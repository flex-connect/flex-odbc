# Config-failure diagnostics for a bad or missing driver entry (Phase 6)

Task: `6-config-bad-driver-diagnostic`. Branch: `feat/config-bad-driver-diagnostic`
(from `main` `cebf394`).

Scope: a driver-configuration failure discovered while allocating the
environment becomes a handle-bearing diagnostic instead of an
`SQLAllocHandle(SQL_HANDLE_ENV)` error. The ENV handle is returned
`SQL_SUCCESS` with the failure stored; `SQLAllocHandle(SQL_HANDLE_DBC)` returns a
host-only DBC; the four connect entrypoints return `SQL_ERROR` with the stored
`IM002`/`IM001`, and `SQLGetDiagRec`/`SQLGetDiagRecW` reads the record from the
DBC. No capture is possible (see "Reference mapping, not a capture"); this spec
adds no `ScenarioDefinition` and changes no baseline. `sdk/`, `proto/`, the
mock, `samples/`, and `scripts/` are the coder's; the tester writes this spec
only.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17

## Reference digest

Verbatim from the three pages above. Do not paraphrase. The Appendix A wording
for the IM002 error name differs from the function pages ("Data source name
not found" vs "Data source not found"); it is a wording difference, not a
behavioral conflict (see Conflicts / pending).

### Appendix A: ODBC error codes

Introductory rule:

> The character string value returned for an SQLSTATE consists of a two-character class value followed by a three-character subclass value. A class value of "01" indicates a warning and is accompanied by a return code of SQL\_SUCCESS\_WITH\_INFO. Class values other than "01," except for the class "IM," indicate an error and are accompanied by a return value of SQL\_ERROR. The class "IM" is specific to warnings and errors that derive from the implementation of ODBC itself.

| SQLSTATE | Error | Can be returned from |
| --- | --- | --- |
| IM001 | Driver does not support this function | All ODBC functions except:**SQLAllocHandle** **SQLDataSources** **SQLDrivers** **SQLFreeHandle** **SQLGetFunctions** |
| IM002 | Data source name not found and no default driver specified | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |

### SQLConnect

#### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

#### Diagnostics

> When **SQLConnect** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The following table lists the SQLSTATE values typically returned by **SQLConnect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| IM001 | Driver does not support this function | (DM) The driver specified by the data source name does not support the function. |
| IM002 | Data source not found and no default driver specified | (DM) The data source name specified in the argument *ServerName* was not found in the system information, nor was there a default driver specification. |

#### Arguments

*ConnectionHandle* [Input] Connection handle.

*ServerName* [Input] Data source name. The data might be located on the same computer as the program, or on another computer somewhere on a network. For information about how an application chooses a data source, see [Choosing a Data Source or Driver](../develop-app/choosing-a-data-source-or-driver).

*NameLength1* [Input] Length of \**ServerName* in characters.

*UserName* [Input] User identifier.

*NameLength2* [Input] Length of \**UserName* in characters.

*Authentication* [Input] Authentication string (typically the password).

*NameLength3* [Input] Length of \**Authentication* in characters.

### SQLDriverConnect

#### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

#### Diagnostics

> When **SQLDriverConnect** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with an *fHandleType* of SQL\_HANDLE\_DBC and an *hHandle* of *ConnectionHandle*. The following table lists the SQLSTATE values commonly returned by **SQLDriverConnect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the specified data source name does not support the function. |
| IM002 | Data source not found and no default driver specified | (DM) The data source name specified in the connection string (*InConnectionString*) was not found in the system information, and there was no default driver specification. (DM) ODBC data source and default driver information could not be found in the system information. |

#### Arguments

*InConnectionString* [Input] A full connection string (see the syntax in "Comments"), a partial connection string, or an empty string.

*OutConnectionString* [Output] Pointer to a buffer for the completed connection string. Upon successful connection to the target data source, this buffer contains the completed connection string. Applications should allocate at least 1,024 characters for this buffer.

If *OutConnectionString* is NULL, *StringLength2Ptr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *OutConnectionString*.

*DriverCompletion* [Input] Flag that indicates whether the Driver Manager or driver must prompt for more connection information:

SQL\_DRIVER\_PROMPT, SQL\_DRIVER\_COMPLETE, SQL\_DRIVER\_COMPLETE\_REQUIRED, or SQL\_DRIVER\_NOPROMPT.

## Frozen design (architect)

1. Config discovery failure no longer fails `SQLAllocHandle(SQL_HANDLE_ENV)`:
   the ENV handle is returned `SQL_SUCCESS`, no sidecar is spawned, and the
   failure is stored on the `Environment`. Spawn/handshake/`alloc_env` failures
   *after* a successful config load are unchanged (`SQL_ERROR` plus stderr).
   The existing `config.rs` loader tests assert `DriverConfig::load` errors
   directly and stay valid; this change only alters how
   `SQLAllocHandle(SQL_HANDLE_ENV)` reports that error.
2. SQLSTATE mapping: `IM002` for configuration absent (`ConfigError::NotFound`,
   or `Io` with `ErrorKind::NotFound`, for example `FLEX_ODBC_CONFIG` naming a
   missing file); `IM001` for configuration present but unusable
   (`MissingProperty`/`MissingPropertyFromSources`, `InvalidIpcTimeout`,
   registry open/read/type/enum errors, other `Io` errors, and unsupported
   `ipc.mode`/`protocol.type`). Reference-derived, not a capture.
3. `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION)` on a config-failed env records the
   version locally and returns `SQL_SUCCESS` with no sidecar request; every
   other attribute keeps its current behavior (`HY092`).
4. `SQLAllocHandle(SQL_HANDLE_DBC)` on a config-failed env succeeds with a
   host-only DBC (no sidecar-assigned connection id, `connected = false`).
   Statement/descriptor allocation under it keeps the disconnected-DBC `08003`
   rule.
5. `SQLConnect`, `SQLConnectW`, `SQLDriverConnect`, `SQLDriverConnectW` on such a
   DBC return `SQL_ERROR` with the stored SQLSTATE (`IM002` or `IM001`) and the
   config error message on the DBC diagnostics, checked before DSN resolution
   and any sidecar request; the config-failure check precedes the
   empty-connection-string `08001` check.
   *Amended by ADR 0034 (multi-driver key) for non-default driver keys:* the
   connect path resolves the connection's driver key first (which may read
   ODBC.INI for a `DSN=`); the stored default config failure is reported only
   when the resolved key is the default key, before the already-open `08002`
   and empty-input checks; a non-default key skips the stored default failure
   and proceeds. The observable behavior for a DBC resolving to the default key
   is unchanged. See "Amendment — per-connection driver-key resolution (ADR
   0034)" below.
6. The successful discovery path is byte-identical. No new exports, no
   proto/wire change, no sample change.
7. No SQL Server capture is possible: the DM/SQL Server cannot produce the flex
   driver's own config failure. Add no `ScenarioDefinition` and no baseline
   entry; add no replay scenario. `REQUIRED_SCENARIOS` and `PENDING_REPLAY` stay
   unchanged.
8. The DM path is not provisioned yet: the ABI tests cover only a direct-FFI
   caller; whether/how the DM surfaces the record is untested and deferred.

### Mapping table (frozen)

| Source | SQLSTATE |
| --- | --- |
| `ConfigError::NotFound` | `IM002` |
| `ConfigError::Io` with `ErrorKind::NotFound` | `IM002` |
| `ConfigError::Io` with any other kind | `IM001` |
| `ConfigError::MissingProperty` | `IM001` |
| `ConfigError::MissingPropertyFromSources` | `IM001` |
| `ConfigError::InvalidIpcTimeout` | `IM001` |
| `ConfigError::RegistryOpen` | `IM001` |
| `ConfigError::RegistryEnum` | `IM001` |
| `ConfigError::RegistryRead` | `IM001` |
| `ConfigError::RegistryType` | `IM001` |
| unsupported `ipc.mode` (alloc-env validation) | `IM001` |
| unsupported `protocol.type` (alloc-env validation) | `IM001` |
| spawn / handshake / `alloc_env` rejection after a valid load | not a config failure: `SQL_ERROR` + stderr (unchanged) |

The SQLSTATE is selected by one exhaustive `match` over `ConfigError` so a new
variant cannot be classified silently. Because Appendix A allows `IM001` from
every function except `SQLAllocHandle`, `SQLFreeHandle`, `SQLDataSources`,
`SQLDrivers`, and `SQLGetFunctions`, and allows `IM002` only from
`SQLBrowseConnect`/`SQLConnect`/`SQLDriverConnect`, the stored failure is *not*
posted on the ENV handle at allocation; it is surfaced by the connect
entrypoints on the DBC.

## Scenarios

None. This behavior cannot be produced through the SQL Server Driver Manager
(see "Reference mapping, not a capture"), so there is no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` name, and no `test-data` change.
The oracle is reference-derived host unit and ABI tests.

## Required unit tests

One line per test. The exact helper names are the coder's; the names below are
the required test intents. Unit tests run with `--test-threads=1` and any test
that sets `FLEX_ODBC_CONFIG` clears it on drop (the existing `EnvGuard`
pattern); registry-root tests use the existing `HKCU\SOFTWARE\FlexOdbcTests\
<unique>` `TestKey` and delete it on drop.

### Config-error classification (`sdk/src/error.rs` tests)

- `not_found_classifies_as_im002` - `ConfigError::NotFound` -> `IM002`.
- `io_not_found_classifies_as_im002` - `ConfigError::Io` with `ErrorKind::NotFound` -> `IM002`.
- `io_other_kind_classifies_as_im001` - `ConfigError::Io` with `PermissionDenied`/`InvalidData` -> `IM001`.
- `missing_property_classifies_as_im001` - `ConfigError::MissingProperty` -> `IM001`.
- `missing_property_from_sources_classifies_as_im001` - `ConfigError::MissingPropertyFromSources` -> `IM001`.
- `invalid_ipc_timeout_classifies_as_im001` - `ConfigError::InvalidIpcTimeout` -> `IM001`.
- `registry_open_classifies_as_im001` - `ConfigError::RegistryOpen` -> `IM001`.
- `registry_enum_classifies_as_im001` - `ConfigError::RegistryEnum` -> `IM001`.
- `registry_read_classifies_as_im001` - `ConfigError::RegistryRead` -> `IM001`.
- `registry_type_classifies_as_im001` - `ConfigError::RegistryType` -> `IM001`.
- `registry_typed_required_value_classifies_as_im001` - injectable `TestKey` whose `SidecarCommand` is written as a DWORD; `load_for_driver_in` yields `RegistryType` and `IM001`.
- `registry_partial_without_file_classifies_as_im001` - `TestKey` with only `SidecarCommand` and no property-file candidate yields `MissingPropertyFromSources` and `IM001`.
- `registry_only_complete_entry_has_no_failure` - a complete `TestKey` entry loads successfully; the new branch does not perturb the successful path.
- `flex_odbc_config_missing_file_with_complete_registry_is_im002` - `FLEX_ODBC_CONFIG` names a missing file while a complete registry entry exists; strict override yields `Io`/`NotFound` and `IM002`.

### Environment allocation and stored state (`sdk/src/odbc/ffi/env.rs` / `allocation.rs` tests)

- `alloc_handle_env_missing_config_returns_a_handle` - `SQLAllocHandle(ENV)` is `SQL_SUCCESS` with a non-null handle and `env.sidecar` is `None`; freeing ENV is `SQL_SUCCESS`.
- `alloc_handle_env_missing_config_stores_im002` - the stored state is `IM002` and the stored message is the `ConfigError` display text (`could not find driver.properties` / `could not read <path>`).
- `alloc_handle_env_invalid_property_stores_im001` - `FLEX_ODBC_CONFIG` names an existing file without `protocol.type`; stored state is `IM001`, message names `protocol.type`.
- `alloc_handle_env_non_not_found_io_stores_im001` - `FLEX_ODBC_CONFIG` names an existing-but-unreadable file (or a directory); stored state is `IM001`.
- `alloc_handle_env_unsupported_ipc_mode_stores_im001` - a loadable config with `ipc.mode=socket`; stored state is `IM001`.
- `alloc_handle_env_unsupported_protocol_type_stores_im001` - a loadable config with `protocol.type=carrier-pigeon`; stored state is `IM001`.
- `alloc_handle_env_spawn_failure_after_valid_config_still_returns_sql_error` - a valid config whose `implementation.cmd` does not exist still returns `SQL_ERROR` and frees the environment (no ENV handle); stderr retains the message.
- `config_failure_does_not_poison_a_later_env` - allocate an env under a missing config (stored `IM002`), then allocate a second env under a valid mock config that spawns; the first env still reports `IM002` and the second is usable (per-environment state, unchanged success path).

### Environment attribute (`sdk/src/odbc/ffi/env.rs` tests)

- `set_env_attr_version_on_config_failed_env_succeeds_locally` - `SQL_ATTR_ODBC_VERSION` returns `SQL_SUCCESS`, `env.odbc_version` holds the value, and no request is sent (no sidecar).
- `set_env_attr_invalid_version_on_config_failed_env_is_hy024` - a value other than `SQL_OV_ODBC2`/`SQL_OV_ODBC3` is `HY024`, unchanged.
- `set_env_attr_unknown_attribute_on_config_failed_env_is_hy092` - any other attribute is `HY092`, unchanged.
- `set_env_attr_version_on_valid_env_still_round_trips` - the existing successful mock round trip is unchanged (may reuse the existing test).

The required tests set `SQL_ATTR_ODBC_VERSION` before allocating a DBC. Setting
it *after* a host-only DBC is allocated on a config-failed env is not settled
by the frozen design; the existing connections-empty `HY010` gate is retained
as-is and is not asserted here (architect can confirm; see handoff).

### DBC allocation and teardown (`sdk/src/odbc/ffi/allocation.rs` / `handles` tests)

- `alloc_handle_dbc_on_config_failed_env_is_host_only` - `SQLAllocHandle(DBC)` is `SQL_SUCCESS`; the DBC has `connected = false` and no sidecar connection id; the env's connection set contains it.
- `alloc_handle_stmt_on_config_failed_dbc_is_08003` - statement allocation is `SQL_ERROR`/`08003`, unchanged.
- `alloc_handle_desc_on_config_failed_dbc_is_08003` - descriptor allocation is `SQL_ERROR`/`08003`, unchanged.
- `free_handle_env_with_live_config_failed_dbc_is_hy010` - the parent/child rule is unchanged.
- `free_handle_dbc_on_config_failed_env_succeeds_without_sidecar` - `SQLFreeHandle(DBC)` is `SQL_SUCCESS`, removes the child, and sends nothing (no sidecar exists); the subsequent ENV free is `SQL_SUCCESS`.

### Connect paths (`sdk/src/odbc/ffi/connection.rs` tests)

- `connect_config_failed_dbc_returns_im002` - `SQLConnect` with a non-empty DSN is `SQL_ERROR`, DBC diag record 1 is `IM002` with the stored message and native 0, and `connected` stays false.
- `connect_config_failed_dbc_returns_im001` - the same for an unusable configuration; state `IM001`.
- `connectw_config_failed_dbc_returns_im002` - the wide `SQLConnectW` path returns the same `IM002` on the DBC.
- `driver_connect_config_failed_dbc_returns_im002` - ANSI `SQLDriverConnect` with a non-empty input returns `SQL_ERROR`/`IM002`.
- `driver_connectw_config_failed_dbc_returns_im001` - wide `SQLDriverConnectW` returns `SQL_ERROR`/`IM001`.
- `connect_empty_server_on_config_failed_dbc_returns_stored_state` - `SQLConnect` with an empty `ServerName` reports the stored state (`IM001` when unusable), not the entrypoint's empty-DSN `IM002`; the frozen "on such a DBC return the stored SQLSTATE" rule places the config check first.
- `driver_connect_empty_string_on_config_failed_dbc_is_im002` - an empty input reports `IM002`, not `08001`; this is the frozen precedence rule.
- `driver_connect_argument_error_precedes_config_failure` - a negative `StringLength1` still yields `HY090`, not `IM001`/`IM002`; argument validation is unchanged and runs first.
- `config_failed_dbc_has_no_record_before_connect` - a freshly allocated DBC under a config-failed env has no diagnostic record (`SQLGetDiagRec` is `SQL_NO_DATA`); the record is produced by the failed connect.
- `repeated_connect_on_config_failed_dbc_is_idempotent` - every failed attempt returns the same state and message and leaves the DBC disconnected.
- `config_failure_precedes_dsn_resolution` - with a resolvable `DSN=` seeded under `FLEX_ODBC_ODBCINI_ROOT`, the connect still returns the stored config state and no sidecar request is made (resolution is not consulted).

### Diagnostics (`sdk/src/odbc/ffi/diagnostics.rs` tests)

- `get_diag_rec_reads_config_failure` - record 1 returns the state and message; record 2 is `SQL_NO_DATA`.
- `get_diag_recw_reads_config_failure` - the wide form returns `IM002` as UTF-16 and the same message text.

## Required ABI tests

One line per test, in `sdk/abi-tests/tests/connect.rs`. Each test takes
`CONFIG_ENV_LOCK`, sets `FLEX_ODBC_CONFIG`, and removes it on drop so a panic
does not leak the process-global variable. The mock sidecar is deliberately not
configured, which proves no sidecar is spawned for a config failure.

- `config_missing_file_surfaces_im002_on_connect` - `FLEX_ODBC_CONFIG` names a missing file; ENV alloc, `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION)` and DBC alloc all return `SQL_SUCCESS`; `SQLDriverConnect` and `SQLConnect` return `SQL_ERROR`; `SQLGetDiagRec(DBC, 1)` returns `IM002` and a non-empty message; free DBC and ENV return `SQL_SUCCESS`.
- `config_invalid_property_surfaces_im001_on_connect` - an existing file missing `protocol.type`; the same sequence returns `IM001` and a message naming `protocol.type`.
- `config_unsupported_transport_surfaces_im001_on_connect` - `ipc.mode=socket`; the same sequence returns `IM001`.
- `config_missing_file_surfaces_im002_through_wide_diag` - the missing-file case read with `SQLGetDiagRecW` returns `IM002` as UTF-16 and a non-empty wide message.
- `config_invalid_property_surfaces_im001_through_wide_diag` - the invalid-property case read with `SQLGetDiagRecW` returns `IM001`.
- `config_failure_precedes_empty_connection_string` - an empty `SQLDriverConnect` input on the missing-config DBC is `IM002`, and on the invalid-config DBC is `IM001`; neither is `08001`.
- `config_failed_handles_free_without_a_sidecar` - the DBC and ENV from a config-failed env free with `SQL_SUCCESS` (covered by the two tests above; kept explicit because the design promises no sidecar request).
- `valid_config_success_path_unchanged` - the existing `allocates_sets_env_attr_and_frees_through_the_dll` ABI test stays unchanged and green against the mock; no duplicate success-path test is added.

## Reference-derived expected outcomes

There is no capture. These are the reference-derived outcomes the tests pin.

| Call | Condition | Return | SQLSTATE | Match |
| --- | --- | --- | --- | --- |
| `SQLAllocHandle(ENV)` | config missing or unusable | `SQL_SUCCESS`, non-null handle | none (must not post `IM001`/`IM002`) | reference |
| `SQLSetEnvAttr(ODBC_VERSION)` | config-failed ENV | `SQL_SUCCESS` | none | reference |
| `SQLAllocHandle(DBC)` | config-failed ENV | `SQL_SUCCESS`, host-only DBC | none | reference |
| `SQLConnect`/`SQLConnectW` | config missing | `SQL_ERROR` | `IM002` | reference-derived |
| `SQLDriverConnect`/`SQLDriverConnectW` | config missing, including an empty input | `SQL_ERROR` | `IM002` | reference-derived |
| `SQLConnect`/`SQLConnectW` | config present but unusable | `SQL_ERROR` | `IM001` | reference-derived |
| `SQLDriverConnect`/`SQLDriverConnectW` | config present but unusable, including an empty input | `SQL_ERROR` | `IM001` | reference-derived |
| `SQLGetDiagRec`/`SQLGetDiagRecW(DBC, 1)` | after a failed connect | `SQL_SUCCESS` | stored state | reference |
| `SQLGetDiagRec`/`SQLGetDiagRecW(DBC, 2)` | after a failed connect | `SQL_NO_DATA` | none | reference |
| `SQLAllocHandle(STMT/DESC)` | config-failed DBC | `SQL_ERROR` | `08003` | unchanged |
| `SQLFreeHandle(DBC/ENV)` | config-failed | `SQL_SUCCESS` | none | unchanged |

## Error precedence (frozen ordering)

*Amended by ADR 0034:* driver-key resolution precedes step 3, and step 3
applies only when the resolved key is the default key; see "Amendment —
per-connection driver-key resolution (ADR 0034)" below. The default-key order
and outcomes below are unchanged.

In each connect entrypoint, in order:

1. Handle validation: a stale, bogus, or wrong-type handle is
   `SQL_INVALID_HANDLE` (unchanged).
2. Argument decoding: an invalid length/buffer is `HY090` (unchanged; the
   frozen design does not move the config check ahead of argument validation).
3. Stored config failure on the DBC's environment: `SQL_ERROR` with the stored
   SQLSTATE and message, before DSN resolution, before the empty-input checks,
   and before any sidecar request. This precedes `SQLConnect`'s empty
   `ServerName` `IM002` and `SQLDriverConnect`'s empty-connection-string
   `08001`.
4. Reconnect-while-open `08002` (cannot occur on a config-failed DBC, which is
   never connected; unchanged for a normal DBC).
5. Empty-input check: `SQLDriverConnect` empty string -> `08001` (unchanged;
   only reached when there is no stored config failure).
6. DSN resolution and the sidecar `connect` request (unchanged).

The successful-discovery path keeps steps 1-6 exactly as they are today.

## Amendment — per-connection driver-key resolution (ADR 0034)

Task: `multi-driver-key-config`. This section is additive and amends the
config-failure order in "Frozen design (architect)" item 5 and "Error
precedence (frozen ordering)" for connections that resolve to a non-default
ODBCINST.INI driver key. It does not change the stored `IM002`/`IM001` states,
the mapping table, the diagnostics, or the observable behavior for a DBC whose
connection resolves to the default `flex-odbc` key. No `ScenarioDefinition`,
`test-data` baseline, `REQUIRED_SCENARIOS`, or `PENDING_REPLAY` entry is added.

ADR 0034 decision 5 and `docs/test-specs/phase-10/multi-driver-key.md`
(Part 5, "Conflicts / pending") amend the frozen rule "the four connect
entrypoints report the stored SQLSTATE before DSN resolution or any request":

1. The connect path resolves the connection's driver key first, from the
   explicit `DRIVER=` value or the resolved DSN's `Driver=` value (which may
   read ODBC.INI for a `DSN=`), per ADR 0034 decision 1 and phase-10 Part 1.
2. If the resolved key is the default `flex-odbc` key, the stored default
   config failure is reported exactly as frozen above: `SQL_ERROR` with the
   stored SQLSTATE and message, before the already-open `08002` and
   empty-input checks, and before any sidecar request. An empty connection
   string and an empty `SQLConnect` `ServerName` resolve to the default key,
   so a config-failed default environment still reports the stored failure for
   them (unchanged).
3. If the resolved key is non-default, the stored default config failure is
   skipped and the connect proceeds to the resolved key's session (which may
   itself fail with its own `IM002`/`IM001`/`08001`/`HY000` on the connecting
   DBC, per phase-10 Part 5). The already-open `08002` check applies to every
   connect.
4. `SQLConnect`/`SQLConnectW`'s `report_config_failure` and `plan_connect`'s
   `connect_precheck_error` move after driver-key resolution (or take the
   resolved key), so a host-only default environment with a valid second key
   can connect via `SQLDriverConnect` and the Test button.

The amended order in each connect entrypoint is:

1. Handle validation: `SQL_INVALID_HANDLE` (unchanged).
2. Argument decoding: `HY090` (unchanged).
3. Driver-key resolution from the connection string or its DSN (may read
   ODBC.INI for a `DSN=`).
4. Stored default config failure, only when the resolved key is the default
   key: `SQL_ERROR` with the stored SQLSTATE and message, before `08002`,
   before the empty-input checks, and before any sidecar request.
5. Reconnect-while-open `08002` (every connect; unchanged for a normal DBC).
6. Empty-input check: `SQLDriverConnect` empty string -> `08001` (unchanged;
   only reached when there is no stored default config failure for the
   resolved default key).
7. Resolved-key session establishment and the sidecar `connect` request
   (phase-10 Parts 2-5).

The existing phase-6 tests and expectations stay valid: every test in this
spec uses a DBC whose connection resolves to the default key (or an empty
input), so the stored failure is still reported first. The phase-6 test
`config_failure_precedes_dsn_resolution` keeps its observable expectation (the
stored state is returned and no sidecar request is made) for a DSN that
resolves to the default key; the driver-key resolution now reads ODBC.INI
before the stored failure is consulted, and a DSN whose `Driver=` is a
non-default key skips the stored failure (phase-10). A new phase-10 test
covers the non-default case
(`connect_config_failed_default_env_with_a_valid_second_key_connects`).

## Reference mapping, not a capture

No SQL Server capture can produce this behavior: the baseline runs through
`odbc32.dll` and the SQL Server driver, and the Driver Manager owns DSN lookup
and loads its own driver. A config failure inside `flex_odbc.dll` therefore has
no captured oracle. Consequences, per the frozen design:

- No `ScenarioDefinition` under `tools/sqlserver-baseline/Scenarios/`.
- No `test-data/expected/function-baselines.json` entry and no
  `function-baselines.csv` change.
- No `REQUIRED_SCENARIOS` change in `test-harness/src/function_baselines.rs`.
- No `PENDING_REPLAY` change in `test-harness/src/function_baseline_replay.rs`.
- No `DriverApi` method or replay-runner call is added.

This is a coverage gap, not a reference/capture conflict.

## Replay plan

- `DriverApi` methods needed: none.
- Replay test location and scenario filter: unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Scenario outcomes: none; the scenario set is untouched, so
  `every_flex_portable_scenario_is_replayed_or_pending`,
  `pending_entries_name_real_flex_portable_scenarios`, and
  `replayable_scenarios_are_the_expected_set` stay green.
- Assertions: none (no captured steps). The oracle is the reference-derived
  unit and ABI tests above.

## Out of scope / deferred

- **Driver Manager observation.** Only a direct-FFI caller is covered. The DM
  is not provisioned; whether `odbc32.dll` surfaces the driver's `IM002`/
  `IM001` record (or substitutes its own `IM004`, because it calls
  `SQLAllocHandle(SQL_HANDLE_ENV)` itself) is untested and deferred. The task
  note "Confirm whether the DM or only a direct caller observes the record" is
  answered here as: only the direct caller is tested.
- **DSN-level `ODBC.INI` overrides.** Still deferred for the reason in
  `docs/archive/odbcinst-config-plan.md`; this change only moves where an existing
  config failure is reported.
- **Setup/installer DLL registration.** Unchanged and out of scope.
- **Successful-path behavior.** No byte changes; the existing success tests are
  the regression. Spawn/handshake failures after a valid load keep `SQL_ERROR`
  and stderr, and `SQLSetEnvAttr`, `SQLAllocHandle(DBC)`/`(STMT)`/`(DESC)`,
  `SQLFreeHandle`, `SQLDisconnect`, and the diagnostics functions are otherwise
  unchanged.

## Conflicts / pending

- Appendix A names `IM002` "Data source name not found and no default driver
  specified", while the `SQLConnect` and `SQLDriverConnect` pages say "Data
  source not found and no default driver specified". This is a wording
  difference between reference pages, not a behavioral conflict. The spec uses
  the function-page wording and the SQLSTATE `IM002` unchanged.
- `IM001` is defined as "Driver does not support this function". Using it for a
  configuration that is present but unusable (for example an unsupported
  `protocol.type`) is the architect's frozen mapping, not a captured or
  reference-defined config-specific state. The config error message on the
  record carries the cause.
- No capture exists to conflict with, so there is nothing to escalate.

## DM observation (task 6-dm-config-failure-diagnostic)

Task: `6-dm-config-failure-diagnostic`. This section is additive. It supersedes
only the "Driver Manager observation" deferral in "Out of scope / deferred"
above; the frozen direct-FFI contract, its `IM002`/`IM001` states, mapping
table, precedence, and every expectation table above are unchanged. No
`ScenarioDefinition`, `test-data` baseline, `REQUIRED_SCENARIOS`, or
`PENDING_REPLAY` entry is added. There is no SQL Server capture for this
behavior; the oracle is a live Windows `odbc32.dll` observation.

### Reference (fetched once for this section)

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17

### Reference digest (DM observation)

Verbatim from the pages above. The Returns, argument, and SQLSTATE material in
the frozen section above still applies; this digest adds the DM-side rules and
the states the observation may see.

#### Appendix A: SQLSTATE class rule

> The character string value returned for an SQLSTATE consists of a two-character class value followed by a three-character subclass value. A class value of "01" indicates a warning and is accompanied by a return code of SQL\_SUCCESS\_WITH\_INFO. Class values other than "01," except for the class "IM," indicate an error and are accompanied by a return value of SQL\_ERROR. The class "IM" is specific to warnings and errors that derive from the implementation of ODBC itself. The subclass value "000" in any class indicates that there is no subclass for that SQLSTATE. The assignment of class and subclass values is defined by SQL-92.

#### Appendix A: driver-connect and DM error codes

| SQLSTATE | Error | Can be returned from |
| --- | --- | --- |
| IM001 | Driver does not support this function | All ODBC functions except:**SQLAllocHandle** **SQLDataSources** **SQLDrivers** **SQLFreeHandle** **SQLGetFunctions** |
| IM002 | Data source name not found and no default driver specified | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| IM003 | Specified driver could not be loaded | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| IM004 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_ENV failed | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| IM005 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_DBC failed | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| IM006 | Driver's **SQLSetConnectAttr** failed | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |

#### SQLConnect

##### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

##### Diagnostics

> When **SQLConnect** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The following table lists the SQLSTATE values typically returned by **SQLConnect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| IM001 | Driver does not support this function | (DM) The driver specified by the data source name does not support the function. |
| IM002 | Data source not found and no default driver specified | (DM) The data source name specified in the argument *ServerName* was not found in the system information, nor was there a default driver specification. |
| IM003 | Specified driver could not be connected to | (DM) The driver listed in the data source specification in system information was not found or could not be connected to for some other reason. |
| IM004 | Driver's SQLAllocHandle on SQL\_HANDLE\_ENV failed | (DM) During **SQLConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with a *HandleType* of SQL\_HANDLE\_ENV and the driver returned an error. |
| IM005 | Driver's SQLAllocHandle on SQL\_HANDLE\_DBC failed | (DM) During **SQLConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with a *HandleType* of SQL\_HANDLE\_DBC and the driver returned an error. |
| IM006 | Driver's SQLSetConnectAttr failed | During **SQLConnect**, the Driver Manager called the driver's **SQLSetConnectAttr** function and the driver returned an error. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |

##### Arguments

*ConnectionHandle* [Input] Connection handle.

*ServerName* [Input] Data source name. The data might be located on the same computer as the program, or on another computer somewhere on a network. For information about how an application chooses a data source, see [Choosing a Data Source or Driver](../develop-app/choosing-a-data-source-or-driver).

*NameLength1* [Input] Length of \**ServerName* in characters.

*UserName* [Input] User identifier.

*NameLength2* [Input] Length of \**UserName* in characters.

*Authentication* [Input] Authentication string (typically the password).

*NameLength3* [Input] Length of \**Authentication* in characters.

##### Comments (Driver Manager driver-load sequence)

> The Driver Manager does not connect to a driver until the application calls a function (**SQLConnect**, **SQLDriverConnect**, or **SQLBrowseConnect**) to connect to the driver. Until that point, the Driver Manager works with its own handles and manages connection information. When the application calls a connection function, the Driver Manager checks whether a driver is currently connected to for the specified *ConnectionHandle*:
>
> - If a driver is not connected to, the Driver Manager connects to the driver and calls **SQLAllocHandle** with a *HandleType* of SQL\_HANDLE\_ENV, **SQLAllocHandle** with a *HandleType* of SQL\_HANDLE\_DBC, **SQLSetConnectAttr** (if the application specified any connection attributes), and the connection function in the driver. The Driver Manager returns SQLSTATE IM006 (Driver's **SQLSetConnectOption** failed) and SQL\_SUCCESS\_WITH\_INFO for the connection function if the driver returned an error for **SQLSetConnectAttr**. For more information, see [Connecting to a Data Source or Driver](../develop-app/connecting-to-a-data-source-or-driver).

##### Driver Manager Guidelines (data source not found)

> If the data source name cannot be found or *ServerName* is a null pointer, and the default data source specification does not exist, the Driver Manager returns SQL\_ERROR with SQLSTATE IM002 (Data source name not found and no default driver specified).

#### SQLDriverConnect

##### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

##### Diagnostics

> When **SQLDriverConnect** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with an *fHandleType* of SQL\_HANDLE\_DBC and an *hHandle* of *ConnectionHandle*. The following table lists the SQLSTATE values commonly returned by **SQLDriverConnect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the specified data source name does not support the function. |
| IM002 | Data source not found and no default driver specified | (DM) The data source name specified in the connection string (*InConnectionString*) was not found in the system information, and there was no default driver specification. (DM) ODBC data source and default driver information could not be found in the system information. |
| IM003 | Specified driver could not be loaded | (DM) The driver listed in the data source specification in the system information or specified by the **DRIVER** keyword was not found or could not be loaded for some other reason. |
| IM004 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_ENV failed | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with an *fHandleType* of SQL\_HANDLE\_ENV and the driver returned an error. |
| IM005 | Driver's **SQLAllocHandle** on SQL\_HANDLE\_DBC failed. | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLAllocHandle** function with an *fHandleType* of SQL\_HANDLE\_DBC and the driver returned an error. |
| IM006 | Driver's **SQLSetConnectAttr** failed | (DM) During **SQLDriverConnect**, the Driver Manager called the driver's **SQLSetConnectAttr** function and the driver returned an error. |
| IM007 | No data source or driver specified; dialog prohibited | No data source name or driver was specified in the connection string, and *DriverCompletion* was SQL\_DRIVER\_NOPROMPT. |

##### Arguments

*InConnectionString* [Input] A full connection string (see the syntax in "Comments"), a partial connection string, or an empty string.

*StringLength1* [Input] Length of \**InConnectionString*, in characters if the string is Unicode, or bytes if string is ANSI or DBCS.

*OutConnectionString* [Output] Pointer to a buffer for the completed connection string. Upon successful connection to the target data source, this buffer contains the completed connection string. Applications should allocate at least 1,024 characters for this buffer.

If *OutConnectionString* is NULL, *StringLength2Ptr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *OutConnectionString*.

*BufferLength* [Input] Length of the \**OutConnectionString* buffer, in characters.

*StringLength2Ptr* [Output] Pointer to a buffer in which to return the total number of characters (excluding the null-termination character) available to return in \**OutConnectionString*. If the number of characters available to return is greater than or equal to *BufferLength*, the completed connection string in \**OutConnectionString* is truncated to *BufferLength* minus the length of a null-termination character.

*DriverCompletion* [Input] Flag that indicates whether the Driver Manager or driver must prompt for more connection information:

SQL\_DRIVER\_PROMPT, SQL\_DRIVER\_COMPLETE, SQL\_DRIVER\_COMPLETE\_REQUIRED, or SQL\_DRIVER\_NOPROMPT.

##### Driver Manager Guidelines (driver selection and IM002)

> Using the connection string it has constructed, the Driver Manager determines which driver to use, connects to that driver, and passes the connection string it has constructed to the driver; for more information about the interaction of the Driver Manager and the driver, see the "Comments" section in [SQLConnect Function](sqlconnect-function). If the connection string does not contain the **DRIVER** keyword, the Driver Manager determines which driver to use as follows:
>
> 4. If the data source is not found and the Default data source is not found, the Driver Manager returns SQL\_ERROR with SQLSTATE IM002 (Data source not found and no default driver specified).

### What is observed, and what is not frozen

The DM resolves the driver from its own registered driver key and the
registered DSN, loads `flex_odbc.dll`, and calls the driver's environment,
connection, and connect entrypoints. The host's `DriverConfig::load()` runs
during the driver's environment allocation and reads the default `flex-odbc`
key before any DSN or `DRIVER=` identity is visible. The test seam
`FLEX_ODBC_ODBCINST_ROOT` (a registry path relative to `HKCU`) redirects only
that host-side lookup; the DM still resolves the real HKLM driver and HKCU DSN.
A set base with no driver subkey is `NotFound`, not a fallback to HKLM.

The frozen host contract is the oracle for everything the host does: the
driver returns `SQL_SUCCESS` with a non-null handle for
`SQLAllocHandle(SQL_HANDLE_ENV)` and `SQLAllocHandle(SQL_HANDLE_DBC)`, and the
four connect entrypoints return `SQL_ERROR` with `IM002` (configuration
absent) or `IM001` (configuration present but unusable). What the DM does with
that driver record is the deliverable of this task and is not known in
advance.

The DM may:

- pass the driver's record through, in which case the DBC chain contains
  `IM002` or `IM001` and the host message; or
- substitute a DM state such as `IM003`, `IM004`, `IM005`, `IM006`, or another
  state.

Both are legitimate observations. The observation therefore does not freeze a
DM SQLSTATE. It records the full chain and classifies it:

- **pass-through**: at least one observed record has the expected host state
  (`IM002` for `missing`, `IM001` for `unusable`);
- **dm-substituted**: records were observed and none has the expected host
  state;
- **unobserved**: neither the DBC chain nor the ENV fallback returned a record.

The observation reads the DBC chain first and, when it is empty, reads the ENV
chain, where the DM may hold a driver-init failure; each printed record carries
its handle (`DBC` or `ENV`). The classification is state-based and does not
claim provenance. The record number, state, native error, and message are
printed verbatim so the deferred entry can distinguish a DM `IM002` from the
host's `IM002` by its message. An `unobserved` chain is recorded and does not
fail the run.

### Setup and shapes

The healthy DM provisioning is a precondition and is never modified or
removed: HKLM `ODBCINST.INI\flex-odbc` with `Driver`/`Setup` pointing at the
staged release DLLs, `SidecarCommand` at the staged debug sidecar, and
`ProtocolType=protobuf`; HKCU `ODBC.INI\<dsn>` with `DSN` and
`Driver=flex-odbc`. The existing healthy lifecycle and query coverage run
first, in a separate harness process, with `FLEX_ODBC_ODBCINST_ROOT`
explicitly cleared so an inherited value cannot redirect that run.

Two shapes are observed, each in its own harness process:

1. **missing**: `FLEX_ODBC_ODBCINST_ROOT` names an HKCU-relative path with no
   `flex-odbc` subkey (the path may not exist). The host's
   `DriverConfig::load()` yields `NotFound`, so the stored host state is
   `IM002`.
2. **unusable**: `FLEX_ODBC_ODBCINST_ROOT` names an HKCU-relative path whose
   `flex-odbc` subkey exists with a `SidecarCommand` value and
   `ProtocolType=carrier-pigeon`. The host loads the configuration and the
   environment-allocation validation records the unsupported `protocol.type`
   row of the frozen mapping table, `IM001`, without spawning a sidecar.

The script creates only missing scratch keys under a unique run-id root (for
example `HKCU:\SOFTWARE\FlexOdbcTests\DmConfigFailure\<run-id>\...`) and
removes exactly what it created. For `missing`, no `flex-odbc` subkey is
created. For `unusable`, only the scratch `flex-odbc` subkey and its two
values are created. The pre-existing HKLM driver key, `ODBC Drivers` value,
and HKCU test DSN are untouched.

### Observation cases (one line each)

- `dm_config_missing_connect_w` - missing shape; `SQLConnectW` returns
  `SQL_ERROR`; the diagnostic chain (DBC, else ENV) is recorded and classified,
  possibly empty; teardown succeeds.
- `dm_config_missing_driver_connect_w` - missing shape;
  `SQLDriverConnectW` with `DSN=<dsn>;` and `SQL_DRIVER_NOPROMPT` returns
  `SQL_ERROR`; the diagnostic chain (DBC, else ENV) is recorded and classified,
  possibly empty; teardown succeeds.
- `dm_config_unusable_connect_w` - unusable shape; the same `SQLConnectW`
  assertions with expected host state `IM001`.
- `dm_config_unusable_driver_connect_w` - unusable shape; the same
  `SQLDriverConnectW` assertions with expected host state `IM001`.

Each case uses a fresh ENV/DBC pair so one failed connect does not perturb the
next. ANSI `SQLConnect`/`SQLDriverConnect` are not observed here; the existing
DM tier's Unicode-first path is the observation surface.

### Expected outcomes

| Call | Condition | Return | Diagnostic | Asserted |
| --- | --- | --- | --- | --- |
| `SQLAllocHandle(ENV)` | both shapes | `SQL_SUCCESS`, non-null handle | none | precondition |
| `SQLSetEnvAttr(ODBC_VERSION, SQL_OV_ODBC3)` | both shapes | `SQL_SUCCESS` | none | precondition |
| `SQLAllocHandle(DBC)` | both shapes | `SQL_SUCCESS`, non-null handle | none | precondition |
| `SQLConnectW` | missing | `SQL_ERROR` | chain recorded from DBC, else ENV; may be empty; first state not pinned | yes |
| `SQLDriverConnectW` | missing, `SQL_DRIVER_NOPROMPT` | `SQL_ERROR` | chain recorded from DBC, else ENV; may be empty; first state not pinned | yes |
| `SQLConnectW` | unusable | `SQL_ERROR` | chain recorded from DBC, else ENV; may be empty; first state not pinned | yes |
| `SQLDriverConnectW` | unusable, `SQL_DRIVER_NOPROMPT` | `SQL_ERROR` | chain recorded from DBC, else ENV; may be empty; first state not pinned | yes |
| `SQLGetDiagRecW(DBC, 1..n)`; if empty, `(ENV, 1..n)` | after a failed connect | `SQL_SUCCESS` per record, `SQL_NO_DATA` at the end | records printed and classified; zero records is `unobserved` | yes |
| `SQLFreeHandle(DBC)` | after the failed connect | `SQL_SUCCESS` | none | teardown |
| `SQLFreeHandle(ENV)` | after the DBC free | `SQL_SUCCESS` | none | teardown |
| `SQLDisconnect` | never connected | not called | none | no |

The expected host state (`IM002` or `IM001`) is the classification baseline,
not a required DM record. A `dm-substituted` chain is a valid observation and
a passing run, and an empty chain on both handles is recorded as `unobserved`
rather than failing. The run fails on: connect success (or
`SQL_SUCCESS_WITH_INFO`/`SQL_NO_DATA`), a diagnostics read error, a failed
alloc/set-attr/free, or an unset `FLEX_ODBC_ODBCINST_ROOT`
(the harness must not silently observe the healthy HKLM key).

### Harness acceptance and printed record

For each case the harness must:

1. Read `FLEX_ODBC_ODBCINST_ROOT`; if it is unset or empty in this mode, print
   `FAIL` with a clear message and exit nonzero before allocating.
2. Allocate ENV, set `SQL_ATTR_ODBC_VERSION` to `SQL_OV_ODBC3`, and allocate
   DBC; each must succeed.
3. Call the connect entrypoint; it must return `SQL_ERROR`.
4. Read `SQLGetDiagRecW` records 1, 2, ... until `SQL_NO_DATA` on the DBC;
   when that chain is empty, read the ENV chain the same way. Print each
   record's handle, number, `SQLSTATE`, native error, and message; zero
   records on both handles is allowed.
5. Print one machine-readable summary line with the shape, entrypoint,
   expected host state, record count, and classification
   (`pass-through`/`dm-substituted`/`unobserved`), then a `PASS` line for the
   case.
6. Free the DBC and the ENV; both must succeed. Do not call `SQLDisconnect`
   because the connection was never opened.

The exact wording of the summary and `PASS` lines is the coder's; the fields
above are required so `scripts/test-dm.ps1` can apply its `-RequireRun`
`PASS`/`SKIP` policy and the observation can be copied to `docs/archive/deferred.md`.

### Surfaces the coder changes

- `test-harness/src/main.rs`: add an opt-in
  `--dm-config-failure <missing|unusable>` modifier. It requires `--dm` and
  `--dsn`; an unknown shape is a usage error listing `missing|unusable`; the
  existing `--dm` conflicts with `--library`, `--dll`, `--sidecar`,
  `--replay`, and `--queries` still apply. The no-modifier `--dm` lifecycle
  and query path stays byte-identical. Update `usage()`.
- `test-harness/src/dm.rs` (or a `dm/` submodule): add the observation run.
  Reuse the existing `DriverManager`, `DiagnosticRecord`, `Cleanup`, `skip`,
  and `report_*` helpers. Do not create or delete registry keys in Rust; the
  script provisions them. Do not run query coverage or a sidecar.
- `test-harness/tests/dm_cli.rs`: hermetic argument-validation tests, with no
  `odbc32.dll` load and no registry access: the modifier requires `--dm`,
  requires `--dsn`, rejects an unknown shape, conflicts with the driver modes,
  `--sidecar`, `--replay`, and `--queries`, and leaves plain `--dm` unchanged.
- `scripts/test-dm.ps1`: after the healthy lifecycle/query invocation in
  `Invoke-Lifecycle`, provision the two scratch shapes under a unique HKCU
  run-id root, set `FLEX_ODBC_ODBCINST_ROOT` for each harness invocation and
  clear it afterward, apply the existing skip/`PASS`/exit-code policy, and
  remove exactly what it created in the existing `finally` (including
  `-VerifyCleanup`). The healthy invocation keeps the override unset.
  `scripts/test.ps1` stays hermetic and
  DM-free. Running the observations by default keeps the
  `dm-tier` gate green without a workflow edit.
- `docs/archive/deferred.md`: update the existing 2026-12-06 "The DM path for a
  config-failure diagnostic is untested" entry (do not add a duplicate) with
  the observed chains: date, command, shape, entrypoint, each record's
  state/native/message, classification, and teardown result. State that the
  record order/state is recorded output, not a frozen host expectation, and
  that the direct-FFI `IM002`/`IM001` contract is unchanged. If the provisioned
  run is unavailable locally, record the exact command and leave the entry
  open for the `ABI tests` confirmation.
- No changes to `sdk/`, `proto/`, `samples/`, `tools/sqlserver-baseline/`,
  `test-data/expected/`, `REQUIRED_SCENARIOS`, `PENDING_REPLAY`, or any
  direct-FFI expectation.

### Replay plan

- `DriverApi` methods needed: none.
- Replay test location and scenario filter: unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Scenario outcomes: none. The scenario set is untouched, so
  `every_flex_portable_scenario_is_replayed_or_pending`,
  `pending_entries_name_real_flex_portable_scenarios`, and
  `replayable_scenarios_are_the_expected_set` stay green.
- Assertions: none (no captured steps). The oracle is the live DM observation
  above; the harness acceptance is assert-only-on-certain-facts.

### Conflicts / pending

- No capture exists, so there is no reference/capture conflict to escalate.
- The reference does not say whether `odbc32.dll` passes a driver's connect
  `IM002`/`IM001` through or substitutes a DM state. It lists both the
  pass-through states and the DM states (`IM003`-`IM006`) as legal from these
  entrypoints, so the observation accepts either and records it.
- If the observed DM chain contradicts the frozen direct-FFI contract (for
  example the DM never surfaces the host record, or connect unexpectedly
  succeeds), record the deviation in `docs/archive/deferred.md`; do not change the
  direct-FFI `IM002`/`IM001` states to match an unverified substitution. The
  architect decides any follow-up.

### Observation status (2026-12-08)

The harness mode and the script provisioning landed in `2606dca`. The local
session that added them could not execute `scripts/test-dm.ps1` (script and
registry execution require approval), so no chain is recorded here yet. The
CI `ABI tests` job runs
`.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` on every
code-bearing pull request (the `dm-tier` gate depends on that job) and prints
the four chains; copy them into the 2026-12-06 `docs/archive/deferred.md` entry when
the job log is available. The chain and its pass-through vs
dm-substituted classification are recorded output, not a frozen expectation.

### Observation status (2026-12-11)

The first provisioned run (PR #249, task `6-dm-config-failure-diagnostic`)
showed an empty DBC diagnostic chain, so the harness now falls back to the ENV
chain and accepts an empty chain on both handles as `unobserved` (`a25a99f0`).
The queue architect session that owns
`6-dm-config-failure-provisioned-run` still cannot execute
`scripts/test-dm.ps1`: it is medium-integrity with no HKLM driver key, and
script and registry execution are approval-blocked. That task's change is
documentation-only, so `changes` reports `docs_only=true` and the `ABI tests`
job and the `dm-tier` gate are skipped on its own pull request. The
authoritative confirming run is the most recent code-bearing `ABI tests` job:
PR #435,
https://github.com/flex-connect/flex-odbc/actions/runs/48861140547/job/150255099671,
which ran `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` on
`windows-latest`. The 2026-12-06 `docs/archive/deferred.md` entry carries the run link
and stays open until the four chains are copied from the job log.
