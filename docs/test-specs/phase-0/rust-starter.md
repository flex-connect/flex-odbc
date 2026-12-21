# Rust starter (Phase 0)

Task `0-rust-starter`, branch `feat/rust-starter`. This is a sample-and-CI
reduction, not a new ODBC entrypoint. There is no SQL Server capture, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no `PENDING_REPLAY` entry,
and nothing under `tools/sqlserver-baseline/` or `test-data/expected/` changes.
The Rust sample is cut to the existing `customer_types` all-types query and the
200 KB `longvarchar_200kb` query (added by `longvarchar-200kb-fixture`) plus an
`HYC00` default, except `prepare`/`describe_param`, which the harness lifecycle
tier probes and the starter retains. Its gaps are advertised through
`HelloResponse.unimplemented_functions`. The query texts are exported as
`pub const CUSTOMER_TYPES_SQL` and `pub const LONGVARCHAR_200KB_SQL` so the
sample and the harness tests share them.

## Normative sources

- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §1, §3, §4,
  §6, §8.
- `docs/test-specs/phase-0/harness-unsupported.md` (the harness contract that
  consumes the declaration; `--case` filters `query_baselines::query_cases()`
  only).
- `proto/driver.proto:116` — `repeated string unimplemented_functions = 13`
  (ADR 0015), already additive.
- `.claude/rules/odbc-behavior.md` — `SQLGetFunctions` is host-local and
  reports driver support from `sdk/src/odbc/functions.rs`.
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetfunctions-function?view=sql-server-ver17
  (fetched once).
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17
  (fetched once).

## Reference digest

Verbatim from the two pages above. Do not paraphrase.

### SQLGetFunctions — Summary and arguments

> **SQLGetFunctions** returns information about whether a driver supports a
> specific ODBC function. This function is implemented in the Driver Manager; it
> can also be implemented in drivers. If a driver implements **SQLGetFunctions**,
> the Driver Manager calls the function in the driver. Otherwise, it executes
> the function itself.

> *SupportedPtr* [Output] If *FunctionId* identifies a single ODBC function,
> *SupportedPtr* points to a single SQLUSMALLINT value that is SQL\_TRUE if the
> specified function is supported by the driver, and SQL\_FALSE if it is not
> supported.

### SQLGetFunctions — Returns

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLGetFunctions — Diagnostics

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

### SQLGetFunctions — Comments

> **SQLGetFunctions** always returns that **SQLGetFunctions**, **SQLDataSources**,
> and **SQLDrivers** are supported. It does this because these functions are
> implemented in the Driver Manager.

Applicable rule: the reference reports *driver* support. A starter's `HYC00` is
a data-source limitation on one sidecar call, not a change to the driver's
support bitmap. `SQLGetFunctions` therefore stays host-owned and is never a
skippable function; the declaration list is a backend capability, never a
driver-support bitmap.

### Appendix A — SQLSTATE classes

> The character string value returned for an SQLSTATE consists of a two-character
> class value followed by a three-character subclass value. A class value of "01"
> indicates a warning and is accompanied by a return code of SQL\_SUCCESS\_WITH\_INFO.
> Class values other than "01," except for the class "IM," indicate an error and
> are accompanied by a return value of SQL\_ERROR. The class "IM" is specific to
> warnings and errors that derive from the implementation of ODBC itself. The
> subclass value "000" in any class indicates that there is no subclass for that
> SQLSTATE. The assignment of class and subclass values is defined by SQL-92.

| SQLSTATE | Error | Can be returned from |
| --- | --- | --- |
| HYC00 | Optional feature not implemented | **SQLBindCol** **SQLBindParameter** **SQLBulkOperations** **SQLColAttribute** **SQLColumnPrivileges** **SQLColumns** **SQLDriverConnect** **SQLEndTran** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLFetch** **SQLFetchScroll** **SQLForeignKeys** **SQLGetConnectAttr** **SQLGetData** **SQLGetEnvAttr** **SQLGetInfo** **SQLGetStmtAttr** **SQLGetTypeInfo** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLSetConnectAttr** **SQLSetEnvAttr** **SQLSetPos** **SQLSetStmtAttr** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
| IM001 | Driver does not support this function | All ODBC functions except: **SQLAllocHandle** **SQLDataSources** **SQLDrivers** **SQLFreeHandle** **SQLGetFunctions** |

Applicable rule: `HYC00` means "optional feature not implemented" and is a
driver-returnable error for the data calls above. `IM001` is the Driver
Manager's "Driver does not support this function" classification. ADR 0015 §6
requires a starter to answer `HYC00`, **never** `IM001`; the sample has no
Driver Manager to produce `IM001`, and the host's own `IM001` paths (unusable
configuration) are not the backend's.

## Surviving behavior

