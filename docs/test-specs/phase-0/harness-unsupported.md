# Harness `--allow-unsupported` and query-only `--case` (Phase 0)

This spec covers task `0-unsupported-flag`: the harness CLI switches for starter
sidecars and for query bisection. It is harness infrastructure, not an ODBC
entrypoint. There is no SQL Server capture, no baseline scenario, no
`ScenarioDefinition`, and no `REQUIRED_SCENARIOS` change. Nothing under
`tools/sqlserver-baseline/` or `test-data/expected/` changes.

## Normative sources

- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §1, §3, §4,
  §8.
- `docs/adr/grill-notes/0015-0017-grill-notes.md`: "Acceptance bar and unattributed
  `HYC00`", "CLI consolidation", "Migration and compatibility".
- `HelloResponse.unimplemented_functions` is already additive in
  `proto/driver.proto` (field 13, `repeated string`); the SDK already records it
  on the environment (`Environment::unimplemented_functions()`). This task
  consumes it; it changes no wire field and no host ODBC behavior.
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetfunctions-function?view=sql-server-ver17
  (fetched once; digest below). `SQLGetFunctions` stays host-owned: the
  declaration list is a backend capability, never a driver-support bitmap.

## Reference digest

Verbatim from the page above.

### Summary and arguments

> **SQLGetFunctions** returns information about whether a driver supports a
> specific ODBC function. This function is implemented in the Driver Manager; it
> can also be implemented in drivers. If a driver implements **SQLGetFunctions**,
> the Driver Manager calls the function in the driver. Otherwise, it executes
> the function itself.

> *SupportedPtr* [Output] If *FunctionId* identifies a single ODBC function,
> *SupportedPtr* points to a single SQLUSMALLINT value that is SQL\_TRUE if the
> specified function is supported by the driver, and SQL\_FALSE if it is not
> supported.

### Returns

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### Diagnostics

> When **SQLGetFunctions** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
> associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
> *HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The
> following table lists the SQLSTATE values commonly returned by
> **SQLGetFunctions** and explains each one in the context of this function; the
> notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
> Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
> unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) **SQLGetFunctions** was called before **SQLConnect**, **SQLBrowseConnect**, or **SQLDriverConnect**. (DM) **SQLBrowseConnect** was called for the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before **SQLBrowseConnect** returned SQL\_SUCCESS\_WITH\_INFO or SQL\_SUCCESS. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *ConnectionHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY095 | Function type out of range | (DM) An invalid *FunctionId* value was specified. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |

### Comments

> **SQLGetFunctions** always returns that **SQLGetFunctions**, **SQLDataSources**,
> and **SQLDrivers** are supported. It does this because these functions are
> implemented in the Driver Manager.

Applicable rule: the reference reports *driver* support. A starter backend's
`HYC00` is a data-source limitation on one sidecar call, not a change to the
driver's support bitmap. `SQLGetFunctions` therefore stays host-owned and is
not a skippable function (see the attribution table).

## CLI contract

```text
flex-odbc-test-harness [--library | --dll <path>]
    [--sidecar <command>]... [--allow-unsupported]
    [--replay] [--queries] [--parameters] [--case <name>]...
```

### `--case <name>`

- Repeatable; each occurrence takes one exact case name.
- Query-only: valid only when `--queries` is present. Any other combination
  (`--case` alone, with `--replay`, or with only `--parameters`) is a usage
  error naming `--case` and `--queries`.
- Filters `query_baselines::query_cases()` by exact, case-sensitive name. The
  selected cases keep fixture order regardless of argument order; a repeated
  name selects the case once.
- Every name must exist. Unknown names are an error listing each unmatched name
  in argument order; nothing runs.
- Filtered runs are bisection only, not CI acceptance. Scripts forward
  `--case` only to query-bearing invocations.

### `--allow-unsupported`

- Opt-in. With no replayed function wave (`--replay` absent) it is accepted and
  has no effect.
- When a function wave runs, the declared list for each sidecar is the last
  `HelloResponse.unimplemented_functions` read from that sidecar's own hello
  reply. Never a checked-in manifest, never a harness environment variable.
- The harness reads the hello reply on its own channel to the same started
  sidecar, so `--library` and `--dll` modes use the identical path; the in-process
  CSV server has no separate channel and is strict by construction.
- A sidecar whose declaration list is empty is strict. `--allow-unsupported`
  against it is an error for that sidecar before any of its waves (including the
  lifecycle) run:
  `sidecar <command> declares no unimplemented functions; --allow-unsupported is legal only for a starter`
  (the in-process server names itself `in-process CSV server`). The error fails
  the run; other sidecars in the same invocation keep their own result.
- A starter is identified only by a non-empty declaration list, never by a
  sidecar name or command.

