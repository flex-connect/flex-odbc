# Mock bench mode and floor control (Phase 0)

This spec covers queued task `0-perf-mock-bench`. It adds `MOCK_SIDECAR_MODE=bench`
(default stays `ok`) with a prebuilt result/page cache, and a `bench-floor`
null-result control, to both the conformance mock
(`test-harness/src/bin/mock_sidecar.rs`) and the perf-owned `--serve` sidecar
(`tools/perf/src/mock/server.rs`, `result.rs`), plus the tests that prove bench
parity and the non-empty control.

This is a **tooling** fixture, not an ODBC function capture, on the precedent of
`docs/test-specs/phase-0/perf-mock.md` (its lines 9-14). There is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` work, and no change under `tools/sqlserver-baseline/`,
`test-data/expected/`, `docs/archive/deferred.md`, `sdk/`, `proto/`, `samples/`, or the
query baselines. The spec file is the tester's only artifact; the coder writes
the mock, the perf server, and the tests below. This spec adds no ODBC
entrypoint, return code, SQLSTATE, or wire message.

## Scope

In scope:

- new values `bench` and `bench-floor` of `MOCK_SIDECAR_MODE` in the conformance
  mock's query-execution paths (direct execute, prepared execute, the `prepare`
  metadata reply, and their later fetch pages);
- the same two modes in the perf-owned `--serve` sidecar's query-execution paths;
- tests that prove bench rows equal the captured golden rows (and the ok rows),
  that bench is non-empty, that `bench-floor` is empty, that default `ok` is
  unchanged, and that no per-request construction happens after the first build;
- the module-comment/mode-list documentation updates.

Out of scope (deliberate):

- bench does **not** remove protobuf encoding/decoding or TLS: only the model
  and page construction. The DirectQuery case JSON is already parsed once
  through the `DIRECT_QUERY_CASES: OnceLock` at `mock_sidecar.rs`
  (`direct_query_cases()`, ~line 1516), so it is not re-parsed in either mode.
- no change to catalog replies (`get_tables`/`get_columns`/...), `get_info`,
  lifecycle, attributes, auth, cancel, or any fault mode;
- no rewrite of `docs/developer/sidecar-guide.md` (it states the binary's module comment
  is the full mode list);
- no benchmark/report/CLI change and no `tools/perf/tests/mock_acceptance.rs`
  behavioral change; the perf crate's own `ok` path stays byte-for-byte as is.

## Normative sources

- The architect's settled design contract for this task (modes, cache key,
  parity, floor control, no-per-request-construction, tests, file paths).
- `docs/adr/0016-performance-benchmarking.md` §2, quoted verbatim:

  > `MOCK_SIDECAR_MODE` defaults to `ok`. The `bench` mode is opt-in and
  > test-only: it returns a prebuilt page without model or page construction. The
  > DirectQuery JSON is parsed once through a `OnceLock`, so bench mode removes
  > model and page construction, not protobuf or TLS. A test asserts `bench`
  > returns the same golden rows as `ok`, and a floor/null control asserts the
  > bench result is not empty.

  and §6 ("The mock bench mode is test-only.").
- `docs/test-specs/phase-0/perf-mock.md` and `perf-local.md`: house style and the
  perf crate's report/CLI/test conventions. Where this spec is silent, they
  govern.
- `.claude/rules/odbc-behavior.md` and `.claude/rules/wire-protocol.md`: the
  host-local reply handling (`SQLNumResultCols` non-query count 0, `SQLFetch`
  `HY010` with nothing executed and `24000` for a successful non-query, the
  `has_more` fetch round trip) the tests rely on.
- The current mock state to preserve (verified in `mock_sidecar.rs`): `Session {
  active_statement, pending_fetch, static_snapshots, prepared, direct_executed,
  batch_results, catalog_cursors, ... }`; `Session::activate`; and the reply
  builders `demo_result` (~3174), `demo_page` (~3355), `golden_page`
  (~3502-3536), `page_from_rows` (~3462), `execute_prepared` (~4599),
  `exec_direct_response` (~3994), and the `fetch` handler (~7093).

**The Microsoft ODBC reference is not decisive for this task.** No entrypoint,
return code, SQLSTATE, or argument rule changes; the timed/captured host paths
are unchanged. The reference decides nothing new here, so this spec carries no
Reference digest. The capture is the oracle for golden rows only through
`query_baselines::query_cases()`; the assertions below reuse the existing replay
that already validates those rows.

## Modes (normative)

`MOCK_SIDECAR_MODE` is read the same way in both binaries, once at start:
`env_var("MOCK_SIDECAR_MODE")` filtered for empty, else `"ok"`. The conformance
mock already reads it once in its server start; the perf `--serve` server must
read it once in `serve` (the child spawned by `GrpcCommandServer` inherits the
process environment; `mock::run` does not set it, so the default stays `ok`).
Any value other than the two below keeps today's behavior (the existing
`if mode == ...` fallthrough is `ok`-equivalent); an unknown value is not an
error.

| Value | Query-execution reply (both binaries) | Default |
| --- | --- | --- |
| `ok` | current behavior: `demo_result`/`demo_page`/`golden_page` (conformance) or `result::result`/`result::page` (perf) construct per request | **yes** |
| `bench` | a prebuilt `Result`/`ResultMeta` and first `Page` (plus, in the conformance mock, the multi-page remainder) cloned from a process cache; rows, columns, and paging identical to `ok` | no |
| `bench-floor` | a successful reply with `result: None` and `page: None` (no columns, no rows) | no |

The mode applies to the **query-execution paths only**: `prepare` (metadata
only), `exec_direct`, prepared `execute`, and `fetch`. Catalog
(`get_tables`/`get_columns`/`get_primary_keys`/...), `get_info`, and every
non-query/DML path are unchanged in every mode.

### Conformance mock (`test-harness/src/bin/mock_sidecar.rs`)

- **Cache key** `(query.to_owned(), page_bound)` — the **exact raw query
  text**, not `normalize_sql(query)` — and `page_bound` is the effective bound
  `golden_page` already uses (`DEFAULT_PAGE_ROWS` when `max_rows == 0`, else
  `max_rows`). The key must be the raw text because `demo_result`/`demo_page`
  (~3174, ~3355) have whitespace-sensitive raw `query.contains("select ...")`
  branches (the `nullable_value`/`pair_text`/`customer_id` shapes), while
  `golden_case`/`direct_query_case` match on normalized text. Keying by
  `normalize_sql` would serve a page built for one spelling to a different raw
  spelling that the `ok` path routes differently, breaking parity.
  A process-wide synchronized cache (`OnceLock`/`LazyLock` + `Mutex`, or
  equivalent) holds `(ResultMeta, Page first, Option<Page> remainder)` built
  from exactly the `ok` builders `demo_result` + `demo_page` + `golden_page`.
  This covers every modeled family: the 8 golden query cases
  (`test-data/expected/query-baselines.json`), the demo queries synthesized by
  `demo_result`/`demo_page`, and every case in
  `test-data/power-bi/direct-query/direct-query-cases.json`.
- **Static cursor and batch paths use the `ok` path unchanged** (uncached
  construction, not the single-statement cache): when the execute request sets
  `static_cursor` (the `static_snapshot(query, row_limit, max_rows)` path) or
  the query is a modeled batch (`split_batch`/`batch_response`), `bench`
  constructs exactly as `ok` does. Only the single-statement, non-static
  golden/demo/direct-query path is served from the cache, so parity for the
  static and batch paths holds by construction.
- On the first request for a key the entry is built once and the report may log
  a line in the existing `report_line` style (e.g. `bench_build <query>
  <page_bound>`, optional, not asserted). Later requests clone the entry.
- `prepare` under `bench` returns the cached `ResultMeta` with no page, like
  `ok`. Under `bench-floor` it returns `result: None`.
- `exec_direct`/`execute` under `bench` return the cached `ResultMeta` plus the
  cached first `Page`; when the entry has a remainder, insert a clone of it into
  `session.pending_fetch[(connection_id, statement_id)]` exactly where
  `golden_page` does, so the existing `fetch` handler serves later pages
  without construction. The `fetch` handler is unchanged.
- `exec_direct`/`execute` under `bench-floor` return `success: true`,
  `status: Success`, empty SQLSTATE/message, `result: None`, `page: None`; the
  `fetch` reply under `bench-floor` is the same null success (no page).
- Single-page parity: the `many_rows` golden case (147 rows) fits one
  `PAGE_SIZE = 500` page, so `bench` gives one page of 147 rows
  (`has_more: false`, no `fetch`), identical to `ok`.
- **State the bench must preserve** (unchanged from `ok`): the concurrency slot
  (`session.activate`/`is_busy`/`deactivate`), clearing of
  `catalog_cursors`/`pending_fetch`/`static_snapshots`/`batch_results` before a
  new execute, `prepared`/`direct_executed` retention, `active_statement`, and
  the busy-conflict and DML branches. Bench replaces only the construction of
  the `ResultMeta`/`Page` values, not the surrounding state machine.

### Perf server (`tools/perf/src/mock/server.rs`, `result.rs`)

- `serve` reads `MOCK_SIDECAR_MODE` once and stores it in `PerfFactory`; the
  mode reaches each `PerfSession` (constructor parameter, or equivalent). The
  default is `ok`.
- `bench`: a cache keyed by `(query.trim().to_lowercase(), page_size)` holds the
  `result::result(query)` metadata and the `result::page(query, 1, page_size,
  scan_rows)` first page, built once on first use (per key) and cloned after.
  Rows are identical to `ok`. Fetch pages past the first may keep the existing
  `result::page` construction (explicitly allowed). `prepare` returns the cached
  metadata with no page.
- `bench-floor`: the query-execution replies (`prepare`, `execute`,
  `exec_direct`, `fetch`) are a success `OperationResponse` with `result: None`
  and `page: None`; `get_info` and `get_tables` are unchanged.
- `ok` (default) is unchanged: `server_page_boundaries` and
  `server_echoes_request_id` stay green.

## Parity contract

For every modeled family, `bench` returns the same columns, the same row values,
and the same paging (`has_more`, `first_row`, `row_count`, and the multi-page
remainder) as `ok`. Equality is over the produced `Result`/`Page`/cells, not just
"both succeed". The golden query cases are additionally validated against the
captured rows by the existing
`query_baseline_replay::run_query_cases(&LibraryDriver::default(), &cases)`.

## Floor control

`bench-floor` is a successful reply carrying **no result**: `result: None`,
`page: None`, so `SQLNumResultCols` reports 0 columns, `SQLRowCount` is the
non-query value, and `SQLFetch` is `SQL_ERROR`/`24000`: a successful non-query
leaves the statement executed with no result set (not an unexecuted cursor). It
is distinct from the
legitimate `empty_result` golden case, which is a real result set: it has its
captured column(s) (`result: Some(columns)`), an empty page
(`page: Some(Page { rows: [], has_more: false })`), `SQLNumResultCols > 0`, and
`SQLFetch` returns `SQL_NO_DATA`. A test uses `bench-floor` to prove the
column/row measurement distinguishes an actually-empty reply from a non-empty
one; the bench non-emptiness itself is proven by counting rows directly.

## No-per-request-construction contract

Observable evidence, not timing:

- The conformance mock's cache builder increments a `#[cfg(test)]` build counter
  (e.g. `static BENCH_BUILDS: AtomicUsize`) on each build; a `#[cfg(test)]` unit
  test in `mock_sidecar.rs` builds the same key twice (through the reply path or
  the builder) and asserts the counter advanced exactly once.