| Surface | Behavior after the reduction |
|---|---|
| `hello` | No `supports_normalized_sql` field (removed; field 12 reserved, ADR 0017 §7 stage 2; see "Normalized-only starter catalogs"); every other capability bit is unchanged, including `supports_static_cursor`/`supports_bookmarks`; `unimplemented_functions` is the exact list below. The advertised static/bookmark support is honored by the static `exec_direct` path. |
| `alloc_env`, `set_env_attr`, `free_env` | Unchanged (success). |
| `alloc_connect`, `connect`, `disconnect`, `free_connect` | Unchanged; the connection set and connected flag survive. |
| `auth_config`, `refresh_auth`, `cancel` | Unchanged (not ODBC entrypoints; routing survives). |
| `get_info` `SQL_DBMS_NAME` (17) | `"flex-odbc CSV sample"` (unchanged). |
| `get_info` `SQL_DBMS_VER` (18) | `"0.1.0"` (unchanged). |
| `get_info` any other type | `SQL_ERROR`/`HYC00` with a diagnostic (unchanged). |
| `exec_direct` of the `customer_types` SQL | Success; 7-column `Result` and a `Page` of 2 rows, then `fetch` serves pages until `has_more = false`. |
| `exec_direct` of the `customer_types` SQL with `static_cursor = true` (host sets it for `SQL_ATTR_CURSOR_TYPE = SQL_CURSOR_STATIC`) | Static initial page with `first_row` and `row_count` (the retained total) set; truth rows are truncated to `row_limit` when nonzero, then the static page is taken (`cursor.truncate(row_limit)` then `try_take_static_page(max_rows, 0, total, ...)`). With `row_limit = 3`, `row_count = 3` and pages are 2 + 1 rows, then stop. The default forward path (`static_cursor = false`, `row_limit = 0`) is unchanged. |
| `exec_direct` of any other text | `SQL_ERROR`/`HYC00` with a diagnostic (today it is `HY000` "unknown query"). |
| `prepare` | Success for any text; records the `?` markers. Kept because the lifecycle tier probes it. |
| `describe_param` | One record per `?` marker: `SQL_VARCHAR`, size `10 * n`, 0 decimals, `SQL_NULLABLE`; a number past the marker count is `SQL_ERROR`/`07009`. The marker count matches the host's `SQLNumParams` scan (`sdk/src/odbc/parameters.rs`): a `?` inside a (possibly nested) `/* */` block comment, a string or quoted/bracketed identifier, or a `--` line comment is excluded, `]]` escapes a bracket identifier, and an unterminated construct swallows the rest. Kept because the lifecycle tier probes it. |
| `execute` | `SQL_ERROR`/`HYC00` with a diagnostic (the reduced starter never executes prepared text; the lifecycle never probes it). |
| `fetch` with an open `customer_types` cursor | Next page; success, `has_more` according to `PagePolicy`. |
| `fetch` with no cursor | `SQL_ERROR`/`HYC00` with a diagnostic. |
| `get_tables`, `get_columns`, `get_primary_keys`, `get_foreign_keys`, `get_statistics`, `get_special_columns`, `get_procedures`, `get_procedure_columns`, `get_table_privileges`, `get_column_privileges` | `SQL_ERROR`/`HYC00` with a diagnostic (today they return catalog rows). |
| `set_attribute`, `get_attribute`, `set_connection_attribute`, `get_connection_attribute` | `SQL_ERROR`/`HYC00` with a diagnostic for every forwarded id (host-owned ids never reach the sidecar). |
| `set_pos` | `SQL_ERROR`/`HYC00` (existing trait default). |
| `free_stmt`, `free_cursor` | Success; release state. These are cleanup, not optional features, and the host's close/free paths send them. |
| `more_results` | Success/no-data (no batch). |

### In-process SDK tests

The in-process default server is the Rust sample's `CsvBackend`
(`start_csv_server`, `test-harness/src/grpc_conformance.rs:283`), so every
in-process test that expects a query or a full replay breaks with the starter.
The coder has no choice here; this is the complete inventory.

The sample exports its query texts so the literals cannot drift:

```rust
// samples/rust-sample/src/lib.rs, re-exported by the crate
pub const CUSTOMER_TYPES_SQL: &str = "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id";
pub const LONGVARCHAR_200KB_SQL: &str =
    "select cast(repeat(cast('a' as varchar(max)), 200000) as text) as long_text";
```

The `CUSTOMER_TYPES_SQL` value equals the `customer_types` `# query:` line in
`test-data/expected/customers.csv`; `LONGVARCHAR_200KB_SQL` is the
host-normalized form of the `longvarchar_200kb` `# query:` line in
`test-data/expected/longvarchar_200kb.csv`. The sample's matcher and unit tests
and the harness tests below (`use flex_odbc_rust_sample::CUSTOMER_TYPES_SQL`,
`use flex_odbc_rust_sample::LONGVARCHAR_200KB_SQL`) all use them instead of a
second literal.