## Skip rule

Scenario-level: a replayed scenario is skipped only when its **first failing
step** satisfies all of:

1. the baseline expects the step to succeed: captured `returnCode` is
   `SQL_SUCCESS` (0) or `SQL_SUCCESS_WITH_INFO` (1);
2. the step's `call` is on the sidecar's declared list, compared exactly and
   case-sensitively;
3. the live call returned `SQL_ERROR` (-1) with SQLSTATE exactly `HYC00` or
   `IM001` (case-sensitive, five characters);
4. the call is sidecar-attributed per the classification below.

`call_attribution(call)` is a pure, exhaustive classifier. An unlisted name is
`HostLocal` by default; a new replay call must be classified deliberately.

| Attribution | Calls |
| --- | --- |
| `Sidecar` (eligible) | `SQLPrepare`, `SQLDescribeParam`, `SQLTables`, `SQLColumns`, `SQLPrimaryKeys`, `SQLForeignKeys`, `SQLStatistics`, `SQLSpecialColumns`, `SQLProcedures`, `SQLProcedureColumns`, `SQLTablePrivileges`, `SQLColumnPrivileges`, `SQLSetStmtAttr`, `SQLGetStmtAttr`, `SQLSetConnectAttr`, `SQLGetConnectAttr` |
| `HostPreRoundTrip` (ineligible) | `SQLDriverConnect`, `SQLConnect`, `SQLExecDirect`, `SQLExecDirectW`, `SQLExecute`, `SQLFetch`, `SQLFetchScroll`, `SQLExtendedFetch`, `SQLMoreResults`, `SQLGetInfo` |
| `HostLocal` (ineligible, default) | every other call, for example `SQLGetData`, `SQLBindCol`, `SQLBindParameter`, `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, `SQLRowCount`, `SQLGetFunctions`, `SQLGetTypeInfo`, `SQLNativeSql`, `SQLAllocHandle`, `SQLFreeHandle`, `SQLSetEnvAttr`, `SQLDisconnect`, `SQLFreeStmt`, `SQLCloseCursor`, `SQLNumParams`, `SQLParamData`, `SQLPutData`, the descriptor calls, and the diagnostics calls |

The two ineligible classes are the attribution mechanism: a `Sidecar` call is a
pure forward whose failure SQLSTATE comes from the sidecar reply, while a
`HostLocal` call never crosses the wire and a `HostPreRoundTrip` call can
generate `HYC00`/`IM001` in the host before or around the request (bound-value
conversion in `SQLExecDirect`/`SQLExecute`/`SQLFetch`, unusable-configuration
`IM001` in the connect entrypoints, unsupported driver-specific `InfoType` in
`SQLGetInfo`). `SQLGetFunctions` and `SQLGetTypeInfo` are host-owned per the
reference digest and can never be attributed.

Everything else fails, never skips: a wrong value, wrong SQLSTATE, wrong return
code, a wrong matched message, a failure on a step the baseline expects to fail,
and a declared function's `HYC00` on an ineligible call. An undeclared
function's `HYC00` fails even with the flag.

## Coverage and stales

- The harness records every declared function's observed skip count and every
  call name it exercised.
- After the function wave for a sidecar, each declared function must have at
  least one observed skip. A declared function with none is a **stale
  declaration** and fails the run, named individually:
  `stale declaration: <function> was declared unimplemented but kept working`
  or `stale declaration: <function> was declared unimplemented but no replayed scenario exercises it`.
- A printed coverage table lists one row per declared function:
  `COVERAGE  <function>  not implemented (<n> skipped)`,
  `COVERAGE  <function>  implemented` (exercised but never failed, the stale
  "kept working" case), or `COVERAGE  <function>  not exercised` (the stale
  "no scenario" case). Rows are sorted by function name. The table is printed
  only when `--allow-unsupported` is in effect and the sidecar declared at least
  one function.

## Output contract

`PASS`, `FAIL`, and `PEND` lines are unchanged. Additions, only when
`--allow-unsupported` is in effect and the sidecar declared functions:

```text
SKIP  <scenario>
      <function> returned <SQLSTATE>; declared unimplemented by the sidecar
```

and the replay summary line gains a skipped count:

```text
      <passed> passed, <skipped> skipped, <pending> pending, <failed> failed
