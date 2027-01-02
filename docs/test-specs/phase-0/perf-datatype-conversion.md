# Data-type and non-default conversion phases: `mock.convert.query` and `mock.convert.page` (Phase 0, P15)

This spec covers queued task `perf-p15-datatype-conversion` (performance
finding P15). It extends `tools/perf`'s `--target mock` benchmark with two
phases that time a full mixed-type fact query through the real host, using a
non-default `SQLGetData` target for every column (the full-query phase) and a
non-default `SQLBindCol` target for every column (the bound-page phase).

This is a **tooling** fixture, not an ODBC function capture. There is no SQL
Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
baseline JSON, no `PENDING_REPLAY` work, and no change under
`tools/sqlserver-baseline/`, `test-data/expected/`, `docs/archive/deferred.md`,
`sdk/`, `proto/`, `samples/`, or the conformance mock (`test-harness/`). It adds
no ODBC entrypoint, return code, or SQLSTATE. The tester artifact is this spec
(plus the `perf-mock.md` and `perf-dm-nightly.md` phase-count updates); the
coder writes the executable tests red-first in the implementation commit.

## Scope

In scope:

- one new mock query, `select ... from perf_convert`, with a 500-row result
  generated on demand from expression salts;
- the two phases `mock.convert.query` and `mock.convert.page`, both one sample
  per iteration and both honoring `--iterations`/`--warmup`, with no per-call
  clocks;
- the fourteen column bindings and buffers in the table below;
- `tools/perf/src/mock/mod.rs` `PHASES` 16 → 21 and the phase registration in
  `tools/perf/tests/mock_acceptance.rs`;
- the tests and acceptance below.

Out of scope (unchanged): the existing 16 phases and their measurement, the
report schema, the machine tag, the calibrator (`mock.calibrate.cpu`, with the
`mock.env.parallel` fallback), the CLI,
the scan phases, the `MOCK_SIDECAR_MODE` modes, the sidecar target, `--dm`, and
any driver behavior. P15 is benchmark coverage only; it fixes no conversion
code.

## Normative sources

- The architect's settled plan for `perf-p15-datatype-conversion` (two phases,
  one sample per iteration, a 500-row query, the column shape, the named
  conversions, the acceptance runs).
- `docs/developer/conversion-matrix.md` **Matrix 1** (SQL source → C target): the
  authoritative host conversion matrix. Every chosen pair below is `ok`; the
  buffer table states the `01004`/`22003`/`22018` conditions the buffers avoid.
- `docs/test-specs/phase-0/perf-mock.md`: the mock target, the sidecar
  contract, the report schema, the phase/measurement conventions, and the
  reference digests this spec reuses. Where this spec is silent, `perf-mock.md`
  governs.
- `docs/test-specs/phase-0/perf-local.md`: the metric and report conventions.
- `docs/adr/0016-performance-benchmarking.md`: the benchmark design.
- `.claude/rules/odbc-behavior.md`: the host behavior of `SQLGetData`,
  `SQLFetch`, `SQLBindCol`, and `SQLExecDirect` on this build.

## Reference

- [SQLGetData Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
- [SQLExecDirect Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17)
- [SQLFetch Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)
- [SQLBindCol Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)

## Reference digest

Reused verbatim from `docs/test-specs/phase-0/perf-mock.md`. **No page was
fetched for this spec**: every chosen SQL → C pair is `ok` in Matrix 1, every
expected return is `SQL_SUCCESS`, and the Returns, SQLSTATE, and argument rules
below already settle the calls these phases time. The NULL-cell rule is quoted
from the Appendix D general rule in `conversion-matrix.md`: "Although it's not
shown in the tables, the driver returns `SQL_NULL_DATA` in the buffer specified
by the *StrLen\_or\_IndPtr* argument when the SQL data value is `NULL`."

### SQLGetData

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (the rows these phases rely on)

When **SQLGetData** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | Not all of the data for the specified column, *Col_or_Param_Num*, could be retrieved in a single call to the function. SQL_NO_TOTAL or the length of the data remaining in the specified column prior to the current call to **SQLGetData** is returned in \**StrLen_or_IndPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) For more information on using multiple calls to **SQLGetData** for a single column, see "Comments." |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 07009 | Invalid descriptor index | The value specified for the argument *Col_or_Param_Num* was 0, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_OFF. The value specified for the argument *Col_or_Param_Num* was greater than the number of columns in the result set. |
| 24000 | Invalid cursor state | The function was called without first calling **SQLFetch** or **SQLFetchScroll** to position the cursor on the row of data required. |
| HY003 | Program type out of range | The argument *TargetType* was not a valid data type, SQL_C_DEFAULT, SQL_ARD_TYPE (in case of retrieving column data), or SQL_APD_TYPE (in case of retrieving parameter data). |
| HY009 | Invalid use of null pointer | (DM) The argument *TargetValuePtr* was a null pointer. |
| HY010 | Function sequence error | The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the SQL data type of the corresponding column. |