| Test | Required change |
|---|---|
| `grpc_lifecycle_and_free_env_close` (`tests/grpc_conformance.rs`) | Execute `CUSTOMER_TYPES_SQL` instead of `select customer_id from customers order by customer_id`; the test only needs a successful query whose column 1 converts to non-NULL text. |
| `grpc_query_tier_matches_the_captured_baselines` | Select the `customer_types` and `longvarchar_200kb` entries from `query_baselines::query_cases()` and assert two passing outcomes. |
| `grpc_function_replay_runs_against_the_server` | Rewrite (not delete) as `grpc_starter_transport_contract`: hello's exact 14-name `unimplemented_functions`; non-fixture `SQLExecDirect` and `SQLTables` are `SQL_ERROR`/`HYC00` with diagnostics. |
| `cli_lifecycle_and_query_waves_pass` | Drop `--replay`; run `--library --queries --case customer_types --case longvarchar_200kb` and keep the lifecycle + `PASS  customer_types` + `PASS  longvarchar_200kb` + `2 passed, 0 failed` assertions. |
| `cli_case_selects_one_query_case` | Run against the mock sidecar (`mock_sidecar()` + `run_cli_with_env`) so two passing cases prove selection and fixture-order preservation. |
| `cli_case_requires_the_query_wave` | Pin the case name to `customer_types` explicitly instead of `cases[0]`. |
| `cli_allow_unsupported_requires_a_replayed_function_wave` | Keep only the inert half (`--library --allow-unsupported` succeeds and runs the lifecycle). The strict half moves to `cli_allow_unsupported_rejects_a_strict_sidecar`, which already asserts the mock's `declares no unimplemented functions`; do not duplicate it. |
| `tests/grpc_idle_reuse.rs` (all six tests) | `const QUERY: &str = flex_odbc_rust_sample::CUSTOMER_TYPES_SQL;`. |
| `grpc_conformance.rs` module doc (`test-harness/src/grpc_conformance.rs:8-11`) | Describe the CSV session as the Rust starter's `RequestRouter`/`CsvBackend`: the two fixture queries plus the declared `HYC00` gaps, not the "unchanged" sample. |

In-process `--replay` coverage after this amendment: **none**. The full
function golden coverage is carried by the mock-based
`test-harness/tests/function_baseline_replay.rs`, and the CLI/sidecar replay
path by `cli_starts_each_sidecar_once_over_grpc` (explicit mock sidecar with
`--sidecar ... --replay --queries`, unchanged). Full query coverage stays in
`test-harness/tests/query_baseline_replay.rs` against the mock. Do not keep an
in-process replay tier or add a skip-enabled one (C1).

### Why `prepare` and `describe_param` survive

`run_ok_path` (`test-harness/src/lib.rs:6811-6844`) runs on every sidecar in the
base invocation and again before the query tier
(`test-harness/src/grpc_conformance.rs:1074`). It unconditionally prepares
`select customer_id from customers where customer_id = ? and name = ?` and
expects SQL_SUCCESS, then expects `SQLDescribeParam(1)` =
`(SQL_VARCHAR, 10, 0, SQL_NULLABLE)`, `(2)` size 20, and `(3)`
`SQL_ERROR`/`07009`. A starter returning `HYC00` from either fails the lifecycle
itself (observed against the reduced starter:
`SQLPrepare with markers returned -1 (expected success)`). `execute` of a
prepared statement is never probed and stays `HYC00`.

## Declared `unimplemented_functions` (exact)

The declared list names only the #530 classifier's `Sidecar` calls that the
starter declines; `SQLPrepare` and `SQLDescribeParam` are sidecar-attributed but
are retained for the lifecycle probe, so they are not declared. The list must
never name a `HostLocal` or `HostPreRoundTrip` call (`SQLExecDirect`,
`SQLExecute`, `SQLFetch`, `SQLGetInfo`, the connect entrypoints); the harness
names such a declaration stale.

Exactly these 14 strings, lexicographically sorted (order is not semantically
significant; the test pins it for determinism). No wide (`...W`) names: the
declaration names are the ANSI call names in the classifier.

```text
SQLColumnPrivileges
SQLColumns
SQLForeignKeys
SQLGetConnectAttr
SQLGetStmtAttr
SQLPrimaryKeys
SQLProcedureColumns
SQLProcedures
SQLSetConnectAttr
SQLSetStmtAttr
SQLSpecialColumns
SQLStatistics
SQLTablePrivileges
SQLTables
```

`SQLGetFunctions` is not declarable (host-owned, per the reference digest).

## Normalized-only starter catalogs (task `0-starters-normalized`)

Task `0-starters-normalized` (Phase 0) makes the starter sample adopt a
normalized-only query catalog under ADR 0017 §2/§3/§7. This task adds no
capture and no driver behavior: no `ScenarioDefinition`, no `REQUIRED_SCENARIOS`
entry, no `PENDING_REPLAY` entry, and nothing under `tools/sqlserver-baseline/`
or `test-data/expected/` changes. The host normalizer and its wire wiring are
already in place; the sample no longer advertises a capability bit and keys its
one catalog on the normalized text.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17

