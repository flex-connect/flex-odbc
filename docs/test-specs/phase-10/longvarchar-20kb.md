# Longvarchar 20 KB query case (Phase 10, Part 2 cross-impl)

Plan task: `longvarchar-200kb-fixture` (original case), revised by the
`fix/longvarchar-fixture-table` follow-up. Resolves the fixture gap recorded as
`DEF-2026-12-16-no-200-kb-longvarchar-query-case-for-the` in
`docs/archive/deferred/open.md` (`docs/archive/deferred/archive/2026-12.md` lines 926-942):
the Part 2 wire-evolution cross-impl row asks that the three samples run the
query tier with a long `LONGVARCHAR` case, but no such `test-data/expected`
query case existed.

The original case, `longvarchar_200kb`, captured SQL Server spellings
(`{fn REPEAT(...)}`, `varchar(max)`, `text`) in its query text. The ANSI
profile passes those spellings through unchanged, so a real backend that does
not accept them (the Trino sidecar) rejects the query before the driver's
streaming path is exercised. This revision makes the case portable:

- The query text is pure ANSI: `select long_text from longvarchar_fixture`.
- The 20,000-byte value lives in a fixture table the capture tool creates and
  drops around the `queries` capture, so the query text carries no SQL Server
  type spelling.
- The case is renamed `longvarchar_20kb`; 20,000 bytes still exceeds the
  256-byte `SQLGetData` part-read buffer and the 8,000-byte `varchar(n)` limit,
  so it still forces the streaming/`01004` path without a 200 KB payload.
- The old SQL Server-spelled SQL stays as a negative pass-through fixture:
  the host must forward it unchanged to the sidecar, which owns the rejection.

Query cases are authored as `test-data/expected/<case>.csv` metadata and
captured by the baseline tool's `queries` command; no `ScenarioDefinition` or
`REQUIRED_SCENARIOS` entry is added. The mock sidecar mirror and the three
sample catalogs are updated in the same change.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/scalar-function-escape-sequence?view=sql-server-ver17

## Reference digest

This slice changes a query fixture case, not an ODBC entrypoint; no entrypoint
behavior or SQLSTATE changes. The **SQLExecDirect** / **SQLGetData** contract
the query tier exercises is unchanged and already established by
`docs/test-specs/phase-0/query-fixture-cases.md` and
`docs/test-specs/phase-0/query-fixture-portable-sql.md`. The applicable
standards points:

- A character value longer than the application buffer is read in parts:
  `SQLGetData` returns `SQL_SUCCESS_WITH_INFO` with SQLSTATE `01004` on each
  non-final part and `SQL_SUCCESS` on the final part.
- `SQL_LONGVARCHAR` is ODBC SQL type code `-1`; the driver-defined column size
  is the capture oracle (`2147483647`, nullable `true`).
- The host normalizer forwards text it does not recognize unchanged; a
  non-T-SQL profile (`ansi`) does not rewrite T-SQL spellings, so the sidecar
  owns their acceptance or rejection.

## Authored case and metadata

`test-data/expected/longvarchar_20kb.csv` is authored with only the metadata
lines; the capture tool regenerates the header and row:

```
# name: longvarchar_20kb
# query: select long_text from longvarchar_fixture
```

No `# execAs:` or `# readAs:` is needed: the SQL and data are pure ASCII, so
the case defaults to ANSI `SQLExecDirect` (`execAs: char`) and `SQL_C_CHAR`
(`readAs: char`). `SQLGetData` reads the 20,000-byte value in 256-byte part
reads across the `01004` boundary.

## Fixture table and capture SQL

`tools/sqlserver-baseline/QueryBaselines.cs` creates the fixture table before
the query capture and drops it in `finally`:

```sql
IF OBJECT_ID(N'dbo.longvarchar_fixture', N'U') IS NOT NULL DROP TABLE dbo.longvarchar_fixture;
CREATE TABLE dbo.longvarchar_fixture (long_text text NULL);
INSERT INTO dbo.longvarchar_fixture (long_text)
    VALUES (CAST(REPLICATE(CAST('a' AS varchar(max)), 20000) AS text));
```

The table exists only for the `queries` capture sequence, so it never appears
in the catalog captures (`ScenarioContext.FixtureTables` stays
`customers`/`orders`). `DataLoader.RecreateSchema` also drops a leftover
`dbo.longvarchar_fixture` before recreating the schema, clearing a table left
by a capture that failed before its cleanup.