#### Argument rules

*TargetValuePtr* [Output] Pointer to the buffer in which to return the data.
*TargetValuePtr* cannot be NULL.

*BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes. The
driver uses *BufferLength* to avoid writing past the end of the
\**TargetValuePtr* buffer when returning variable-length data. When the driver
returns fixed-length data, such as an integer or a date structure, the driver
ignores *BufferLength* and assumes the buffer is large enough to hold the data.

*StrLen_or_IndPtr* [Output] Pointer to the buffer in which to return the length
or indicator value. If this is a null pointer, no length or indicator value is
returned. This returns an error when the data being fetched is NULL.

### SQLExecDirect / SQLExecDirectW

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NEED_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, SQL_NO_DATA, SQL_INVALID_HANDLE, or SQL_PARAM_DATA_AVAILABLE.

#### SQLSTATE (compact: the success-path rows the benchmark's setup relies on)

When **SQLExecDirect** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for an input/output or output parameter resulted in the truncation of nonblank character or non-NULL binary data. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY009 | Invalid use of null pointer | (DM) \**StatementText* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL_NTS. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |

#### Argument rules

*StatementHandle* [Input] Statement handle.

*StatementText* [Input] SQL statement to be executed.

*TextLength* [Input] Length of \**StatementText* in characters.

The wide form (`SQLExecDirectW`) shares the Returns and SQLSTATE behavior; its
*StatementText* is UTF-16LE and *TextLength* counts `SQLWCHAR` units. These
phases use the ANSI form and pass ASCII SQL, so no wide result matrix is
involved.

### SQLFetch

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (compact: the success/boundary rows relied on)

When **SQLFetch** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | String or binary data returned for a column resulted in the truncation of nonblank character or non-NULL binary data. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | The *StatementHandle* was in an executed state but no result set was associated with the *StatementHandle*. |
| HY010 | Function sequence error | (DM) The specified *StatementHandle* was not in an executed state. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* in **SQLBindCol** and the SQL data type of the corresponding column. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |

#### Argument rules

*StatementHandle* [Input] Statement handle.

### SQLBindCol

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (compact: the success-path rows relied on)

When **SQLBindCol** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated
SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType*
of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return code
associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07009 | Invalid descriptor index | The value specified for the argument *ColumnNumber* exceeded the maximum number of columns in the result set. |
| HY003 | Invalid application buffer type | The argument *TargetType* was neither a valid data type nor SQL_C_DEFAULT. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. |
| HY090 | Invalid string or buffer length | (DM) The value specified for the argument *BufferLength* was less than 0. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the driver-specific SQL data type of the corresponding column. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |

#### Argument rules

*ColumnNumber* [Input] Number of the result set column to bind. Columns are
numbered in increasing column order starting at 0, where column 0 is the
bookmark column. If bookmarks are not used - that is, the
SQL_ATTR_USE_BOOKMARKS statement attribute is set to SQL_UB_OFF - then column
numbers start at 1.

*TargetValuePtr* [Deferred Input/Output] Pointer to the data buffer to bind to
the column. If *TargetValuePtr* is a null pointer, the driver unbinds the data
buffer for the column.

*BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes. When
the driver returns fixed-length data, such as an integer or a date structure,
the driver ignores *BufferLength* and assumes the buffer is large enough to
hold the data.

*StrLen_or_IndPtr* [Deferred Input/Output] Pointer to the length/indicator
buffer to bind to the column.

## The query

One new mock query, matched exactly like every other mock query (trimmed and
lowercased). It is a single line; `result.rs` stores it as `QUERY_CONVERT`.

```text
select n * 1000003 + 7 as order_id, n * 7919 + 101 as invoice_id, n * 17 + 3 as quantity, mod(n - 1, 8) as warehouse_code, cast(n * 0.37 + 12.5 as decimal(12,2)) as unit_price, cast(n * 25000.19 + 0.99 as decimal(12,2)) as revenue, cast(null as integer) as promo_id, cast(date '2024-01-01' + (n - 1) * interval '1' day + (n + 510) * interval '1' minute as timestamp) as order_ts, date '2024-01-01' + n * interval '1' day as ship_date, time '06:00:00' + n * interval '1' second as delivery_time, status, country, category, notes from perf_convert
```

