# Result page size: raise `PAGE_SIZE` from 100 to 500 (perf finding P6)

This spec covers queued task `perf-p6-page-size`. It is a **tooling /
performance** change, not an ODBC function capture: there is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY`, and no capture under `tools/sqlserver-baseline/` or
`test-data/expected/`. It adds no ODBC entrypoint, return code, or SQLSTATE, so
it has no reference digest and the coder fetches no reference page. The
governing documents are `docs/audits/performance/agreed-findings.md` (P6),
`docs/adr/0002-ipc-concurrency-cancellation.md` (bounded IPC),
`docs/adr/0016-performance-benchmarking.md` (the benchmark), and
`.claude/rules/wire-protocol.md` (`max_rows` carries the host page size).

## Decision

Raise the host result page from 100 to **500 rows**:

- `sdk/src/odbc/mod.rs`: `pub const PAGE_SIZE: u32 = 500;`.

500 is the smaller of P6's two options (27 % per-row gain versus 30 % at 1,000)
and keeps the first page and the encoded message smallest. 500 is the minimum
that meets the acceptance; 200 would miss it.

**Byte bound.** The host sends `max_rows = PAGE_SIZE` and the sidecar returns at
most that many rows in one `Page`. 500 rows is far under `MAX_MESSAGE_SIZE`
(64 MiB, `sdk/src/ipc/grpc.rs:45`): the widest host catalog is `SQLColumns`
(18 columns) and the perf scan row has 8 columns, so even at ~1 KiB per cell a
500-row page is well under a few MiB. No byte budget is added; P9 must confirm
the wide-table bound before one is.

## Benchmark measurement window (resolves a P6 internal tension)

P6's acceptance is the **raw** report p95 of `mock.scan.bindcol.page`:

> three runs ... give a median p95 for `mock.scan.bindcol.page` at most 80 % of
> 5,143,200 ns (≤ 4,114,560 ns) with a spread at most 1.2×.

That phase currently times one page of `PAGE_SIZE` rows
(`tools/perf/src/mock/scan.rs:34-42`). If the benchmark's page accounting grew
with the host page, a 500-row sample would be ~5× larger (~18–20 ms) and the
acceptance would be unreachable. The 4,114,560 ns target is a **per-100-row**
figure: it is the current p95 with the round trip amortized over five samples
(100 × 38.6 µs of per-row work + 1,281,600 ns / 5 ≈ 4.12 ms).

Therefore the benchmark keeps a **fixed 100-row measurement window** so its
metric stays comparable before and after, while the perf sidecar's default page
(the "duplicate constant") is synced to the host:

- `tools/perf/src/mock/result.rs`: `PAGE_SIZE = 500` (the sidecar's default when
  `max_rows == 0`, synced with the host) **and** a new
  `pub const SCAN_PAGE_ROWS: usize = 100;` — the fixed scan measurement window.
  `QUERY_PAGES` grows from 250 to 750 rows so a second host page still exists
  at `PAGE_SIZE = 500` (the `mock.fetch.page` phase must keep measuring a real
  round trip, not a buffered read).
- `tools/perf/src/mock/scan.rs`: `page_count` / `rows_in_page` use
  `SCAN_PAGE_ROWS` (100), not `PAGE_SIZE`. `expected_counts` and its tests are
  unchanged.
- `tools/perf/src/mock/workload.rs`: `mock.fetch.page`'s reset drains
  `PAGE_SIZE` rows (500), not the hard-coded 100, then times the fetch that
  consumes the first row of page 2 of the now-750-row `perf_pages`.

This is the architect's resolution of P6's "keep the mock's duplicate in sync"
versus its acceptance metric; it is recorded in the task notes.

## Fixture and test fallout

`PAGE_SIZE` is 500, so every fixture or test that encodes the 100-row boundary
must move to the new boundary. Discover the full set with `PAGE_SIZE is 100`,
`2 * 100 + 1`, `102`, `100-row`, `start_row=101`, `past PAGE_SIZE`, and the
`columns-batches` / `many_rows` fixtures; run the suites to confirm none is
missed. Known sites:

- **`test-harness/src/bin/mock_sidecar.rs`**: `DEFAULT_PAGE_ROWS` (the
  conformance mock's default) becomes 500, so `batched_columns` pads
  `columns-batches` to `DEFAULT_PAGE_ROWS + 2 = 502` rows. The
  `golden_many_rows_paginates_at_the_requested_bound` unit test passes an
  explicit `100` and is unaffected; `bench_builds_one_entry_per_key` passes an
  explicit `100` and keeps the bench-remainder coverage.
- **`test-harness/tests/statement_columns.rs`**:
  `statement_columns_fetches_more_than_one_page` now reads 502 rows with the
  tail at `column_501` and still asserts a `fetch` continuation.
- **`test-harness/tests/statement_static_cursor.rs`**: the `columns-batches`
  catalog case pages at 500 (102 → 502 rows; the second page starts at
  `start_row=501`), and the `MANY_QUERY` static-snapshot case must keep paging
  absolute rows at the new size (`MANY_ROW_COUNT` and the row-array size grow so
  the `start_row` assertions still exercise a second page).
- **`MAX_FETCH_ROWS = 2 * 100 + 1`** in the `statement_*` catalog tests
  (`statement_columns`, `statement_tables`, `statement_row_count`,
  `statement_catalog_type_names`, `statement_column_privileges`,
  `statement_foreign_keys`, `statement_get_type_info`,
  `statement_procedure_columns`, `statement_procedures`, `statement_statistics`,
  `statement_table_privileges`) becomes `2 * 500 + 1` (or
  `2 * flex_odbc::odbc::PAGE_SIZE as usize + 1`), with the "PAGE_SIZE is 100"
  comments updated.
- **`test-harness/tests/mock_bench.rs`**: the 147-row `many_rows` golden case now
  fits in one 500-row page, so the `fetch`-count assertions drop to 0 and the
  comments change; the cached-remainder behavior stays covered by
  `bench_builds_one_entry_per_key`.
- **`test-harness/tests/query_fixture_schema.rs`**: the "past PAGE_SIZE = 100"
  comment changes (147 rows is now within one page); the row-count assertions
  stand.
- **`tools/perf/src/mock/result.rs`, `server.rs`**: `pages_bound` and
  `server_page_boundaries` assert 500-row pages (a 250-row scan is one page of
  250) or pass an explicit measurement size where the test is about slicing.

## Docs

Update the stale "100 rows" statements where the file is writable from this
branch: `DEVELOPMENT.md`, `docs/developer/sidecar-guide.md`,
`docs/test-specs/phase-0/perf-mock.md`, and `test-harness/README.md`. ADR 0010
and ADR 0016 describe `PAGE_SIZE` generically; change only a literal 100.
`.claude/rules/wire-protocol.md` and `.claude/rules/odbc-behavior.md` say
`PAGE_SIZE, 100` and a lane may not write under `.claude/`; record an applyable
proposal under `docs/archive/agent-changes/` (the established convention) instead of
editing them.

## Tests the coder must add or update (red first)

This is a tooling fixture, so the tests are the fixture's executable form and
the coder writes them red-first in the implementation commit.

| Test | Kind | Assertion |
| --- | --- | --- |
| `statement_columns_fetches_more_than_one_page` | integration | 502 rows, tail `column_501`, one `fetch` continuation |
| `statement_static_cursor` catalog case | integration | second catalog page at `start_row=501` |
| `statement_static_cursor` snapshot case | integration | second snapshot page at the new absolute row |
| `mock_bench_is_not_empty` / `mock_bench_prepared_execute_matches` | integration | 147 rows, single page, no `fetch`; bench build still taken |
| perf `pages_bound` / `server_page_boundaries` | unit | 500-row server page slicing |
| perf `scan` counts | unit | `expected_counts(250) == [2000, 3, 250, 3]` (100-row measurement window unchanged) |
| `MAX_FETCH_ROWS` bound | integration | catalog reads terminate at `2 * PAGE_SIZE + 1` |

## Acceptance

Red before implementation: the new page-boundary assertions fail against
`PAGE_SIZE = 100`.

After implementation, from the repository root (PowerShell):

```powershell
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo test -q -p flex-odbc-perf
cargo clippy -p flex-odbc-perf --all-targets -- -D warnings
cargo fmt --all -- --check
.\scripts\gate.ps1
```

The P6 acceptance run (three consecutive same-session runs, same tag and
profile, compared against the P6 before numbers):

```powershell
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/audit-mock-after-1.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/audit-mock-after-2.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/audit-mock-after-3.json
```

Pass: median `mock.scan.bindcol.page` p95 ≤ 4,114,560 ns, spread ≤ 1.2×, and
`mock.execute` p95 ≤ 1,488,600 ns. Report the three p95 values; if the host is
too noisy to hit the bound, say so with the numbers rather than loosening it.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline JSON, no
  `PENDING_REPLAY`, and no `docs/archive/deferred.md` change: there is no captured ODBC
  behavior.
- Every changed test is host-only tooling and runs green in its own binary; the
  cross-implementation and golden tiers are unaffected because the wire shape
  does not change (only `max_rows` and the served page length).