SQL Server ODBC Driver 18 reports `SQL_LONGVARCHAR` only for `text`/`ntext`;
its `{fn CONVERT(..., SQL_LONGVARCHAR)}` escape maps to `varchar(8000)` and
truncates a 20 KB value, and `varchar(max)` reports `SQL_VARCHAR` (12) with
columnSize 0. The `text` column therefore supplies the captured
`SQL_LONGVARCHAR` metadata, while the query text stays portable ANSI. The
capture deviation (SQL Server `text` reports `SQL_LONGVARCHAR`; the
SQL-standard spelling has no `SQL_LONGVARCHAR` form) is recorded in
`docs/archive/deferred/open.md` as
`DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type`; the ODBC reference
does not pin a driver-defined column size, so the capture is the oracle for
the column metadata.

## Captured metadata and row

The recapture (`dotnet run --project tools\sqlserver-baseline -c Release --
queries`) rewrote every CSV and `query-baselines.json`; only this case changed
and the other nine cases stayed byte-identical.

- Case: `longvarchar_20kb`
- SQL: `select long_text from longvarchar_fixture`
- `ordered`: true; `readAs`/`execAs`: omitted (default `char`)
- One column `long_text`: `typeCode` -1 (`SQL_LONGVARCHAR`), `columnSize`
  2147483647, `decimalDigits` 0, `nullable` true
- One row: one cell of exactly 20,000 ASCII `a` bytes (`a` × 20,000)

## Normalizer fixtures

`test-data/expected/sql-normalization.json`:

- `fixtures.pairs` replaces `golden.longvarchar_200kb` with
  `golden.longvarchar_20kb`:

```json
{
  "name": "golden.longvarchar_20kb",
  "raw": "select long_text from longvarchar_fixture",
  "normalized": "select long_text from longvarchar_fixture"
}
```

- `ansi.cases` adds the negative pass-through case
  `ansi_pass_longvarchar_tsql_spelling`:

```json
{
  "name": "ansi_pass_longvarchar_tsql_spelling",
  "input": "select cast({fn REPEAT(cast('a' as varchar(max)), 200000)} as text) as long_text",
  "expected": "select cast({fn REPEAT(cast('a' as varchar(max)), 200000)} as text) as long_text"
}
```

The mock's `mock_catalog_matches_the_pair_normalized_text` test requires every
`GOLDEN_CASES` entry to match exactly one `golden.*` pair whose `normalized`
equals the mock case SQL byte for byte.

## Test updates

- `test-harness/src/query_baselines.rs`: `longvarchar_20kb` asserts one column
  `long_text` with `type_code` -1, `column_size` 2147483647, `decimal_digits`
  0, `nullable` true, and one row cell of 20,000 `a` bytes.
- `test-harness/tests/query_fixture_schema.rs`: the sorted name list uses
  `longvarchar_20kb`; metadata/row assertions match the above. The
  `readAs`/`execAs` loops default to `char`, correct for this case.
- `test-harness/tests/query_baseline_replay.rs` and
  `test-harness/tests/grpc_conformance.rs`: the name list uses
  `longvarchar_20kb`.
- `test-harness/tests/sql_normalization_seam.rs`: the ANSI profile
  `exec_direct`/`prepare` wire-text test (and the raw-mode and `SQLNativeSql`
  pass-through lists) includes the old SQL Server-spelled SQL and asserts the
  host sends it unchanged to the mock sidecar.
- `test-harness/README.md`: describes `longvarchar_20kb` (one 20,000-byte
  `SQL_LONGVARCHAR` row from `longvarchar_fixture`, `01004` part reads across
  the 256-byte buffer).

## Sample and mock work

- Mock (`test-harness/src/bin/mock_sidecar/mod.rs`): the `GOLDEN_CASES` entry
  uses `select long_text from longvarchar_fixture` with metadata `-1` /
  `2147483647` / `0` / nullable `true` and a computed 20,000-byte row of `a`.
- Rust and C# reduced starters: serve `select long_text from longvarchar_fixture`
  returning one 20,000-byte `SQL_LONGVARCHAR` row, and include
  `longvarchar_20kb` in `scripts/test.ps1` default case selection.