- **ANSI/ODBC standard.** The text is authored in the ANSI form the host's
  normalizer produces (ADR 0017 §3), not in ODBC escapes: the host rewrites
  `{d '...'}`/`{t '...'}`/`{ts '...'}` to `DATE`/`TIME`/`TIMESTAMP` literals
  before the wire, so the escape form would not match the sidecar's exact
  normalized text. `DATE`/`TIME` literals, `INTERVAL`, `CAST`, `MOD`, and
  `NULL` are standard SQL; the normalizer passes them through unchanged and
  idempotently. The benchmark sends the constant as written.
- **No fixture table, no materialized data.** `perf_convert` is the
  self-describing label for the generated fact rows; the mock sidecar does not
  parse SQL. It matches this exact normalized text and its row generator
  carries the same salts. `status`, `country`, `category`, and `notes` are
  bare columns whose repeating values the table below fixes.
- **Self-describing salts.** The fact expressions carry their salts
  (`n * 1000003 + 7`, `n * 17 + 3`, `cast(n * 0.37 + 12.5 as decimal(12,2))`,
  the `n`-day and `n`-second date/time offsets), so the workload reads without
  a separate data file.
- **500 rows = one host page.** `PAGE_SIZE = 500`
  (`sdk/src/odbc/mod.rs`), so the result is exactly one page: `first_row 1`,
  `row_count 500`, `has_more false`. The bound-page phase therefore times one
  page with no `fetch` round trip, and the full-query phase includes exactly
  one round trip (the execute) and none for paging. A larger result would put
  a `fetch` round trip inside the page clock and mix IPC cost into the
  conversion measurement; a smaller one would leave the page phase under one
  full page. If `PAGE_SIZE` changes, change the query's row count with it and
  update the anchors below.
- The existing queries (`perf_small`, `perf_pages`, `perf_row`, `perf_scan`,
  and the customers queries) and their rows are unchanged; an unknown query
  still answers `42000`/`"unknown query"`.

## Columns and conversions

Fourteen columns, in result order. `Column` fields are `name`, `type_code`,
`column_size`, `decimal_digits`, `nullable`. Every pair is `ok` in Matrix 1.

| # | Name | SQL type (`type_code`) | `column_size` | `decimal_digits` | Nullable | C target | Why this is a common client pattern |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `order_id` | `SQL_BIGINT` -5 | 19 | 0 | no | `SQL_C_DOUBLE` | An analytics client plots or averages a large key as a double (exact below 2^53). |
| 2 | `invoice_id` | `SQL_BIGINT` -5 | 19 | 0 | no | `SQL_C_CHAR` | A large exact key rendered as text for a JSON/CSV export. |
| 3 | `quantity` | `SQL_INTEGER` 4 | 10 | 0 | no | `SQL_C_CHAR` | A small counter rendered as text for display. |
| 4 | `warehouse_code` | `SQL_INTEGER` 4 | 10 | 0 | no | `SQL_C_DOUBLE` | A small dimension code aggregated as a double. |
| 5 | `unit_price` | `SQL_DECIMAL` 3 | 12 | 2 | no | `SQL_C_CHAR` | Money must be exact text, never a float. |
| 6 | `revenue` | `SQL_DECIMAL` 3 | 12 | 2 | no | `SQL_C_DOUBLE` | A charting/statistics client reads a money measure as a double. |
| 7 | `promo_id` | `SQL_INTEGER` 4 | 10 | 0 | **yes** | `SQL_C_SLONG` | A nullable dimension key read with `SQL_NULL_DATA`. |
| 8 | `order_ts` | `SQL_TYPE_TIMESTAMP` 93 | 19 | 0 | no | `SQL_C_CHAR` | A timestamp formatted as text in the ODBC canonical form. |
| 9 | `ship_date` | `SQL_TYPE_DATE` 91 | 10 | 0 | no | `SQL_C_CHAR` | A date formatted as text (`YYYY-MM-DD`). |
| 10 | `delivery_time` | `SQL_TYPE_TIME` 92 | 8 | 0 | no | `SQL_C_CHAR` | A time-of-day formatted as text (`HH:MM:SS`). |
| 11 | `status` | `SQL_VARCHAR` 12 | 8 | 0 | no | `SQL_C_SLONG` | A legacy status code stored as numeric text and read as an integer. |
| 12 | `country` | `SQL_VARCHAR` 12 | 2 | 0 | no | `SQL_C_WCHAR` | An ANSI column read into a wide (Unicode) application buffer. |
| 13 | `category` | `SQL_WVARCHAR` -9 | 16 | 0 | no | `SQL_C_CHAR` | A wide column read into an ANSI application buffer (ASCII text). |
| 14 | `notes` | `SQL_VARCHAR` 12 | 64 | 0 | no | `SQL_C_CHAR` | A short free-text column read as ANSI text (well under 255 characters). |