- The perf server does the same with a `#[cfg(test)]` counter on its bench
  cache; a unit test in `server.rs` issues two identical `exec_direct` calls and
  asserts one build.
- The integration parity/row-count tests independently show the cached rows
  reached the host. Timing is never asserted.

## Expected outcomes

Every reply above is a plain success. The host-local consequences the tests
assert:

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `prepare` / `exec_direct` / `execute` (bench, ok) | `SQL_SUCCESS` | none | n/a (tooling; rows compared in code) |
| `fetch` page 2 of `many_rows` (bench, ok) | `SQL_SUCCESS` | none | n/a |
| `exec_direct` (bench-floor) | `SQL_SUCCESS` | none | n/a |
| `SQLNumResultCols` after a floor execute | `SQL_SUCCESS`, count 0 | none | n/a |
| `SQLFetch` after a floor execute | `SQL_ERROR` | `24000` | n/a |
| `SQLNumResultCols` after `empty_result` (bench, ok) | `SQL_SUCCESS`, count equal to the captured columns | none | n/a |

## Tests the coder must write

`test-harness/tests/mock_bench.rs` (new file). Every test function name starts
with `mock_bench` so the acceptance filter `mock_bench` selects them. Each test
creates a `SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")))`,
sets one mode with `set_mode(...)` (or none for `ok`), runs, and drops the config
before the next mode: the environment is process-global and the suite runs
`--test-threads=1`, so one config exists at a time.