```

With no declarations and no flag, output and behavior are byte-for-byte
unchanged (no `SKIP` line, no coverage table, no skipped count).

## Mock control contract (`test-harness/src/bin/mock_sidecar.rs`)

- `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS` remains the comma-separated hello
  advertisement (trimmed, empty entries dropped). Default unset: the mock
  implements everything and advertises nothing.
- The same list also makes the mock answer a request whose ODBC function is on
  the list with `SQL_ERROR`/`HYC00`, before its normal handling. The mapping is
  by request: the catalog names to their `get_*` request, `SQLDescribeParam` to
  `describe_param`, `SQLPrepare` to `prepare`, `SQLExecDirect`/`SQLExecDirectW`
  to `exec_direct`, `SQLExecute` to `execute`, `SQLGetInfo` to `get_info`,
  `SQLSetStmtAttr`/`SQLGetStmtAttr` and `SQLSetConnectAttr`/`SQLGetConnectAttr`
  to the matching scope's `set_attribute`/`get_attribute`, `SQLFetch` to
  `fetch`, `SQLMoreResults` to `more_results`, `SQLCloseCursor` to `free_cursor`.
  A name with no request (for example `SQLGetData`) is advertised only; it has
  no request to fail. The existing `MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE`
  controls are unchanged and are not reused for this.
- No new mock control is added: the IM001 rule is covered by the pure predicate
  test, not end-to-end.

## Script forwarding contract (`scripts/`)

- `scripts/test.ps1` and `scripts/sample-conformance.ps1` gain opt-in
  `-AllowUnsupported` (switch) and `-Case <name>` (`[string[]]`, repeatable)
  parameters. Defaults leave every invocation unchanged.
- `-AllowUnsupported` is forwarded as `--allow-unsupported` only to harness
  invocations that run `--replay` against a starter sidecar (C#/Rust). It is
  never sent to the mock, the Java sample, or the in-process CSV server, and is
  not sent when the invocation has no `--replay`.
- `-Case` values are forwarded as repeated `--case <name>` only to
  query-bearing invocations (those that include `--queries`).
- `scripts/sample-conformance.ps1 -SelfTest` gains two cheap forwarding probes
  using the existing mock and the shared `Invoke-SampleHarness`:
  `-ExtraArgs @('--case', '<name>')` without `--queries` must exit non-zero with
  a message naming `--case` and `--queries`, and
  `-ExtraArgs @('--replay', '--allow-unsupported')` against the strict mock
  must exit non-zero with the strict-sidecar message. Either proves the value
  reached the harness without running a wave.

## Internal harness contract

`test-harness/src/function_baseline_replay.rs` exposes, for the fixture:

```rust
pub enum CallAttribution { HostLocal, HostPreRoundTrip, Sidecar }
pub fn call_attribution(call: &str) -> CallAttribution;
pub fn baseline_expects_success(return_code: i16) -> bool;
pub fn skip_for_unsupported(
    declared: &[String],
    call: &str,
    expects_success: bool,
    return_code: i16,
    sql_state: Option<&str>,
) -> bool;