Shape: seven numeric columns (1-7) against four text columns (11-14), three
datetimes (8-10), three short dimensional strings (11-13), and one notes
column. Exactly one cell of each row is NULL (`promo_id`); every other cell is
non-NULL. There is no wide or large text column and no full SQL-type × C-type
matrix: one conversion per column, and the two permitted additions
(`SQL_INTEGER` → `SQL_C_DOUBLE`, `SQL_BIGINT` → `SQL_C_CHAR`) keep the set
realistic.

## Deterministic values

For a 1-based row index `n` (1..=500), every cell is a pure function of `n`:

| Column | Value |
| --- | --- |
| `order_id` | integer `1_000_003 * n + 7` |
| `invoice_id` | integer `7_919 * n + 101` |
| `quantity` | integer `17 * n + 3` |
| `warehouse_code` | integer `(n - 1) % 8` (0..7) |
| `unit_price` | decimal unscaled `37 * n + 1250`, scale 2 |
| `revenue` | decimal unscaled `2_500_019 * n + 99`, scale 2 |
| `promo_id` | NULL (every row) |
| `order_ts` | timestamp `2024-01-01 + (n - 1) days`, time `08:30:00 + n minutes`, fraction 0 |
| `ship_date` | date `2024-01-01 + n days` |
| `delivery_time` | time `06:00:00 + n seconds`, fraction 0 |
| `status` | `["10", "20", "30", "40"][(n - 1) % 4]` |
| `country` | `["US", "CA", "DE", "FR"][(n - 1) % 4]` |
| `category` | `["hardware", "software", "services"][(n - 1) % 3]` |
| `notes` | text `note {n}` |

Fact values (1-6, 8-10, 14) differ on every row; the dimension codes and
strings (4, 11-13) repeat from small sets.

Anchors (2024 is a leap year; the order date crosses into 2025 at `n = 367`):

| Column | Row 1 | Row 366 | Row 500 |
| --- | --- | --- | --- |
| `order_id` | 1000010 | 366001105 | 500001507 |
| `invoice_id` | 8020 | 2898455 | 3959601 |
| `quantity` | 20 | 6225 | 8503 |
| `warehouse_code` | 0 | 5 | 3 |
| `unit_price` (text) | `12.87` | `147.92` | `197.50` |
| `revenue` (text) | `25001.18` | `9150070.53` | `12500095.99` |
| `promo_id` | NULL | NULL | NULL |
| `order_ts` (text) | `2024-01-01 08:31:00` | `2024-12-31 14:36:00` | `2025-05-14 16:50:00` |
| `ship_date` (text) | `2024-01-02` | `2025-01-01` | `2025-05-15` |
| `delivery_time` (text) | `06:00:01` | `06:06:06` | `06:08:20` |
| `status` (text → integer) | `10` → 10 | `20` → 20 | `40` → 40 |
| `country` | `US` | `CA` | `FR` |
| `category` | `hardware` | `services` | `software` |
| `notes` | `note 1` | `note 366` | `note 500` |