### Reference digest

Re-fetched once for this task (page `updated_at` 2026-08-24) and identical to
the digest in `docs/test-specs/phase-0/sql-normalization.md`, which this section
reuses **by pointer** for the full sixteen-row SQLSTATE table and the argument
rules. The statements it relies on, verbatim:

- **Summary.** SQLNativeSql returns the SQL string as modified by the driver.
  SQLNativeSql does not execute the SQL statement.
- **Returns.** SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or
  SQL_INVALID_HANDLE.
- *InStatementText* [Input] SQL text string to be translated.

The reference leaves the transformation to the driver ("as modified by the
driver") and defines no normalization mapping, so ADR 0017 §2/§3 is the
normative source for the catalog text. This task adds no entrypoint argument and
no SQLSTATE.

### Catalog rule (normative)

1. **No capability bit.** The starter `hello` reply no longer carries
   `supports_normalized_sql` (`samples/rust-sample/src/view/response_factory.rs`);
   field 12 is reserved by ADR 0017 §7 stage 2 and the host normalizes
   unconditionally. Every other capability bit (`supports_cancel`,
   `supports_auth_material`, `supports_auth_config`, `supports_static_cursor`,
   `supports_bookmarks`, `supports_auth_refresh`, `supports_output_parameters`,
   `supports_integrated_auth`, `supports_set_pos`) stays unchanged.
2. **Exactly two catalog keys.** The catalog stores the host normalizer's ANSI
   output for the `customer_types` and `longvarchar_200kb` query-tier cases,
   exactly:

   ```text
   select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id
   select cast(repeat(cast('a' as varchar(max)), 200000) as text) as long_text
   ```

   Those values are already the exported `CUSTOMER_TYPES_SQL` and
   `LONGVARCHAR_200KB_SQL` and are host normalizer fixed points. There is no
   raw T-SQL key, no dual catalog, no mode selection, and no raw-to-normalized
   fallback: a miss is a miss.
3. **The sample-local `QueryNormalizer` is a comparison fold only.** The
   whitespace-collapse + lowercase fold in `samples/rust-sample/src/model/query_normalizer.rs`
   is the same role the mock's `normalize_sql` plays under the exact-catalog rule.
   It is **not** the host normalizer and must never transform T-SQL; it only
   folds both sides so casing and spacing do not affect an exact-text match.
   The catalog stores the normalized text.
4. **No T-SQL handling in the sample.** A T-SQL-only spelling that reaches the
   backend unnormalized does not match the catalog and is `SQL_ERROR`/`HYC00`
   with a diagnostic. Examples: a plain `TOP` (`select top 6 ...`), a bracketed
   identifier (`select [customer_id], ...`), and an ODBC `{ fn ... }` escape.
   The host normalizes unconditionally, so it makes the query tier receive
   normalized text (see the "Host wiring" section of
   `docs/test-specs/phase-0/sql-normalization.md`); the sample adds no T-SQL
   handling.

### Exact unit tests

| Test id | Location | Assertion |
|---|---|---|
| `hello_declares_the_starter_gaps` | `samples/rust-sample/src/controller/mod.rs` tests | The routed hello has no `supports_normalized_sql` field (removed; field 12 reserved), so the old `assert!(!hello.supports_normalized_sql)` is deleted; the exact 14-name `unimplemented_functions` and every other capability bit are unchanged. |
| `exec_direct_matches_only_the_normalized_catalog` | `samples/rust-sample/src/backend/csv_backend.rs` tests | `exec_direct` of `CUSTOMER_TYPES_SQL` (one of the normalized keys) returns success with the 7 columns and first page; the raw T-SQL variant `select top 6 customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id` reaching the backend unchanged is `!success`, `sql_state == "HYC00"`, with a non-empty diagnostic (never `IM001`, never `HY000`). The bracketed-identifier and `{ fn ... }` spellings are `HYC00` the same way. |

### Expected outcomes

| Check | Sample | Expected |
|---|---|---|
| hello capability | Rust starter | no `supports_normalized_sql` field (field 12 reserved); every other bit unchanged |
| `exec_direct` of the normalized keys | Rust starter | `SQL_SUCCESS`; the `customer_types` 7-column first page and the `longvarchar_200kb` 1-column first page |
| raw T-SQL spelling at the backend | Rust starter | `SQL_ERROR`/`HYC00` with a diagnostic |
| query tier (normalization unconditional) | Rust starter via the host | host sends the normalized text; `PASS  customer_types` and `PASS  longvarchar_200kb` |

### Replay plan

- `DriverApi` methods needed: none new.
- Replay test location and scenario filter: none. No `ScenarioDefinition` is
  added or changed, so `replay`/`portability` do not apply (`n/a`), the golden
  set is unchanged, and no capture is involved.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: not applicable (`step_matches` is not used).

### Conflicts / pending

- No capture conflict and no reference ambiguity: no SQL Server capture is
  involved, the reference leaves the transformation to the driver, and
  ADR 0017 §2/§3 is the sole normative source for the catalog text. No
  `docs/deferred.md` entry is needed.
- The capability bit was removed by `0-drop-normalized-capability`
  (ADR 0017 §7 stage 2): the starter sets no `supports_normalized_sql` field and
  field 12 is reserved.

## CI and script contract

### `.github/actions/sample-conformance/action.yml`

Add two optional inputs; the defaults reproduce today's strict behavior:

```yaml
inputs:
  sidecar-prefix: { ... existing ... }
  sidecar-path:   { ... existing ... }
  allow-unsupported:
    description: Run the reduced starter tier (no function-replay wave).
    required: false
    default: 'false'
  case:
    description: Comma-separated query case names for the query tier.
    required: false
    default: ''
```

The composite run step exports them (`ALLOW_UNSUPPORTED`, `CASES`), maps
`ALLOW_UNSUPPORTED -eq 'true'` to `-AllowUnsupported:$allow`, splits `CASES` on
commas (trim, drop empty) into `-Case`, and forwards both to
`scripts/sample-conformance.ps1`. With the defaults it passes neither switch.

Only `.github/workflows/ci.yml` job `samples_rust` (name `Rust sample`, the
required check — keep the key and name stable) sets them:

```yaml
        with:
          sidecar-path: 'target\debug\rust-sidecar.exe'
          allow-unsupported: 'true'
          case: 'customer_types,longvarchar_200kb'
```

`samples_java` keeps its current `with:` block. `samples_csharp` now mirrors the
Rust starter inputs (`allow-unsupported: 'true'` and `case: 'customer_types,longvarchar_200kb'`)
after the phase-0 C# starter reduction; the job key and name stay unchanged.

### `scripts/sample-conformance.ps1`

- The base invocation (the `--dll` lifecycle) stays first and unchanged.
- Starter mode is selected by `-AllowUnsupported` (the action's
  `allow-unsupported` input; the flag is the starter-tier switch). In starter
  mode the second invocation is query-only:
  `@('--queries') + repeated @('--case', <name>)`, defaulting the case list to
  `customer_types` and `longvarchar_200kb` when `-Case` is empty. It sends no `--replay` and no
  `--allow-unsupported` (without `--replay` the flag is accepted and has no
  effect; see the harness contract).
- Non-starter mode is today's path (`--replay --queries --parameters` plus the
  Java exclusion for `--allow-unsupported`), unchanged.