pub struct ReplayOptions<'a> { pub allow_unsupported: bool, pub declared: &'a [String] }
pub struct Skipped { pub name: String, pub call: String, pub sql_state: String }
pub struct ReplaySummary {
    pub passed: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub pending: Vec<(String, String)>,
    pub skipped: Vec<Skipped>,
    pub exercised: std::collections::BTreeSet<String>,
}
pub fn replay_document_with(driver: &dyn DriverApi, document: &BaselineDocument,
    options: &ReplayOptions<'_>) -> ReplaySummary;
```

`replay_document` keeps its signature and delegates with skips disabled, so the
existing SDK tests are unchanged. Scenario replay reports the first failing
step's call and SQLSTATE so the summary can classify it.

## Test cases

All end-to-end cases are in `test-harness/tests/grpc_conformance.rs`, use the
existing `run_cli`/`CARGO_BIN_EXE_flex-odbc-test-harness` pattern, and share a
`run_cli_with_env` helper that removes `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS`,
`MOCK_SIDECAR_MODE`, and `MOCK_SIDECAR_SQLSTATE` before applying overrides.

| Test id | Assertion |
| --- | --- |
| `cli_case_selects_one_query_case` | `--library --queries --case <first case name>` succeeds with exactly one `PASS  <name>` query line and a query summary `1 passed, 0 failed`; with two names passed in reverse order, both pass and their `PASS` lines stay in fixture order. |
| `cli_unknown_case_is_an_error_naming_it` | `--library --queries --case no-such-case` exits non-zero; output names `no-such-case` and says it is unknown; no query tier output runs. |
| `cli_case_requires_the_query_wave` | `--library --case <name>` and `--library --replay --case <name>` both exit non-zero naming `--case` and `--queries`; `--library --queries --case <name>` succeeds. |
| `cli_allow_unsupported_requires_a_replayed_function_wave` | `--library --allow-unsupported` succeeds. `--library --replay --allow-unsupported` (in-process CSV server, strict) exits non-zero with `declares no unimplemented functions` and names `--allow-unsupported`. |
| `cli_allow_unsupported_rejects_a_strict_sidecar` | `--library --sidecar "<mock>" --replay --allow-unsupported` with no declaration exits non-zero before the wave; output contains `declares no unimplemented functions` and `--allow-unsupported`. |
| `cli_declared_function_hyc00_skips_and_reports_coverage` | `--library --sidecar "<mock>" --replay --allow-unsupported` with `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS=SQLColumns` exits zero; prints at least one `SKIP  ` with `SQLColumns` and `HYC00`, `COVERAGE  SQLColumns  not implemented`, and a summary containing ` skipped,` and `0 failed`. |
| `cli_declared_host_local_function_is_stale` | Same run with `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS=SQLGetData` exits non-zero; `SQLGetData` is host-local, keeps working, and is named by `stale declaration`; output contains `COVERAGE  SQLGetData  implemented` and no `SKIP  `. |
| `cli_stale_declaration_for_an_unexercised_function_fails` | Same run with `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS=SQLSetConnectAttr` exits non-zero; output contains `stale declaration`, `SQLSetConnectAttr`, and `COVERAGE  SQLSetConnectAttr  not exercised`. |
| `cli_undeclared_hyc00_fails_even_with_the_flag` | `--library --sidecar "<mock>" --replay --allow-unsupported` with `MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS=SQLColumns`, `MOCK_SIDECAR_MODE=exec-fail`, `MOCK_SIDECAR_SQLSTATE=HYC00` exits non-zero: `SKIP  sql_columns_table` is present, `SQLExecDirect returned` is absent (an undeclared `HYC00` never skips), and at least one `FAIL  ` scenario line is printed. |
| `skip_predicate_attribution_and_state` | Pure unit test: `call_attribution` returns `Sidecar` for `SQLColumns`, `SQLPrepare`, `SQLSetStmtAttr`; `HostLocal` for `SQLGetData`, `SQLBindCol`, `SQLGetFunctions`, `SQLGetTypeInfo`; `HostPreRoundTrip` for `SQLExecDirect`, `SQLExecute`, `SQLFetch`, `SQLGetInfo`, `SQLDriverConnect`. `baseline_expects_success` is true for 0/1 and false otherwise. `skip_for_unsupported` is true only for declared `SQLColumns` + success expectation + `SQL_ERROR` + `HYC00` or `IM001`; false for undeclared, for `SQLGetData`/`SQLExecDirect` declarations, for a baseline failure expectation, for `SQL_SUCCESS`, for `HY000`, for no SQLSTATE, and for lower-case `hyc00`. |

## Expected outcomes

| Invocation | Declarations | Result |
|---|---|---|
| `--replay --allow-unsupported`, strict sidecar | empty | error for that sidecar, no wave |
| `--replay --allow-unsupported`, mock | `SQLColumns` | success, SQLColumns scenarios skipped, coverage row `not implemented` |
| `--replay --allow-unsupported`, mock | `SQLGetData` | failure, stale declaration, coverage row `implemented` |
| `--replay --allow-unsupported`, mock | `SQLSetConnectAttr` | failure, stale declaration, coverage row `not exercised` |
| `--replay --allow-unsupported`, mock, `exec-fail`/`HYC00` | `SQLColumns` | failure: declared SQLColumns skips, undeclared SQLExecDirect fails |
| `--replay` (no flag), any | any | unchanged: no skip, no coverage, no skipped count |
| `--queries --case <name>` | n/a | exactly the selected cases, fixture order |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: this is harness infrastructure
  with no captured ODBC behavior.
- Replay/portability classification: not applicable; every new test is a
  host-only CLI/SDK conformance test.
- The existing `grpc_function_replay_runs_against_the_server`,
  `cli_lifecycle_and_query_waves_pass`, and
  `cli_starts_each_sidecar_once_over_grpc` keep their assertions: with no
  declarations and no flag the output is unchanged.

## Acceptance commands

```powershell
cargo test -q -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1
```

Red before implementation: the binary rejects `--allow-unsupported` and
`--case` as unknown arguments, and the new tests do not compile until the
public predicate and summary items exist. After implementation:

```powershell
cargo test -q -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test sidecar_capabilities -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test function_baseline_replay -- --test-threads=1
```

## Conflicts / pending

- None. The reference decides `SQLGetFunctions` (host-owned driver support); the
  ADRs decide the declared-list, skip, stale, and CLI rules. No capture is
  involved, so no deviation is recorded in `docs/archive/deferred.md`.
- The `--dll` end-to-end path is not pinned by this fixture because the test
  target does not build `flex_odbc.dll`; the hello read is transport-level and
  shared by both modes, and `scripts/sample-conformance.ps1` exercises it with
  `--dll` once forwarding lands.