The double targets are exact below 2^53: `order_id` and `warehouse_code`
convert with `value as f64`; `revenue` converts with
`unscaled as f64 / 100.0` (the host's `decimals_as_f64`), so tests compare the
eight little-endian bytes against that expression.

## Phases and timed call sequences

`PAGE_SIZE = 500`. Each convert phase allocates its own fresh environment
(`SQLAllocHandle(SQL_HANDLE_ENV)`, `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION,
SQL_OV_ODBC3)`), DBC, connection, and statement outside every clock, mirroring
the scan phases, so the existing phases' setup and measurement are untouched.
Connection string is `"DSN=mock;"` with `SQL_DRIVER_NOPROMPT`; the driver key
is the `DriverConfigFixture`'s. Both phases run `warmup` unrecorded samples and
then `iterations` recorded samples with `measure` (reset outside the clock, one
`Instant` per sample), so `samples == iterations`; there are no per-call
clocks.

The full report order (21 phases; the two new phases are inserted after
`mock.calibrate.cpu`, before the four scan phases, because they honor
`--iterations`/`--warmup`; the scan phases and the two `mock.lob.*` phases stay
last):

```text
mock.env.handshake, mock.connect, mock.prepare, mock.execute,
mock.fetch.page, mock.getdata.small, mock.bindcol.small,
mock.catalog.tables, mock.info.dbms, mock.wide.exec_direct,
mock.wide.info, mock.env.parallel, mock.calibrate.cpu,
mock.convert.query, mock.convert.page, mock.scan.getdata.call,
mock.scan.getdata.page, mock.scan.bindcol.call, mock.scan.bindcol.page,
mock.lob.getdata.page, mock.lob.getdata.call
```

| Phase | Timed call sequence (one sample) | Reset outside the clock |
| --- | --- | --- |
| `mock.convert.query` | one `SQLExecDirect(stmt, QUERY_CONVERT, SQL_NTS)`, then `SQLFetch` for each of the 500 rows and, on each row, one `SQLGetData` per column (14 calls) with the buffer table's target | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `mock.convert.page` | one `SQLFetch` per row for the 500 rows of one page, writing the 14 `SQLBindCol` bindings | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |

- `mock.convert.query` measures the full mixed-type fact query: the execute
  round trip, the 500 host-local fetches, and the 7,000 `SQLGetData`
  conversions. The statement is allocated in setup; `SQLPrepare` is not used.
  After `SQL_CLOSE` a directly executed statement is idle, so the next
  iteration's `SQLExecDirect` is valid; the first iteration's close succeeds
  with no cursor and sends nothing.
- `mock.convert.page` measures exactly one page of bound conversion: setup does
  `SQLPrepare(QUERY_CONVERT)` and binds all 14 columns once (`SQLBindCol`
  survives `SQLExecute` and `SQL_CLOSE`), so the clock contains only the 500
  `SQLFetch` calls that write the 14 bindings per row. The reset executes the
  prepared query, so the first page is buffered before the clock; 500 rows is
  one page with `has_more false`, so no `SQLFetch` inside the clock sends a
  `fetch` request.
- The two phases are produced by a new `tools/perf/src/mock/convert.rs`
  (`pub const PHASES: [&str; 2]`, `pub fn run(transport, connection_text,
  iterations, warmup) -> Vec<PhaseSamples>`), called from `mock::run` between
  `workload::run` and `scan::run`. `tools/perf/src/mock/mod.rs` `PHASES` becomes
  21 in the order above. `CALIBRATOR` becomes `mock.calibrate.cpu` (with the
  `mock.env.parallel` fallback in `report::compare`'s preference list).

## Buffers and bindings

`SQLLEN` indicators; `SQL_C_SLONG` and `SQL_C_DOUBLE` are fixed targets (the
driver ignores `BufferLength` and writes 4 or 8 bytes), character targets use
`BufferLength` bytes and report the converted byte count. The buffers hold the
whole form, so no `01004` (right truncation), `22003` (whole-part loss), or
`22018` (non-numeric text into a numeric target) occurs.

| # | Column | C target | Buffer | Row 1 value / indicator | Row 500 value / indicator | Matrix 1 cell |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | `order_id` | `SQL_C_DOUBLE` | 8 bytes | `1000010.0` / 8 | `500001507.0` / 8 | exact numeric → FLOAT/DOUBLE `ok` |
| 2 | `invoice_id` | `SQL_C_CHAR` | 24 bytes | `8020` / 4 | `3959601` / 7 | exact numeric → CHAR `ok` |
| 3 | `quantity` | `SQL_C_CHAR` | 16 bytes | `20` / 2 | `8503` / 4 | exact numeric → CHAR `ok` |
| 4 | `warehouse_code` | `SQL_C_DOUBLE` | 8 bytes | `0.0` / 8 | `3.0` / 8 | exact numeric → FLOAT/DOUBLE `ok` |
| 5 | `unit_price` | `SQL_C_CHAR` | 32 bytes | `12.87` / 5 | `197.50` / 6 | exact numeric → CHAR `ok` |
| 6 | `revenue` | `SQL_C_DOUBLE` | 8 bytes | `2500118.0 / 100.0` / 8 | `1250009599.0 / 100.0` / 8 | exact numeric → FLOAT/DOUBLE `ok` |
| 7 | `promo_id` | `SQL_C_SLONG` | 4 bytes | buffer untouched / `SQL_NULL_DATA` (-1) | buffer untouched / `SQL_NULL_DATA` (-1) | NULL cell `ok` |
| 8 | `order_ts` | `SQL_C_CHAR` | 32 bytes | `2024-01-01 08:31:00` / 19 | `2025-05-14 16:50:00` / 19 | timestamp → CHAR `ok` |
| 9 | `ship_date` | `SQL_C_CHAR` | 16 bytes | `2024-01-02` / 10 | `2025-05-15` / 10 | date → CHAR `ok` |
| 10 | `delivery_time` | `SQL_C_CHAR` | 16 bytes | `06:00:01` / 8 | `06:08:20` / 8 | time → CHAR `ok` |
| 11 | `status` | `SQL_C_SLONG` | 4 bytes | `10` / 4 | `40` / 4 | character → integer `ok` (numeric text) |
| 12 | `country` | `SQL_C_WCHAR` | 16 bytes | `US` (UTF-16LE, 4 bytes) / 4 | `FR` / 4 | character → WCHAR `ok` |
| 13 | `category` | `SQL_C_CHAR` | 32 bytes | `hardware` / 8 | `software` / 8 | character → CHAR `ok` |
| 14 | `notes` | `SQL_C_CHAR` | 64 bytes | `note 1` / 6 | `note 500` / 8 | character → CHAR `ok` |

Buffer sizes are minimums: `order_ts` needs 20 bytes (19 characters plus the
terminator) and `ship_date` 11, `delivery_time` 9, `invoice_id` 8,
`unit_price` 7; the table's sizes leave headroom without crossing a page or a
message bound. The fixed-target buffers are the C type's size. The NULL cell's
data buffer is left untouched; tests pre-fill it with a sentinel to prove that.
`SQLBindCol` uses the same fourteen targets in the same order for
`mock.convert.page`.

## Expected sample counts

- `mock.convert.query`: `samples == iterations` (30 at the acceptance command),
  one sample per full query.
- `mock.convert.page`: `samples == iterations`, one sample per page.
- `--warmup` runs the same reset + timed sequence unrecorded and is not
  recorded. `--scan-rows` and `--environments` do not affect either phase.
- Every other phase's sample count is unchanged: the eleven small phases,
  `mock.env.parallel`, and `mock.calibrate.cpu` use `iterations`; the four scan
  phases keep `--scan-rows`-derived counts; the two `mock.lob.*` phases keep
  their fixed counts (30 and 2,400).

## Report changes

`schema` stays `1`, the per-phase shape is unchanged, `mode`/`target`/
`transport`/`machine_tag` are unchanged, and the comparison/calibrator behavior
is unchanged by P15 (the calibrator preference list is specified in
`perf-dm-nightly.md`). Only the `phases` array grows from 16 to 21 entries, in
the order above.

## Expected outcomes

Every timed and setup call returns `SQL_SUCCESS`; any other return aborts the
run with a stderr message and exit 1 (the existing `check`/`capture_panic`
path). `SQL_SUCCESS_WITH_INFO` is not expected: the buffers hold every whole
form. The NULL read returns `SQL_SUCCESS` with `SQL_NULL_DATA` in the
indicator, not an error and no SQLSTATE.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `SQLAllocHandle(ENV/DBC/STMT)`, `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION)`, `SQLDriverConnect("DSN=mock;")` | `SQL_SUCCESS` | none | n/a (tooling) |
| `SQLPrepare(QUERY_CONVERT)` (page setup) | `SQL_SUCCESS` | none | n/a |
| `SQLBindCol` (14 targets, page setup) | `SQL_SUCCESS` | none | n/a |
| `SQLExecDirect(QUERY_CONVERT)` (query phase, timed) | `SQL_SUCCESS` | none | n/a |
| `SQLExecute` (page reset, outside the clock) | `SQL_SUCCESS` | none | n/a |
| `SQLFetch` (500 per sample, both phases) | `SQL_SUCCESS` | none | n/a |
| `SQLGetData` (14 targets per row, query phase) | `SQL_SUCCESS` | none | n/a |
| `SQLFreeStmt(SQL_CLOSE)` (reset, both phases) | `SQL_SUCCESS` | none | n/a |
| `SQLDisconnect`, `SQLFreeHandle(STMT/DBC/ENV)` (teardown) | `SQL_SUCCESS` | none | n/a |

## Tests the coder must write

This is a tooling fixture, so the tests are the fixture's executable form. The
coder writes them red-first in the implementation commit and reports the
red→green evidence. Unit tests live in `tools/perf/src/**`; integration tests
use `env!("CARGO_BIN_EXE_flex-odbc-perf")` and, for the row/conversion proof,
one `GrpcCommandServer` with the `Linked` transport (the shape
`mock_acceptance.rs::dll_transport_parity` already uses).

| Test | Kind | Assertion |
| --- | --- | --- |
| `convert_result_shape` | unit (`result.rs`) | `result(QUERY_CONVERT)` is the 14 columns of the table with exact `name`/`type_code`/`column_size`/`decimal_digits`/`nullable`; `row_count(QUERY_CONVERT, …) == Some(500)`; `page(QUERY_CONVERT, 1, 500, …)` is `first_row 1`, `row_count 500`, `has_more false`; an unknown query is still `None` |
| `convert_deterministic_rows` | unit (`result.rs`) | rows 1, 366, and 500 have the anchor cells exactly (integer, decimal unscaled/scale, date/time/timestamp components, text, NULL) |
| `server_convert_query` | unit (`server.rs`) | `exec_direct` of `QUERY_CONVERT` returns the 14-column result and one 500-row page with `has_more false`; a following `fetch` returns an empty page (`row_count 0`, `has_more false`) and the existing queries still answer |
| `convert_phase_names` | unit (`convert.rs`) | `convert::PHASES` is `["mock.convert.query", "mock.convert.page"]`; `crate::mock::PHASES.len() == 28` and the names are the current 28-name order in `perf-mock.md` (also `workload.rs` asserts `crate::mock::PHASES.len() == 28`, and `convert.rs`'s `ALL` has 28 names) |
| `convert_phase_sample_counts` | integration | a `--target mock --library --iterations 1 --warmup 0 --scan-rows 250 --environments 2 --out <temp>` run (no `--skip-lob`) exits 0; the report has 28 phase names in order; `mock.convert.query` and `mock.convert.page` each have `samples == 1` and finite non-negative metrics; the four scan phases keep `2000/3/250/3` and the two LOB phases `30/2400` |
| `convert_rows_and_bindcol_parity` | integration | one sidecar via `Linked`: `SQLExecDirect(QUERY_CONVERT)`, 500 fetches, read all 14 columns with the buffer table; row 1 and row 500 buffers/indicators equal the table; `promo_id` is `SQL_NULL_DATA` with its buffer untouched; every call is `SQL_SUCCESS` (no `01004`/`22003`/`22018`); a second statement that binds the same 14 targets and fetches rows 1 and 500 yields byte-identical buffers/indicators (the page path matches the getdata path) |
| `mock_report_covers_phases` (update) | integration | the phase-name list is the 26 non-LOB names in order (`--skip-lob`); every phase outside the four scan phases (including the two convert phases and `mock.calibrate.cpu`) has `samples == iterations`; metrics finite |

Red evidence: before implementation these tests fail because `QUERY_CONVERT` is
unknown (`42000`) and the report has 16 phases without `mock.convert.*`.

## Acceptance

Red before implementation (the coder adds the tests first):

```powershell
cargo test -p flex-odbc-perf
cargo run -q -p flex-odbc-perf -- --target mock --library --iterations 1 --warmup 0
```

After implementation, from the repository root:

```powershell
cargo test -p flex-odbc-perf
cargo run -q -p flex-odbc-perf -- --target mock --library --iterations 3 --warmup 1 --scan-rows 250 --environments 2 --out target/perf/convert-check.json
cargo clippy -p flex-odbc-perf --all-targets -- -D warnings
cargo fmt --all -- --check
```

The P15 acceptance: three consecutive runs of the canonical mock command on
one machine tag and profile (the command overwrites the same report path each
run; capture each run's stderr summary, or copy the report aside, before the
next run):

```powershell
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/datatype-baseline.json
```

Pass:

- both new phases are present with `samples == 30` and the run exits 0 (every
  call returned `SQL_SUCCESS`);
- every pre-existing phase's p95 in the three runs stays within the operator
  3× p95 quick-function allowance of its before value; report the before value
  and the three after values per phase;
- `cargo test -p flex-odbc-perf`, the clippy and fmt commands, and
  `.\scripts\gate.ps1` (once before handoff; it excludes `flex-odbc-perf` from
  the workspace clippy/test but still checks `cargo fmt --all`) stay green.

Machine tag (identical to the audit run header's; the report records it):
`os=windows`, `os_build=26300`, `arch=x86_64`,
`cpu="AMD64 Family 25 Model 117 Stepping 2, AuthenticAMD"`,
`logical_cores=16`, `ram_bytes=51307216896`,
`rustc="rustc 1.100.1 (20ddd0171 2026-11-25)"`, `cargo_profile=debug`,
`target=mock`, `transport=library`.

Branch base commit: the branch is cut from `origin/main` at `12ba79db` ("P6:
raise the result page size from 100 rows (#727)"), the dependency this task
follows. The lane worktree's local `main` is stale at `becf6c49` ("Perf: make
the local acceptance regression independent of runner speed (#725)"), so
`git merge-base HEAD main` in the lane reports `becf6c49`; `origin/main` is the
base that matters and the P15 record names `12ba79db`.

The architect's P15 record in `docs/audits/performance/agreed-findings.md` must carry
the document's per-finding fields: measurement (the command above, the report
path, the machine tag, the commit, the three runs, and the median p50/p95 and
spread for both new phases), code evidence (`tools/perf/src/mock/convert.rs`,
`result.rs`, `server.rs`, `mod.rs`), the problem (no phase measured a
non-default conversion or a mixed-type fact query), the smallest fix (the two
phases and the query), the expected effect and acceptance metric (new phases
green with one sample per iteration; existing phases within the operator 3×
p95 allowance), the one-PR scope, and the governing ADR/contract (ADR 0016;
`docs/developer/conversion-matrix.md` Matrix 1).

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline JSON, no
  `PENDING_REPLAY` entry, and no `docs/archive/deferred.md` change: there is no
  captured ODBC behavior in this task.
- Classification: every phase and every test is host-only tooling
  (`replay: none`, `portability: host`). All run green in their own binary
  after implementation; none needs a capture, a DLL, or a conformance-mock
  change.
- Regression is frozen by `cargo test -p flex-odbc-perf`, the
  `convert_rows_and_bindcol_parity` in-process run, and the 21-name
  `mock_report_covers_phases` assertion, all of which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `mock.convert.query` | host-only tooling (`replay: none`, `portability: host`) | red: phase absent; `QUERY_CONVERT` unknown | **green**, `samples == iterations` |
| `mock.convert.page` | host-only tooling (`replay: none`, `portability: host`) | red: phase absent | **green**, `samples == iterations` |
| `convert_result_shape` | host-only tooling | red: no `QUERY_CONVERT` | **green** |
| `convert_deterministic_rows` | host-only tooling | red: no `QUERY_CONVERT` | **green** |
| `server_convert_query` | host-only tooling | red: `42000` for `QUERY_CONVERT` | **green** |
| `convert_phase_names` | host-only tooling | red: `PHASES.len() == 16` | **green** |
| `convert_phase_sample_counts` | host-only tooling | red: 16-phase report | **green** |
| `convert_rows_and_bindcol_parity` | host-only tooling | red: `42000` / no bindings | **green** |
| `mock_report_covers_phases` (update) | host-only tooling | red: 16 names | **green** |

## Conflicts / pending

- **No capture questions.** This is tooling with no SQL Server capture and no
  baseline JSON. The reference digests above and Matrix 1 settle every expected
  return, so there is no open question to escalate.
- **The mock is a tooling double.** It matches the exact normalized query text
  and generates the rows from the same salts; it does not evaluate the SQL. A
  real engine would compute the same values from the text, but nothing asserts
  that, and the phase measures the host conversion path, not SQL execution.
- **ANSI form, not ODBC escapes.** The query uses `DATE`/`TIME` literals,
  `INTERVAL`, `MOD`, and `CAST` because the host normalizer rewrites
  `{d ...}`/`{t ...}`/`{ts ...}` escapes to that form before the wire (ADR 0017
  §3); the sidecar's exact-text match requires the post-normalization text.
  This is the skill's "author the ANSI output" rule applied to the wire.
- **Documentation accuracy.** `docs/test-specs/phase-0/perf-mock.md` gains the
  two phases in its table, example, test description, and counts (16 → 21), and
  `docs/test-specs/phase-0/perf-dm-nightly.md`'s "16 phases" acceptance row
  becomes 21 because the DM path uses the same phase list.
