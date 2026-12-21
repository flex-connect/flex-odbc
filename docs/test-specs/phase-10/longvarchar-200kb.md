# Longvarchar 200 KB query case (Phase 10, Part 2 cross-impl)

Plan task: `longvarchar-200kb-fixture`. Resolves the fixture gap recorded as
`DEF-2026-12-16-no-200-kb-longvarchar-query-case-for-the` in
`docs/deferred/open.md` (`docs/deferred/archive/2026-12.md` lines 905-915):
the Part 2 wire-evolution cross-impl row asks that the three samples run the
query tier with a 200 KB `LONGVARCHAR` case, but no such
`test-data/expected` query case existed.

This slice adds one golden query case, `longvarchar_200kb`, to the Part 2
cross-impl tier. Query cases are authored as
`test-data/expected/<case>.csv` metadata and captured by the baseline tool's
`queries` command; no `ScenarioDefinition` or `REQUIRED_SCENARIOS` entry is
added. It changes no `sdk/`, `proto/`, `samples/`, or `scripts/` file and no
function-baseline scenario. The mock sidecar mirror and the three sample
catalogs are the coder's work; after the fixture commit the mock-backed
golden query tests are expected red until the coder adds the case.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/scalar-function-escape-sequence?view=sql-server-ver17

## Reference digest

This slice adds a query fixture case, not an ODBC entrypoint; no entrypoint
behavior or SQLSTATE changes. The **SQLExecDirect** / **SQLGetData** contract
the query tier exercises is unchanged and already established by
`docs/test-specs/phase-0/query-fixture-cases.md` and
`docs/test-specs/phase-0/query-fixture-portable-sql.md`. The applicable
standards points:

- The `{fn ...}` escape is the ODBC scalar-function escape sequence; `REPEAT`
  is one of the ODBC Appendix E string scalar functions. The host normalizer
  unwraps a generic `{fn name(args)}` escape to `name(args)`.
- A character value longer than the application buffer is read in parts:
  `SQLGetData` returns `SQL_SUCCESS_WITH_INFO` with SQLSTATE `01004` on each
  non-final part and `SQL_SUCCESS` on the final part.
- `SQL_LONGVARCHAR` is ODBC SQL type code `-1`; the driver-defined column size
  is the capture oracle (`2147483647`, nullable `true`).

## Authored case and metadata

`test-data/expected/longvarchar_200kb.csv` is authored with only the metadata
lines; the capture tool regenerates the header and row:

```
# name: longvarchar_200kb
# query: select cast({fn REPEAT(cast('a' as varchar(max)), 200000)} as text) as long_text
```

No `# execAs:` or `# readAs:` is needed: the SQL and data are pure ASCII, so
the case defaults to ANSI `SQLExecDirect` (`execAs: char`) and `SQL_C_CHAR`
(`readAs: char`). `SQLGetData` reads the 200,000-byte value in 256-byte part
reads across the `01004` boundary.

## Capture SQL and rationale

The captured SQL is the ODBC-standard form above. SQL Server ODBC Driver 18
reports `SQL_LONGVARCHAR` only for `text`/`ntext`; its
`{fn CONVERT(..., SQL_LONGVARCHAR)}` escape maps to `varchar(8000)` and
truncates a 200 KB value, and `varchar(max)` reports `SQL_VARCHAR` (12) with
columnSize 0. `{fn REPEAT(...)}` is the ODBC Appendix E scalar escape: SQL
Server maps it to `REPLICATE` and returns 200,000 bytes, while the host
normalizer (T-SQL profile) rewrites it to `REPEAT(...)`. H2 2.5.252 accepts
both `varchar(max)` and `text` and returns a 200,000-character String. The
host-normalized wire SQL is therefore:

```sql
select cast(REPEAT(cast('a' as varchar(max)), 200000) as text) as long_text
```

The capture deviation (SQL Server `text` reports `SQL_LONGVARCHAR`; the
SQL-standard spelling has no `SQL_LONGVARCHAR` form) is recorded in
`docs/deferred/open.md` as
`DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type`; the ODBC reference
does not pin a driver-defined column size, so the capture is the oracle for
the column metadata.

## Captured metadata and row

The recapture (`dotnet run --project tools\sqlserver-baseline -c Release --
queries`) rewrote every CSV and `query-baselines.json`; only the new case was
added and the other nine cases stayed byte-identical (`git diff --numstat`:
19 insertions, 0 deletions; `capturedWith` unchanged).

- Case: `longvarchar_200kb`
- SQL: `select cast({fn REPEAT(cast('a' as varchar(max)), 200000)} as text) as long_text`
- `ordered`: true; `readAs`/`execAs`: omitted (default `char`)
- One column `long_text`: `typeCode` -1 (`SQL_LONGVARCHAR`), `columnSize`
  2147483647, `decimalDigits` 0, `nullable` true
- One row: one cell of exactly 200,000 ASCII `a` bytes (`a` × 200,000)

## Normalizer fixture pair

`test-data/expected/sql-normalization.json` `fixtures.pairs` gains one entry
after `golden.wide_text` and before `replay.*`:

```json
{
  "name": "golden.longvarchar_200kb",
  "raw": "select cast({fn REPEAT(cast('a' as varchar(max)), 200000)} as text) as long_text",
  "normalized": "select cast(REPEAT(cast('a' as varchar(max)), 200000) as text) as long_text"
}
```

The mock's `mock_catalog_matches_the_pair_normalized_text` test requires every
`GOLDEN_CASES` entry to match exactly one `golden.*` pair whose `normalized`
equals the mock case SQL byte for byte.

## Fixture test updates (this commit)