- Java sample: the `QueryCatalog` entry uses the captured schema (-1,
  2147483647, 0, nullable true) and executes the query on H2; `H2Backend`
  creates `dbo.longvarchar_fixture (long_text VARCHAR(20000) NOT NULL)` and
  seeds one 20,000-character row.
- Trino sidecar (sibling repo): its fixture seed creates
  `flex_odbc_test.dbo.longvarchar_fixture (long_text VARCHAR)` with one
  `repeat('a', 20000)` row. Trino has no `LONGVARCHAR` type, so its metadata
  mapping (`SQL_VARCHAR` 12) still differs from the SQL Server capture; that
  is a Trino baseline/skip question, not a query-portability one.

## Expected outcomes

| Case | Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- | --- |
| `longvarchar_20kb` | `SQLExecDirect` | `SQL_SUCCESS` | n/a | fixture SQL, `SQL_NTS` (ASCII) |
| `longvarchar_20kb` | `SQLNumResultCols` | `SQL_SUCCESS` | n/a | 1 |
| `longvarchar_20kb` | `SQLDescribeCol` | `SQL_SUCCESS` | n/a | `long_text`, -1, 2147483647, 0, nullable |
| `longvarchar_20kb` | `SQLFetch` | `SQL_SUCCESS` | n/a | one row |
| `longvarchar_20kb` | `SQLGetData(SQL_C_CHAR)` | `SQL_SUCCESS_WITH_INFO` then `SQL_SUCCESS` | 01004 on non-final parts | assembled cell is 20,000 `a` bytes |
| all ten cases | `compare_query_rows` | `Ok` | n/a | NULL-aware, numeric/boolean normalized |

## Replay plan

- `DriverApi` methods needed: existing `exec_direct`, `num_result_cols`,
  `describe_col`, `fetch`, `get_data` (no new method).
- Replay test location and filter:
  `test-harness/tests/query_fixture_schema.rs` (fixture contract),
  `test-harness/tests/query_baseline_replay.rs::golden_queries_against_the_mock`
  and `test-harness/tests/mock_bench.rs` (mock golden run), and the
  cross-implementation harness `--queries --case longvarchar_20kb` against the
  three samples.
- Classification: query cases are fixtures, not `ScenarioDefinition`s, so
  there are no `replay`/`portability` values and no `PENDING_REPLAY` entries.
  All ten cases are golden.
- `REQUIRED_SCENARIOS` is unchanged (no function scenario is added).

## Verification test matrix

| Tier | Test | Expected |
| --- | --- | --- |
| normalizer | `cargo test -q -p flex-odbc --lib sql_normalize -- --test-threads=1` | green; `golden.longvarchar_20kb` normalizes to the pair and `ansi_pass_longvarchar_tsql_spelling` passes through |
| fixture schema | `cargo test -q -p flex-odbc-test-harness --test query_fixture_schema -- --test-threads=1` | green; ten cases, metadata, 20,000 `a` bytes |
| fixture unit | `cargo test -q -p flex-odbc-test-harness --lib query_baselines -- --test-threads=1` | green |
| mock drift | `cargo test -q -p flex-odbc-test-harness --bin flex-odbc-mock-sidecar mock_catalog_matches_the_pair_normalized_text -- --test-threads=1` | green |
| mock golden | `cargo test -q -p flex-odbc-test-harness --test query_baseline_replay -- --test-threads=1` | green |
| seam | `cargo test -q -p flex-odbc-test-harness --test sql_normalization_seam ansi_profile_exec_direct_prepare_wire_text -- --test-threads=1` | green; the SQL Server-spelled SQL reaches the sidecar unchanged |
| cross-impl | `--queries --case longvarchar_20kb` against Rust, C#, Java samples | streamed, no transport death |

## Conflicts / pending

- SQL Server `text` capture deviation: `{fn CONVERT(..., SQL_LONGVARCHAR)}`
  truncates and `varchar(max)` reports `SQL_VARCHAR` 12 with size 0, so the
  fixture table uses a `text` column for the captured `SQL_LONGVARCHAR` (-1,
  2147483647, nullable true); the query text is portable ANSI. Recorded in
  `docs/archive/deferred/open.md` as
  `DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type`.
- Trino metadata: Trino has no `LONGVARCHAR` type and maps unbounded `varchar`
  to `SQL_VARCHAR` (12), so the captured `-1` / `2147483647` metadata still
  differs on the Trino sidecar; that is tracked separately from this fixture.