| Test | Assertion |
| --- | --- |
| `mock_bench_golden_rows_match` | `bench`: `query_baselines::query_cases().expect(...)` (8 cases); `run_query_cases(&LibraryDriver::default(), &cases)` has `cases.len()` outcomes and every `QueryOutcome.result` is `Ok` — the rows equal the captured golden rows. **Dispatch proof:** `config.reported()` has a line starting with `bench_build ` (only the bench cache emits it), so the assertion fails with "bench dispatch was not taken" if the bench branch is missing. |
| `mock_bench_is_not_empty` | `bench`: direct `DriverApi` on `many_rows`; fetched row count is exactly 147 from one 500-row page (`has_more: false`, no `fetch`); this is the non-vacuity proof. Also asserts a `bench_build ` report line (dispatch proof). |
| `mock_bench_prepared_execute_matches` | `bench`: `prepare` + `execute` `many_rows` yields the same 147 rows and single-page shape as `ok` (covers the prepared-execute path, which `run_query_cases` does not). The bench block also asserts a `bench_build ` report line (dispatch proof). |
| `mock_bench_floor_is_empty` | `bench-floor`: `exec_direct` `many_rows` is `SQL_SUCCESS`; `SQLNumResultCols` reports 0; `SQLFetch` is `SQL_ERROR`/`24000` (successful non-query, no result set). |
| `mock_bench_default_ok_unchanged` | no mode: the same 8 query cases all succeed (`run_query_cases` all `Ok`), proving default `ok` is unchanged; asserts `config.reported()` has **no** `bench_build ` line (default never builds the cache). |