- `-SelfTest` gains one starter-mode probe (the coder's guard): run the
  starter path against the strict mock with `-Case customer_types,longvarchar_200kb`;
  require exit 0, `PASS  customer_types` and `PASS  longvarchar_200kb` lines, and no
  `declares no unimplemented functions` line. The strict message would appear
  if the script forwarded `--replay --allow-unsupported`, so the probe pins
  both the query-bearing selection and the dropped replay wave.

### `scripts/test.ps1`

The cross-implementation matrix stops sending the function-replay wave to the
reduced Rust starter in both `--sidecar` and in-process invocations. C# and Java
keep their replay waves. There is no in-process replay left: the full mock
replay is carried by the harness tests (`function_baseline_replay.rs` and
`cli_starts_each_sidecar_once_over_grpc`), which the suite runs.

- Parallel `Invoke-HarnessMatrix`: replace the two Rust replay jobs
  (`replay-rust`, `dll-replay-rust`) with query-only jobs,
  `@('--library', '--queries') + $rustCaseArgs` and
  `@('--dll', $Dll, '--queries') + $rustCaseArgs`, where `$rustCaseArgs` is the
  caller's `-Case` when non-empty and `@('--case', 'customer_types', '--case', 'longvarchar_200kb')` otherwise.
  Neither sends `--replay`, `--parameters`, or `--allow-unsupported`.
- The in-process server is the starter too, so `in-process-replay`
  (`@('--library', '--replay', '--queries', '--parameters')`) becomes
  `in-process-query`: `@('--library', '--queries') + $rustCaseArgs`. Keep the
  `in-process-lifecycle` job (`--library`, no tiers).
- Sequential branch: the Rust sample (index 0) runs
  `@('--queries') + $rustCaseArgs`; the C# and Java samples keep
  `--replay --queries --parameters`; the DLL-against-Rust block is
  `@('--queries') + $rustCaseArgs`; the sequential in-process replay
  (`cargo run ... --library --replay --queries --parameters`) likewise becomes
  `cargo run ... --library --queries --case customer_types --case longvarchar_200kb`, and the
  `cargo run ... --library` lifecycle stays.
- The lifecycle jobs (`lifecycle-*`, `library-lifecycle`) are unchanged.
- No `--parameters` for the reduced starter: see C2.

## Test cases the coder must add

All are sample unit tests except the script probe and the C4 in-process test
changes. `test_support::backend()` and `connected()` already build a
fixture-backed backend.

| Test id | Location | Assertion |
|---|---|---|
| `hello_declares_the_starter_gaps` | `samples/rust-sample/src/controller/mod.rs` tests (or `view/response_factory.rs` tests) | The routed `HelloResponse.unimplemented_functions` equals the exact 14-name list above; the hello has no `supports_normalized_sql` field (removed; field 12 reserved; see "Normalized-only starter catalogs") and the other capability bits (including static/bookmarks) are unchanged. |
| `customer_types_result_matches_the_query_baseline` | `samples/rust-sample/src/backend/csv_backend.rs` tests | `exec_direct` of `CUSTOMER_TYPES_SQL` returns success with the 7 columns and metadata below; pages are 2 + 2 + 2 rows with `has_more` true, true, false, then an empty page; row 1 and row 6 cells are as below. |
| `static_exec_direct_returns_a_static_page` | same | `exec_direct_with(..., static_cursor = true, row_limit = 0)` returns a static initial page with `first_row = 1` and `row_count = 6` (the snapshot total; 2 rows in the page); with `row_limit = 3`, `row_count = 3` and the pages are 2 + 1 rows and stop. The default forward `exec_direct` path is unchanged. |
| `exec_direct_unknown_query_is_hyc00` | same | `exec_direct(..., "select * from nowhere", ...)` is `!success`, `sql_state == "HYC00"`, non-empty `error_message` (never `IM001`, never `HY000`). |
| `prepare_and_describe_param_report_markers` | same | `prepare` of `select customer_id from customers where customer_id = ? and name = ?` and of arbitrary text both succeed; `describe_param(1)` is `(SQL_VARCHAR, 10, 0, SQL_NULLABLE)`, `(2)` succeeds with size 20, and `(3)` is `SQL_ERROR`/`07009`; preparing markerless text and then `describe_param(1)` is `07009`. |
| `describe_param_excludes_nested_comments_and_bracket_escapes` | same | Mirror the host scan cases (`sdk/src/odbc/parameters.rs:139-162`): `select ? -- and a ?` + newline + `from t /* ? /* nested ? */ ? */` reports 1 marker; `select 'it''s ?' , "a""?" , [a]]?] , ?` reports 1; `select /* unterminated ?` reports 0. |
| `catalog_calls_are_hyc00` | same | Each of the ten catalog methods with default filters returns `HYC00` with a non-empty message. |
| `forwarded_attributes_are_hyc00` | same | Statement and connection `set`/`get` attribute handlers return `HYC00` with a non-empty message. |
| `fetch_without_a_cursor_is_hyc00` | same | A fresh connected statement's `fetch` is `HYC00`. |
| `lifecycle_get_info_reports_dbms_name_and_version` | same | `get_info` 17 returns `"flex-odbc CSV sample"`, 18 returns `"0.1.0"`, and another type is `HYC00`; an unconnected connection is `08003`. |
| `CUSTOMER_TYPES_SQL` export | `samples/rust-sample/src/lib.rs` | The crate re-exports the query texts as `pub const CUSTOMER_TYPES_SQL: &str` and `pub const LONGVARCHAR_200KB_SQL: &str`; the sample and the harness tests import them (no second literal). |
| in-process SDK tests | `test-harness/tests/` and `test-harness/src/grpc_conformance.rs` | Apply the full inventory in "In-process SDK tests": lifecycle query, narrowed query tier, `grpc_starter_transport_contract`, CLI wave/case/allow-unsupported changes, idle-reuse constant, and the module doc. |
| `sample_conformance_self_test_starter_mode` | `scripts/sample-conformance.ps1 -SelfTest` | The starter-mode probe described above passes. |

Prune the tests for the deleted surface (the 49-kind catalog, evaluator,
parameter substitution, catalog modules, and the rest of the old backend).
Keep the suite compiling with `cargo test -p flex-odbc-rust-sample`.

Expected `customer_types` result (from `customers.csv` / the captured
`query-baselines.json` case): columns `customer_id` (SQL_INTEGER 4, 10, 0,
not nullable), `name` (SQL_WVARCHAR -9, 64, 0, not nullable), `country`
(SQL_VARCHAR 12, 2, 0, not nullable), `created_at` (SQL_TYPE_TIMESTAMP 93, 23,
3, not nullable), `credit_limit` (SQL_DECIMAL 3, 10, 2, not nullable),
`active` (SQL_BIT -7, 1, 0, not nullable), `rating` (SQL_DOUBLE 8, 53, 0, not
nullable). Rows: `(1, Alice, US, 2023-01-15 10:30:00, 5000.00, true, 4.5)`
through `(6, Frank, US, 2023-06-30 23:59:59, 0.00, false, 1.0)`, ordered by
`customer_id`.

## Expected outcomes

| Invocation | Sidecar | Expected |
|---|---|---|
| lifecycle (`--library`/`--dll`, no tier flags) | reduced Rust starter | success, including the `prepare`/`describe_param` marker probe |
| `--queries --case customer_types --case longvarchar_200kb` | reduced Rust starter | `PASS  customer_types` and `PASS  longvarchar_200kb`; 7 rows, 0 failed |
| `--allow-unsupported` with no `--replay` | reduced Rust starter | accepted, no effect |
| `--replay --allow-unsupported` | reduced Rust starter | non-zero (HostPreRoundTrip scenarios fail); not a gate (C1) |
| starter mode (`-AllowUnsupported`) | `scripts/sample-conformance.ps1` | lifecycle + two query cases, no replay wave |
| in-process `grpc_query_tier_matches_the_captured_baselines` | sample `CsvBackend` | two passing outcomes (`customer_types`, `longvarchar_200kb`) |
| in-process `grpc_starter_transport_contract` | sample `CsvBackend` | hello 14 gaps; `HYC00` for a non-fixture `SQLExecDirect` and `SQLTables` |
| default (`-SelfTest`, strict mock) | mock | unchanged strict behavior |

## Replay plan

- `DriverApi` methods needed: none new.
- Replay test location and scenario filter: none. No `ScenarioDefinition` is
  added, so there is no replay/portability classification; every new test is a
  sample unit test, an in-process harness test change, the PowerShell
  self-test, or a CI/gate job.
- `PENDING_REPLAY` entries this spec adds or removes: none. No baseline,
  attribution table, or `REQUIRED_SCENARIOS` entry changes.
- Assertions: not applicable (`step_matches` is not used).

## Pre-implementation evidence

- The sample advertises nothing: `samples/rust-sample/src/view/response_factory.rs`
  sets no `supports_normalized_sql` field (removed; field 12 reserved) with
  `unimplemented_functions: Vec::new()` and the comment "advertises no function
  gaps".
- The sample implements the whole surface today: `model/query_catalog.rs` has
  the 49 `QueryKind` variants (`customer_types` at 205-210),
  `model/query_evaluator.rs` evaluates them, the ten `model/*_catalog.rs`
  modules answer the catalog calls, and `backend/csv_backend.rs` implements
  `get_tables` (1015), `set_attribute` (1325), `get_info` (1386), and the rest.
  `exec_direct_rejects_unknown_queries` (`csv_backend.rs:2160-2166`) expects
  `HY000`, so the new `HYC00` test is red first. The existing `prepare` success
  and `describe_param` marker behavior (`prepare` at 518, `describe_param` at
  546) is retained, not changed; the lifecycle tier requires it.
- `action.yml` has no starter inputs: only `sidecar-prefix` and `sidecar-path`
  (lines 4-11), and the single run line passes only those (line 21).
- `scripts/sample-conformance.ps1` runs the replay wave for every sample:
  line 151 builds `@('--replay', '--queries', '--parameters')`, and
  `-AllowUnsupported` only appends the flag to that wave (line 153).
- `scripts/test.ps1` runs the replay wave against the Rust sample in the
  parallel matrix (lines 310-312 and 317) and in the sequential path (lines
  589 and 599).
- The `samples_rust` CI job passes only `sidecar-path` (ci.yml lines 449-452).
- The in-process blast radius is present today: `grpc_lifecycle_and_free_env_close`
  executes the non-fixture `select customer_id from customers order by customer_id`
  (`tests/grpc_conformance.rs:203-207`), and `cli_lifecycle_and_query_waves_pass`
  runs `--library --replay --queries` (`:887`). The inventory in "In-process SDK
  tests" lists every test that must change; the two golden tests at `:226-264`
  are only the start.

## Post-implementation acceptance commands

Run from the repository root in PowerShell.

```powershell
cargo test -q -p flex-odbc-rust-sample -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo build -q -p flex-odbc-rust-sample
cargo test -q -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test grpc_idle_reuse -- --test-threads=1
cargo run -q -p flex-odbc-test-harness -- --library --sidecar 'target\debug\rust-sidecar.exe'
cargo run -q -p flex-odbc-test-harness -- --library --queries --case customer_types --case longvarchar_200kb --sidecar 'target\debug\rust-sidecar.exe'
cargo run -q -p flex-odbc-test-harness -- --library --allow-unsupported --sidecar 'target\debug\rust-sidecar.exe'
.\scripts\sample-conformance.ps1 -SelfTest
.\scripts\gate.ps1
git diff --stat -- test-data tools
```

The first six must pass; the `--allow-unsupported` line must succeed with no
effect; the self-test and gate must be green; the last line must be empty. The
`Rust sample` CI job must be green with only the new `with:` values, and the C#,
Java, and mock jobs unchanged. A deliberate
`--replay --allow-unsupported --queries --case customer_types --case longvarchar_200kb` run is expected
non-zero and is not acceptance (C1).

## Conflicts / pending

### C1 — ADR 0015 §4 vs §8: a HYC00 starter cannot pass the full function wave

- §4 allows a skip only for a declared, sidecar-attributed call that returns
  `HYC00`/`IM001`; §8 requires the declaration to be exercised and to fail at
  least once. The #530 classifier makes `SQLExecDirect`, `SQLExecute`,
  `SQLFetch`, `SQLGetInfo`, and the connect entrypoints
  `HostPreRoundTrip`, ineligible for a skip. The reduced starter returns
  `HYC00` from `SQLExecDirect` for every non-fixture text and from
  `SQLFetch` without a cursor, so the 794-scenario wave cannot be green.
- Disposition (architect decision, checkpointed): the function-replay tier is
  **not** a starter gate. The starter gate is lifecycle plus
  `--queries --case customer_types --case longvarchar_200kb`; the full `--replay` wave stays the mock
  and Java obligation. This follows §1 (the SDK obligation is tested against
  the mock) and §8's "no longer implies that every sample implements every
  function". No baseline, `PENDING_REPLAY`, or attribution change is made.
  The architect records the ADR wording follow-up in `docs/deferred.md`.
- The task record's `notes` line still names a `--replay` acceptance; it is
  superseded by this decision.

### C2 — `--parameters` cannot run against the reduced starter

- The architect's brief writes the starter invocation as
  `--queries --parameters --case customer_types`. `--case` filters only
  `query_baselines::query_cases()`
  (`test-harness/src/grpc_conformance.rs:1033` loads every
  `parameter_baselines::parameter_cases()` when `--parameters` is present), and
  the goal deletes `ParameterSubstitution`. The two parameter cases
  (`customer_lookup_carol`, `customer_lookup_frank`, both
  `select name from customers where customer_id = ?`) would therefore fail,
  and `scripts/test.ps1` would go red.
- This spec's contract omits `--parameters` from the starter invocation for
  that reason. If the architect resolves this by extending `--case` to the
  parameter tier (a harness change outside this task's touches), add
  `--parameters` back in both scripts. This is the one open point for the
  architect.

### C3 — the declaration is not exercised by the starter gate

- With no replay wave, the harness never measures skip coverage or raises a
  stale declaration for the 14 names. Their honesty is pinned by the
  `hello_declares_the_starter_gaps` unit test, not by the coverage table.
  `SQLPrepare` and `SQLDescribeParam` are deliberately absent: the lifecycle
  probes them and the starter implements them (see "Why `prepare` and
  `describe_param` survive"). If a later task makes the wave a gate again,
  re-check stale coverage; no `PENDING_REPLAY` change is implied now.

### C4 — the in-process SDK golden tests ran the sample as if it were full

- `test-harness/tests/grpc_conformance.rs:226-247`
  (`grpc_query_tier_matches_the_captured_baselines`) and `:249-264`
  (`grpc_function_replay_runs_against_the_server`) start the sample's
  `CsvBackend` in-process (`start_csv_server`,
  `test-harness/src/grpc_conformance.rs:283`) and run all three golden query
  cases and the whole function baseline with skips disabled. The starter fails
  `order_types`/`country_revenue` (`HYC00`) and
  `prepare_execute_valid_select`/`exec_direct_valid_select` (`HYC00`;
  host-pre-round-trip calls never skip, #530).
- Decision: `grpc_query_tier_matches_the_captured_baselines` selects
  `customer_types` and `longvarchar_200kb` and asserts two passing outcomes.
  `grpc_function_replay_runs_against_the_server` is **rewritten** as
  `grpc_starter_transport_contract` (hello's 14 declarations; `HYC00` for a
  non-fixture `SQLExecDirect` and for `SQLTables`), not deleted, so the
  in-process transport path keeps coverage. Full golden coverage stays against
  the mock in `test-harness/tests/query_baseline_replay.rs` and
  `test-harness/tests/function_baseline_replay.rs`.
- The blast radius is wider than those two tests: every in-process test that
  expects a query or a replay breaks. The complete, normative inventory is the
  "In-process SDK tests" table above (lifecycle query, CLI waves, `--case`
  tests, `--allow-unsupported` split, `grpc_idle_reuse.rs`, module doc). The
  query texts are the exported `CUSTOMER_TYPES_SQL` and `LONGVARCHAR_200KB_SQL`;
  no second literal.
- In-process `--replay` coverage after this amendment: none. The mock-based
  `function_baseline_replay.rs` and `cli_starts_each_sidecar_once_over_grpc`
  (explicit mock sidecar) carry it; full query coverage is
  `query_baseline_replay.rs` against the mock. No full-replay-with-skips tier
  exists for this starter; do not add one. This is the same disposition as C1
  and changes no baseline or attribution.