- `test-harness/src/query_baselines.rs`: the two 9-case assertions become 10;
  `longvarchar_200kb` asserts one column `long_text` with `type_code` -1,
  `column_size` 2147483647, `decimal_digits` 0, `nullable` true, and one row
  cell of 200,000 `a` bytes.
- `test-harness/tests/query_fixture_schema.rs`: three 9-case assertions become
  10; the sorted name list adds `longvarchar_200kb`; metadata/row assertions
  match the above. The `readAs`/`execAs` loops default to `char`, correct for
  this case.
- `test-harness/tests/query_baseline_replay.rs`: 9 → 10 and the name list adds
  `longvarchar_200kb`.
- `test-harness/tests/mock_bench.rs`: two 9-case assertions become 10.
- `test-harness/README.md`: the expected-cases list becomes ten and describes
  `longvarchar_200kb` (one 200,000-byte `SQL_LONGVARCHAR` row, `01004` part
  reads across the 256-byte buffer).

## Expected coder work

- Mock (`test-harness/src/bin/mock_sidecar/mod.rs`): add a `GOLDEN_CASES`
  entry for the host-normalized query
  `select cast(REPEAT(cast('a' as varchar(max)), 200000) as text) as long_text`
  with metadata `-1` / `2147483647` / `0` / nullable `true` and a computed
  200,000-byte row of `a`; no pair drift and the golden query replay pass.
- Rust and C# reduced starters: serve the host-normalized query
  `select cast(REPEAT(cast('a' as varchar(max)), 200000) as text) as long_text`
  returning one 200,000-byte `SQL_LONGVARCHAR` row, and include
  `longvarchar_200kb` in `scripts/test.ps1` default case selection.
- Java sample: add a `QueryCatalog` entry with the captured schema (-1,
  2147483647, 0, nullable true) that executes the normalized SQL on H2, which
  returns a 200,000-character String; the query tier reads it in parts.

## Expected outcomes

| Case | Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- | --- |
| `longvarchar_200kb` | `SQLExecDirect` | `SQL_SUCCESS` | n/a | fixture SQL, `SQL_NTS` (ASCII) |
| `longvarchar_200kb` | `SQLNumResultCols` | `SQL_SUCCESS` | n/a | 1 |
| `longvarchar_200kb` | `SQLDescribeCol` | `SQL_SUCCESS` | n/a | `long_text`, -1, 2147483647, 0, nullable |
| `longvarchar_200kb` | `SQLFetch` | `SQL_SUCCESS` | n/a | one row |
| `longvarchar_200kb` | `SQLGetData(SQL_C_CHAR)` | `SQL_SUCCESS_WITH_INFO` then `SQL_SUCCESS` | 01004 on non-final parts | assembled cell is 200,000 `a` bytes |
| all ten cases | `compare_query_rows` | `Ok` | n/a | NULL-aware, numeric/boolean normalized |

## Replay plan

- `DriverApi` methods needed: existing `exec_direct`, `num_result_cols`,
  `describe_col`, `fetch`, `get_data` (no new method).
- Replay test location and filter:
  `test-harness/tests/query_fixture_schema.rs` (fixture contract),
  `test-harness/tests/query_baseline_replay.rs::golden_queries_against_the_mock`
  and `test-harness/tests/mock_bench.rs` (mock golden run), and the
  cross-implementation harness `--queries --case longvarchar_200kb` against the
  three samples.
- Classification: query cases are fixtures, not `ScenarioDefinition`s, so
  there are no `replay`/`portability` values and no `PENDING_REPLAY` entries.
  All ten cases are golden. `longvarchar_200kb` outcome: fixture-schema and
  normalizer tests are green now; the mock-backed golden run is **RED**
  intentionally until the coder adds the mock mirror (the mock currently
  routes the unknown query to the customer lookup shape:
  `SQLDescribeCol name Some("customer_id"); expected "long_text"`), and the
  mock drift test is red with `golden. pair count left: 9 right: 8`.
- `REQUIRED_SCENARIOS` is unchanged (no function scenario is added).

## Verification test matrix

| Tier | Test | Expected |
| --- | --- | --- |
| normalizer | `cargo test -q -p flex-odbc --lib sql_normalize -- --test-threads=1` | green (52 passed); `golden.longvarchar_200kb` normalizes to the pair |
| fixture schema | `cargo test -q -p flex-odbc-test-harness --test query_fixture_schema -- --test-threads=1` | green (26 passed); ten cases, metadata, 200,000 `a` bytes |
| fixture unit | `cargo test -q -p flex-odbc-test-harness --lib query_baselines -- --test-threads=1` | green (24 passed) |
| mock drift | `cargo test -q -p flex-odbc-test-harness --bin flex-odbc-mock-sidecar mock_catalog_matches_the_pair_normalized_text -- --test-threads=1` | red until coder: `golden. pair count left: 9 right: 8` |
| mock golden | `cargo test -q -p flex-odbc-test-harness --test query_baseline_replay -- --test-threads=1` | red until coder: `longvarchar_200kb: column 1: SQLDescribeCol name Some("customer_id"); expected "long_text"` |
| cross-impl | `--queries --case longvarchar_200kb` against Rust, C#, Java samples | streamed, no transport death (coder) |

## Conflicts / pending

- The fixture commit intentionally leaves the mock mirror red for the coder
  (precedent: `query-fixture-portable-sql`); the architect records the mock
  and sample work as the implementation commit.
- SQL Server `text` capture deviation: `{fn CONVERT(..., SQL_LONGVARCHAR)}`
  truncates and `varchar(max)` reports `SQL_VARCHAR` 12 with size 0, so the
  case uses `cast(... as text)` for the captured `SQL_LONGVARCHAR` (-1,
  2147483647, nullable true); the host-normalized wire SQL remains portable
  H2 SQL. Recorded in `docs/deferred/open.md` as
  `DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type`.