`tools/perf/src/mock/server.rs` `#[cfg(test)] mod tests` (unit, access to the
cache counter):

| Test | Assertion |
| --- | --- |
| `mock_bench_server_parity` | for `QUERY_SMALL`, `QUERY_ROW`, and `QUERY_SCAN` with `scan_rows = 250`, a `bench` session's `exec_direct` reply (result + first-page cells) equals an `ok` session's reply field for field, and the `scan` first page then `fetch` pages match. |
| `mock_bench_server_floor_empty` | a `bench-floor` session's `exec_direct` (and prepared `execute`) is a success with `result: None` and `page: None`; `get_tables`/`get_info` are unchanged. |
| `mock_bench_server_builds_once` | two identical `bench` `exec_direct` calls leave the `#[cfg(test)]` build counter at 1. |
| `mock_bench_server_default_ok` | `PerfSession` constructed with the default mode still satisfies `server_page_boundaries`; catalog/info replies are unchanged. |

## Acceptance commands

The task acceptance command (PowerShell, from the repository root):

```powershell
cargo test -q -p flex-odbc-test-harness mock_bench -- --test-threads=1
```

Full validation before handoff:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc-test-harness mock_bench -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1

cargo build -p flex-odbc-perf
cargo test -p flex-odbc-perf
cargo clippy -p flex-odbc-perf --all-targets -- -D warnings
```

`tools/perf` stays excluded from the workspace clippy/test invocations
(`scripts/gate.ps1` line ~133 and `scripts/test.ps1` lines ~216/463 pass
`--exclude flex-odbc-perf`); the coder does not edit the scripts. `cargo fmt
--all` still checks the crate, which is why the perf build/test/clippy commands
run explicitly.

## Documentation updates

- `mock_sidecar.rs` module comment (line ~8): add `bench|bench-floor` to the
  mode list and a short paragraph (default `ok`; bench clones a prebuilt
  `Result`/`Page`; bench-floor is the empty control).
- `tools/perf/src/mock/` module/`server.rs` docs: note that `--serve` honors
  `MOCK_SIDECAR_MODE` (`ok` default, `bench`, `bench-floor`).
- At most one clause in `docs/developer/sidecar-guide.md` only if it enumerates the modes;
  it points at the module comment as the full list, so no rewrite.

## Failure / negative table

| Symptom | Meaning |
| --- | --- |
| `bench-floor` returns a column or a row | the floor control is wrong/insensitive; the empty case is not distinguishable |
| `bench` golden rows differ from the capture | parity broken (result/page or paging diverged from `ok`) |
| default `ok` rows differ from the capture | regression in the untouched `ok` path |
| build counter > 1 for a repeated identical key | bench still constructs per request |
| bench `many_rows` returns one 147-row page | paging/remainder parity broken |
| bench serves one raw spelling's page to another spelling | the cache keyed on normalized text instead of the exact raw query |
| the bench report has no `bench_build ` line | the bench dispatch was not taken (the mode fell through to `ok`) |
| bench diverges on a static-cursor or batch execute | bench took the cache path where `ok` must be used unchanged |
| a floor `fetch` returns a page or `SQL_SUCCESS` | floor must have no cursor (`24000` for the successful non-query) |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline JSON, no
  `PENDING_REPLAY` entry, and no `docs/archive/deferred.md` change: there is no captured
  ODBC behavior added by this task.
- Classification: every test above is a host-only tooling fixture
  (`replay: none`, `portability: host`). All run green in their own package
  after implementation: the conformance tests under the acceptance filter, the
  perf unit tests under `cargo test -p flex-odbc-perf`. None is `#[ignore]`.
