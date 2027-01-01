# `SQLDescribeParam` per-statement metadata cache (perf finding G2-X3)

This spec covers queued task `perf-describe-param-cache`. It is a **tooling /
performance** change, not an ODBC function capture: there is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` change, and no capture under
`tools/sqlserver-baseline/` or `test-data/expected/`. It adds no ODBC
entrypoint, return code, or SQLSTATE and does not change the wire message
(`DescribeParamRequest` / `describe_param = 13` stay as they are). The governing
documents are `docs/audits/performance/agreed-findings.md` (G2-X3, `:1139-1150`, and
the G2-X2 scope-expansion note at `:1034-1037`),
`.claude/rules/odbc-behavior.md` (`SQLDescribeParam`),
`docs/test-specs/phase-0/sql-prepare.md` (the SQLDescribeParam contract), and
the two perf precedents: `docs/test-specs/phase-0/perf-chunked-getdata.md` and
`docs/test-specs/phase-0/perf-mock.md` (P13, `:2031-2207`).

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17

## Reference digest
Verbatim from the page above (compact; the complete table is recorded at
`docs/test-specs/phase-0/sql-prepare.md:169-200`).

**Summary.** "**SQLDescribeParam** returns the description of a parameter
marker associated with a prepared SQL statement. This information is also
available in the fields of the IPD."

### Returns
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE
The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07009 | Invalid descriptor index | (DM) The value specified for the argument *ParameterNumber* is less than 1. The value specified for the argument *ParameterNumber* was greater than the number of parameters in the associated SQL statement. The parameter marker was part of a non-DML statement. The parameter marker was part of a **SELECT** list. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY010 | Function sequence error | (DM) The function was called before calling **SQLPrepare** or **SQLExecDirect** for the *StatementHandle*. (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLDescribeParam** function was called. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |

(The remaining rows — 01000, 21S01, HY001, HY008, HY013, HY117, IM001, IM017,
IM018 — are untouched and remain in the contract at `sql-prepare.md:169-200`.)

### Argument rules
- *ParameterNumber* [Input] "Parameter marker number ordered sequentially in increasing parameter order, starting at 1."
- *DataTypePtr* [Output] "Pointer to a buffer in which to return the SQL data type of the parameter. This value is read from the SQL\_DESC\_CONCISE\_TYPE record field of the IPD."
- *ParameterSizePtr* [Output] "Pointer to a buffer in which to return the size, in characters, of the column or expression of the corresponding parameter marker as defined by the data source."
- *DecimalDigitsPtr* [Output] "Pointer to a buffer in which to return the number of decimal digits of the column or expression of the corresponding parameter as defined by the data source."
- *NullablePtr* [Output] "Pointer to a buffer in which to return a value that indicates whether the parameter allows NULL values. This value is read from the SQL\_DESC\_NULLABLE field of the IPD. One of the following: SQL\_NO\_NULLS: The parameter does not allow NULL values (this is the default value). SQL\_NULLABLE: The parameter allows NULL values. SQL\_NULLABLE\_UNKNOWN: The driver cannot determine whether the parameter allows NULL values."
- Comments: "Parameter markers are numbered in increasing parameter order, starting with 1, in the order they appear in the SQL statement."

**No new behavior or SQLSTATE.** This change adds no entrypoint, return code,
or SQLSTATE. The reference does not require a driver to re-query the data
source on every call, so serving a cached successful record for the statement's
current prepared query is a driver-defined optimization. A cache hit writes the
same four outputs and returns `SQL_SUCCESS`, and every failure, malformed-reply,
timeout, and prerequisite branch keeps today's host mapping.

## Finding, verified against the current tree

`SQLDescribeParam` (`sdk/src/odbc/ffi/statement/exec.rs:2861-2910`) resolves the
statement and runs `describe_param` (`:2912-3039`), which after the
`need_data_gate`/`can_describe`/`parameter_number < 1` checks sends a
`DescribeParamRequest` round trip on every call (`:2946-2956`). The replies are
validated into `ParameterMetadata` (`parameter_metadata`, `:1161-1181`; the
domain type is `sdk/src/odbc/descriptor/field.rs:259-265`), then written out
(`:3016-3038`). The prepared statement's parameter metadata is fixed after
`SQLPrepare`, so repeated calls for the same parameter re-send an immutable
request.

## Decision

Add one host-local cache per statement of successful, well-formed
`ParameterMetadata` records keyed by 1-based parameter number, consulted before
the round trip and invalidated by the statement's query-state transitions:

- `sdk/src/odbc/handles/statement.rs`: add a cache beside the other statement
  scratch state (for example `describe_param_cache: Mutex<DescribeParamCache>`
  holding a `generation: u64` and `entries: HashMap<SQLUSMALLINT,
  ParameterMetadata>`, or an equivalent map/table). Expose:
  - a generation read (`Generation` value or `u64`) taken before the round trip;
  - a lookup for one parameter number (returns a copy of `ParameterMetadata`,
    which is `Copy`);
  - an insert that stores a record only when the supplied generation still
    equals the current generation, so a reply that arrives after a concurrent
    re-prepare/invalidation cannot install stale metadata;
  - an invalidation that increments the generation and clears the entries.
  The mutex guards only the map/generation access, never a round trip. The cache
  is bounded by the number of parameters successfully described for the current
  prepared query and is dropped with the statement on free.
- `sdk/src/odbc/handles/statement.rs`: invalidate (bump generation + clear) in
  every listed query-state transition: `mark_prepared` (`:1690`),
  `clear_prepared` (`:1698`), `close_cursor` (`:1726`), `begin_exec_direct`
  (`:1757`), and `begin_catalog_call` (`:1770`, which already calls
  `clear_prepared`). `SQLPrepare` (`exec.rs:890-953`) calls `clear_prepared`
  before the request and `mark_prepared` on success. `SQLExecute` calls
  `reset_execution` (`exec.rs:1390`) but keeps the same prepared query, so it
  does **not** invalidate; a later `SQLCloseCursor` / `SQLFreeStmt(SQL_CLOSE)`
  reaches `close_cursor` and does. Statement free drops the cache with the
  statement.
- Direct execute paths. A normal `SQLExecDirect` (scalar, or a parameter array
  with at least one proceeded set) reaches `begin_exec_direct`
  (`exec.rs:444`) via `run_exec_direct` (`exec.rs:413-444`) before its
  request. **Exception: the all-ignored parameter-array `SQLExecDirect` path.**
  `exec_direct` returns at `exec.rs:190-193` through
  `array::finish_all_ignored(..., Some(&query))` (`array.rs:172-191`) before
  `begin_exec_direct` is reached; it calls `stmt.mark_executed(0)` and
  `stmt.mark_direct_executed(query)`, replacing the statement's query with no
  execute request. It must invalidate the describe cache too — invalidate in
  `finish_all_ignored` when `direct_query.is_some()`, or immediately before
  the all-ignored return in `exec_direct` — so a cached record for the old
  prepared query cannot survive. The prepared `SQLExecute` all-ignored path
  (`exec.rs:1291-1294`, `finish_all_ignored(..., None)`) keeps the prepared
  query and its metadata, so it does **not** invalidate.
- `sdk/src/odbc/ffi/statement/exec.rs` `describe_param`: keep
  `clear_statement_diags`, `need_data_gate`, the `can_describe` `HY010` gate,
  and the `parameter_number < 1` `07009` gate first, unchanged, so no cache
  entry can bypass the reference's prerequisite or argument checks. Then:
  1. read the current generation and look up `parameter_number`;
  2. on a hit, skip the request and fall through to the existing output writes
     (`env.sql_type_for_app(metadata.data_type)`, `column_size`,
     `decimal_digits`, `nullable`);
  3. on a miss, send today's `DescribeParamRequest` under the same
     `dbc.attributes().connection_timeout()` deadline and apply today's reply
     mapping;
  4. install only a successful, well-formed `ParameterMetadata` record (the
     `Some(parameter)` + `parameter_metadata(parameter) == Some(metadata)`
     branch) using the generation captured in step 1.
  Do not cache: a failure reply (`07009`, `08003`, `HY010`, ...), a missing
  record (`HY000`), a malformed record (`HY000`), an unexpected response
  (`HY000`), a transport failure (`08S01`), or a timeout (`HYT01`). Cache the
  raw 3.x `ParameterMetadata`; the ODBC 2.x `SQL_DESC_CONCISE_TYPE` mapping stays
  on each output write.
- Thread-safety: the async `SQLDescribeParam` path runs `describe_param_entry`
  on a worker (`exec.rs:2839-2858`, `:2880-2897`). All cache access goes through
  the statement's `Mutex` and the lock is released before any I/O; the
  generation check makes a late worker reply harmless after an invalidation.
  No `unsafe`, no proto change, and no new transport behavior.

**Why `close_cursor` is on the list.** A prepared statement's cursor close
restores the prepared state; a direct-execute cursor close returns the statement
to idle. Invalidating at `close_cursor` guarantees no record survives a cursor
boundary (including `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)`), while
`SQLExecute` itself keeps the prepared query and therefore the cache.

**Memory.** One 16-byte `ParameterMetadata` per successfully described parameter
number for the current prepared query, dropped on the next prepare, clear,
cursor close, direct execute, catalog reset, or statement free.

## Behavior-preservation contract

No ODBC-visible return code, SQLSTATE, output value, or wire message shape may
change. The cache changes only whether a subsequent identical call sends a
`describe_param` frame. In particular:

| Behavior | Pinned by |
| --- | --- |
| `HY010` before prepare, and after `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)` or a failed `SQLExecDirect` | `statement_bind_parameter.rs::describe_param_after_a_closed_direct_execute_cursor_is_hy010` (`:713-772`), `describe_param_after_a_failed_exec_direct_is_hy010` (`:775-817`), pre-prepare arm of `describe_param_reports_the_sidecar_parameter_metadata` (`:533-539`); `stmt_state_conformance.rs:434` (need-data gate) |
| A live direct-execute cursor is describable | `statement_bind_parameter.rs::describe_param_after_exec_direct_reports_the_sidecar_metadata` (`:665-710`); ABI `statement_descriptor.rs::bind_parameter_through_the_dll` |
| `07009` below 1 (host, no request) and past the markers (sidecar) | `describe_param_reports_the_sidecar_parameter_metadata` (`:617-622`), `describe_param_ignores_markers_inside_string_literals` (`:643-662`); ABI `bind_parameter_through_the_dll` (`:150-182`) |
| Metadata shape (`VARCHAR`, `10*n`, 0 decimals, `SQL_NULLABLE`) unchanged | `describe_param_reports_the_sidecar_parameter_metadata` (`:604-614`), `run_ok_path` (`test-harness/src/lib.rs:7648-7687`), ABI `bind_parameter_through_the_dll` (`:115-148`) |
| Malformed record is `HY000` (not cached) | `statement_bind_parameter.rs::describe_param_rejects_malformed_sidecar_metadata` (`:820-839`) |
| Transport failure is `08S01` with the sidecar shut down | `statement_bind_parameter.rs::describe_param_reports_a_transport_failure` (`:953-990`) |
| `SQL_ATTR_CONNECTION_TIMEOUT` (not `SQL_ATTR_QUERY_TIMEOUT`) bounds a sent request; `HYT01` on expiry | `ipc_deadline.rs::connection_timeout_describe_param_reports_hyt01_on_the_statement` (`:244-296`); `stmt_state_conformance.rs::catalog_uses_query_timeout_and_describe_param_uses_connection_timeout` (`:1664-1792`, revised below) |
| Async path: one worker request, poll semantics, synchronous `HY010`/`07009` gates, no request for a host-rejected call | `async_execution.rs::async_describe_param_async` (`:1107-1217`) |
| Null output pointers are guarded and write nothing | `describe_param` output guards (`exec.rs:3016-3037`); asserted on a cache hit in the new test below |
| `SQLDescribeParam` stays a sidecar-attributed function | `grpc_conformance.rs::skip_predicate_attribution_and_state` (`:1633`) |
| Cache invalidation on re-prepare / direct execute (including the all-ignored parameter-array `SQLExecDirect` path, which replaces the query via `mark_direct_executed`) / cursor close / catalog reset; prepared all-ignored `SQLExecute` keeps the prepared query and its cache | new tests below |
| Existing `SQLDescribeParam` replay scenarios (function baselines) keep their results | `test-harness` function replay; no `PENDING_REPLAY` change |

**Stale expectation to revise.** `stmt_state_conformance.rs`
`catalog_uses_query_timeout_and_describe_param_uses_connection_timeout`
(`:1757` and `:1777`) calls `describe_param(stmt, 1)` twice on the same
prepared statement: the first call succeeds under the 30 s connection timeout
and populates the cache; the second sets a 1 s connection timeout and expects
the request to time out with `HYT01`. With the cache, the second call is a hit
and returns `SQL_SUCCESS` without sending a request. This is an expected
consequence of the optimization, not a reference conflict: the reference still
requires `HYT01` when a sent request expires (as `ipc_deadline.rs` pins). The
test must be updated to invalidate the cache at that point — re-prepare the
statement after changing the timeouts (re-prepare is bounded by
`SQL_ATTR_QUERY_TIMEOUT`, still 30 s) — and then expect `HYT01` on the fresh
request. This also exercises re-prepare invalidation.

## Tests the coder must add or update

The new request-count tests are red before the change (every call sends a
`describe_param` frame) and green after; all ODBC-visible outputs are identical
before and after. The white-box unit test pins the cache/invalidation helpers
and does not compile until the helper methods exist.

| Test | Kind | Assertion |
| --- | --- | --- |
| new: `describe_param_reuses_cached_metadata_for_repeated_calls` (`test-harness/tests/statement_bind_parameter.rs`) | SDK/integration (mock sidecar, `MOCK_SIDECAR_REPORT`) | Prepare `select * from customers where name = ? and id = ?`; call `describe_param(stmt, 1)` three times, each returns `(SQL_SUCCESS, SQL_VARCHAR, 10, 0, SQL_NULLABLE)` and the report contains exactly one `request describe_param`; call `describe_param(stmt, 2)` twice, each returns size 20 and the count is 2; call `SQLDescribeParam` with all four output pointers null for parameter 1, returns `SQL_SUCCESS`, count stays 2 (cache hit, null outputs guarded) |
| new: `describe_param_reasks_after_reprepare` (`test-harness/tests/statement_bind_parameter.rs`) | SDK/integration | Prepare a 2-marker query; `describe_param(stmt, 2)` succeeds with size 20 (count 1); re-prepare a 1-marker query; `describe_param(stmt, 2)` is `SQL_ERROR`/`07009` (count 2, no stale 20); re-prepare the original 2-marker query; `describe_param(stmt, 2)` succeeds with size 20 (count 3); re-prepare the same text again; `describe_param(stmt, 2)` succeeds with size 20 and count 4 (re-prepare invalidates even for identical text) |
| new: `describe_param_reasks_after_exec_direct_and_cursor_close` (`test-harness/tests/statement_bind_parameter.rs`) | SDK/integration | Prepare a 2-marker query; `describe_param(1)` and `describe_param(2)` succeed (size 10 and 20; count 2); `SQLExecDirect` a 1-marker query (bind its parameter); `describe_param(2)` is `SQL_ERROR`/`07009` (count 3, no stale 20); `describe_param(1)` succeeds with size 10 (count 4); `SQLCloseCursor`; `describe_param(1)` is `SQL_ERROR`/`HY010` (no stale hit after close). Separately, on a prepared statement with a bound parameter: prepare, `describe_param(1)` succeeds (count +1), `SQLExecute` succeeds, `describe_param(1)` still hits the cache with no new frame (count unchanged), `SQLCloseCursor` succeeds, `describe_param(1)` succeeds and count increases by 1 (close invalidates) |
| new: `describe_param_reasks_after_an_all_ignored_direct_execute` (`test-harness/tests/statement_parameter_arrays.rs`, next to `parameter_array_all_sets_ignored_sends_no_request` at `:756`) | SDK/integration (mock sidecar, `MOCK_SIDECAR_REPORT`) | Prepare a 2-marker query; `describe_param(stmt, 2)` succeeds (size 20; count 1); bind one integer parameter array, set `SQL_ATTR_PARAMSET_SIZE` > 1 with every operation `SQL_PARAM_IGNORE`; `SQLExecDirect` a 1-marker query succeeds with no execute request (statuses all `SQL_PARAM_UNUSED`, processed 0); `describe_param(stmt, 2)` succeeds and the report gains one `request describe_param` (count 2) — the cache did not survive the all-ignored direct execute, so no stale hit; a repeat `describe_param(stmt, 2)` is served from the refreshed cache (count stays 2). Note: because the all-ignored execute sends no frame, the mock's stored prepared query still answers the new request, so the assertion is the new frame count, not a changed metadata value. Also pin the prepared complement on a fresh statement in the same test: prepare a 1-marker query, `describe_param(stmt, 1)` (count 1), all-ignored parameter-array `SQLExecute` succeeds with no request, and `describe_param(stmt, 1)` returns the same metadata with count still 1 (prepared query kept, no invalidation) |
| new: `describe_param_does_not_cache_failure_replies` (`test-harness/tests/statement_bind_parameter.rs`) | SDK/integration | Prepare a 1-marker query; `describe_param(stmt, 2)` twice, each `SQL_ERROR`/`07009` and count 2; a second case with `config.set_mode("describe-param-malformed")` before allocating the environment calls `describe_param(stmt, 1)` twice, each `SQL_ERROR`/`HY000` and count 2 (no failure or malformed reply is cached) |
| new: `a_describe_param_cache_entry_is_reused_and_invalidated` (`sdk/src/odbc/ffi/statement/mod.rs`, next to `a_bound_fetch_reuses_the_binding_buffer` at `:1486`; or the `handles/statement.rs` test module) | unit (white-box) | With a connected statement: cache empty; store metadata for parameter 1 at the current generation → lookup returns it, generation unchanged; storing a newer record for the same parameter replaces it; storing with a stale generation (capture generation, bump via `mark_prepared`, then store) is rejected; each of `mark_prepared`, `clear_prepared`, `close_cursor`, `begin_exec_direct(false)`, and `begin_catalog_call` bumps the generation and clears the entry; concurrent bounded store/lookup/invalidate across two threads does not panic and never returns a record from an old generation |
| update: `catalog_uses_query_timeout_and_describe_param_uses_connection_timeout` (`test-harness/tests/stmt_state_conformance.rs:1664-1792`) | SDK/integration | After the first successful `describe_param(1)` under the 30 s connection timeout, re-prepare the same statement before setting the 1 s connection timeout (or use a freshly prepared statement); the following `describe_param(1)` must send a request and return `SQL_ERROR`/`HYT01` |
| new: `describe_param_repeats_identical_metadata_and_reprepare_reasks_through_the_dll` (`sdk/abi-tests/tests/statement_descriptor.rs`) | ABI | Via `with_mock_env("ok", &[("MOCK_SIDECAR_REPORT", <temp report>)], ...)`: allocate ENV/DBC/STMT, connect `DSN=mock`, prepare the 2-marker query; `describe_param(1)` twice returns identical `(SQL_SUCCESS, 12, 10, 0, 1)`; `describe_param(2)` twice returns identical `(SQL_SUCCESS, 12, 20, 0, 1)`; report count is 2; re-prepare the same 2-marker query and `describe_param(1)` again returns identical metadata with report count 3; `SQLDescribeParam` past the markers is `07009` and repeated past-marker calls each increment the report count (failure not cached); free handles cleanly |
| new: `describe_param_cache_sends_one_frame_per_current_query_over_grpc` (`test-harness/tests/grpc_conformance.rs`, with stub support in `test-harness/src/grpc_conformance.rs`) | gRPC conformance | Extend the stub (`StubCall::Prepare`, `StubCall::DescribeParam`; deterministic `Prepare`/`DescribeParamResponse` replies and an observable `DescribeParam` call counter): over a real TLS gRPC channel, prepare a 2-marker query, describe parameter 1 twice → identical metadata and one `DescribeParam` call; re-prepare → next describe sends a second call; a direct execute and cursor close → next describe sends another call (count increments); no proto or envelope change |
| existing `async_describe_param_async`, `statement_bind_parameter::describe_param_*`, `statement_descriptor::bind_parameter_through_the_dll`, `ipc_deadline::connection_timeout_describe_param_reports_hyt01_on_the_statement`, `stmt_state_conformance` need-data gate, `statement_streamed_output` (`:2177`), and `run_ok_path` | integration / ABI / unit | unchanged and green before and after; must stay green |

Run the `flex-odbc` library tests, the `statement_bind_parameter`,
`stmt_state_conformance`, `async_execution`, `ipc_deadline`, `grpc_conformance`,
and `statement_streamed_output` harness binaries, the `statement_descriptor` ABI
binary, and the full harness suite before and after the change.

## Acceptance

From the repository root (PowerShell), after implementation:

```powershell
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo test -q -p flex-odbc-test-harness --test statement_bind_parameter -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test stmt_state_conformance -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test statement_parameter_arrays -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test async_execution -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test ipc_deadline -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo test -q -p flex-odbc-abi-tests --test statement_descriptor -- --test-threads=1
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
.\scripts\gate.ps1
```

No perf bound applies to this task: the acceptance is the request count
(one `describe_param` frame for N calls of the same parameter on one prepared
query, a new frame after re-prepare / direct execute / cursor close) plus the
behavior-preservation contract above.

## Docs and one-PR scope

- `docs/audits/performance/agreed-findings.md`: update the G2-X3 evidence and
  disposition (`:1139-1150`) to record the per-statement cache keyed by
  parameter number, the generation-based invalidation in `mark_prepared`,
  `clear_prepared`, `close_cursor`, `begin_exec_direct`, and the catalog reset,
  the non-caching of failures/malformed replies/transport errors, the
  thread-safe no-lock-across-I/O design, and the new tests; also reconcile the
  G2-X2 scope-expansion sentence (`:1034-1037`) so it says attribute read-back
  remains uncached by design (ADR 0012) while `SQLDescribeParam` is now cached.
- `docs/test-specs/phase-0/perf-describe-param-cache.md`: this spec.
- Code: `sdk/src/odbc/ffi/statement/exec.rs` (`describe_param`),
  `sdk/src/odbc/handles/statement.rs` (cache, invalidation, unit tests as
  needed), `sdk/src/odbc/ffi/statement/mod.rs` (white-box unit test).
- Tests/helpers: `test-harness/tests/statement_bind_parameter.rs`,
  `test-harness/tests/stmt_state_conformance.rs` (timeout-test revision),
  `test-harness/tests/statement_parameter_arrays.rs` (all-ignored direct-execute
  and prepared-execute cache tests),
  `test-harness/tests/grpc_conformance.rs` and, if needed for the stub,
  `test-harness/src/grpc_conformance.rs`, and
  `sdk/abi-tests/tests/statement_descriptor.rs`.
- No `.claude/` change: `.claude/rules/odbc-behavior.md` still describes the
  first call sending `DescribeParamRequest`, and
  `.claude/rules/wire-protocol.md` still describes `describe_param` as a host
  request; the cache is host-local and the wire message is unchanged. No
  `docs/archive/agent-changes/` proposal is needed. (The deferred
  `DEF-2026-12-22-describe-param-timeout-wire-rule` is about the rule's timeout
  group, not the cache, and stays open.)
- No `proto/`, mock-sidecar handler, sample, script,
  `sdk/abi-tests/exported-symbols.txt`, `test-data/expected/`,
  `tools/sqlserver-baseline/`, `REQUIRED_SCENARIOS`, or `docs/archive/deferred.md`
  change.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline JSON, no
  `PENDING_REPLAY` change, and no `docs/archive/deferred.md` change: there is no
  captured ODBC behavior in this task and `replay`/`portability` classification
  does not apply.
- Classification: every new or revised test is host-only tooling
  (`replay: none`, `portability: host`): the request-count SDK/integration
  tests, the ABI test, the gRPC conformance test, the white-box unit test, and
  the revised timeout test. All run green in their own binary after the change;
  the request-count tests are red before it (they observe the per-call frames).
- Existing `SQLDescribeParam` function replay scenarios (baseline calls in
  `test-data/expected/function-baselines.json`) are unaffected: their replies
  are identical cached or not, no `PENDING_REPLAY` entry moves, and the replay
  runner asserts no request count. No deviation entry is added.