- Regression is frozen by the acceptance command, the full conformance run, and
  the perf crate's own build/test/clippy, all of which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `mock_bench_golden_rows_match` | host-only tooling | green already (parity guard; the `bench_build` dispatch proof makes it fail if the bench branch is deleted) | **green** |
| `mock_bench_is_not_empty` | host-only tooling | green already (parity guard; `bench_build` dispatch proof) | **green** |
| `mock_bench_prepared_execute_matches` | host-only tooling | green already (parity guard; `bench_build` dispatch proof) | **green** |
| `mock_bench_floor_is_empty` | host-only tooling | red: no `bench-floor` mode | **green** |
| `mock_bench_default_ok_unchanged` | host-only tooling | green already (guards `ok`) | **green** |
| `mock_bench_server_parity` | host-only tooling | red: no bench mode in `--serve` | **green** |
| `mock_bench_server_floor_empty` | host-only tooling | red: no floor mode | **green** |
| `mock_bench_server_builds_once` | host-only tooling | red: no bench cache | **green** |
| `mock_bench_server_default_ok` | host-only tooling | green already (guards `ok`) | **green** |

## Conflicts / pending

- **DirectQuery case count.** The task note says "the 12 DirectQuery cases", but
  `test-data/power-bi/direct-query/direct-query-cases.json` has **9** top-level
  cases (`join-revenue-quantity-rating-filtered`, ...,
  `count-case-orders`); the file is the source of truth. The contract is "every
  case in that file", which is 9 today and grows with the file. Not a spec
  defect.
- **Floor-fetch SQLSTATE corrected to `24000`.** The first draft said a floor
  `SQLFetch` is `HY010`; implementation showed a successful execute with no
  result set leaves the statement executed, so the fetch path reports
  `SQL_ERROR`/`24000`. Evidence: `test-harness/tests/statement_fetch.rs`
  ("fetch after non-query" asserts `24000`) and
  `sdk/src/odbc/ffi/statement.rs` (`mark_executed` on every successful execute).
  `bench-floor` is exactly that successful non-query; the spec now uses `24000`
  throughout, and the `empty_result` distinction is unchanged.
- **Review round 1: parity tests were vacuous as dispatch proofs.** An
  unrecognized `MOCK_SIDECAR_MODE` falls through to the unchanged `ok` path, so
  identical rows would still pass if the `else if mode == "bench"` branches were
  deleted; the three parity tests are green already on pre-change code, not
  red. The tests now assert a `bench_build ` line in `config.reported()`, which
  the mock emits only inside its bench cache builder, so deleting the bench
  dispatch fails them; `mock_bench_default_ok_unchanged` asserts the line is
  absent. The `bench_build` report line is the dispatch proof.
- No capture question and no reference ambiguity: the ODBC reference does not
  decide any behavior here, and the golden rows are the existing capture the
  replay already checks.
