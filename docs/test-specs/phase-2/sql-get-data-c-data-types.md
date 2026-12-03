# SQLGetData C data-type conversions (Phase 2)

This spec covers `SQLGetData` with C target types beyond `SQL_C_CHAR` for the
fixture SQL types: `INTEGER`, `DECIMAL`, `FLOAT` (double precision), `BIT`,
`VARCHAR`, `WVARCHAR`, and `TYPE_TIMESTAMP`. It builds on the typed result
values on the wire (PR 1) and the existing `SQL_C_CHAR` slice
(`docs/test-specs/phase-2/sql-get-data.md`). Captured from the SQL Server driver
`SQLSRV32.DLL` 10.00.26100 against SQL Server 16.00.4245.

Out of scope and unchanged by this fixture: `SQLBindCol`, `SQLBindParameter`,
the `SQL...W` entrypoints, `SQL_C_NUMERIC`, `SQL_C_BINARY`, `SQL_C_GUID`, the
interval C types, character-to-numeric/temporal conversions, and
`SQL_C_DEFAULT`.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-bit?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-timestamp?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/default-c-data-types?view=sql-server-ver17

Key points used here (the [SQLGetData
reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)):

- `SQLGetData(StatementHandle, Col_or_Param_Num, TargetType, TargetValuePtr,
  BufferLength, StrLen_or_IndPtr)`; columns are numbered from 1; the buffer
  cannot be NULL (`HY009`); `BufferLength < 0` is `HY090`, 0 is legal.
- Fixed-length C targets (integers, floating point, `SQL_C_BIT`, the date/time
  structs) **ignore `BufferLength`**; the driver writes the size of the C type
  and sets the indicator to that size. Character targets use `BufferLength`
  bytes, NUL-terminate, and report the converted length before truncation.
- Errors and warnings: `01004` string data right truncated
  (`SQL_SUCCESS_WITH_INFO`); `01S07` fractional truncation
  (`SQL_SUCCESS_WITH_INFO`); `22003` numeric value out of range (whole part
  lost, `SQL_ERROR`); `07006` restricted data type attribute violation
  (`SQL_ERROR`, target type is not convertible from the source's family);
  `24000` invalid cursor state; `HY010` function sequence error; `HYC00`
  optional feature (only for driver-specific SQL types).
- A NULL cell sets the indicator to `SQL_NULL_DATA` (`-1`) and returns
  `SQL_SUCCESS`.
- `SQL_C_CHAR` timestamp text is `yyyy-mm-dd hh:mm:ss[.f...]`; bit text is
  `"0"` or `"1"`. The format is not affected by the Windows country/region
  setting.
- `SQL_C_TYPE_TIMESTAMP` is a 16-byte `TIMESTAMP_STRUCT`
  (`year, month, day, hour, minute, second, fraction` where fraction is
  nanoseconds); `SQL_C_TYPE_DATE` is a 6-byte `DATE_STRUCT`. `SQL_C_TYPE_DATE`
  from a timestamp with a nonzero time is `01S07`.
- `SQL_C_DEFAULT` asks the driver to pick the default C type from the source
  SQL type; the default is not captured and is out of scope.
- Once all data for a column has been returned, the next `SQLGetData` is
  `SQL_NO_DATA`, including after a NULL was returned.

## Scenarios

Appended to the end of the `Fetch` domain list (the catalog order stays
insertion-only) and the `Metadata` domain list:

- `get_data_integer_targets` — `INTEGER customer_id` (first row `1`) read with
  `SQL_C_SLONG`, `SQL_C_WCHAR`, and `SQL_C_CHAR` with `BufferLength = 0`. The
  fixed target proves `BufferLength` is ignored; the zero-length character
  target proves the numeric whole-part rule (`22003`).
- `get_data_decimal_targets` — `DECIMAL(10,2) credit_limit` (`5000.00`) read
  with `SQL_C_CHAR`, `SQL_C_DOUBLE`, and `SQL_C_SLONG`.
- `get_data_double_targets` — `FLOAT rating` (`4.5`) read with `SQL_C_DOUBLE`,
  `SQL_C_CHAR`, `SQL_C_CHAR` with `BufferLength = 1` (`22003`), and
  `SQL_C_SLONG` (fraction truncated, `01S07`).
- `get_data_bit_targets` — `BIT active` (`1`) read with `SQL_C_BIT` and
  `SQL_C_CHAR` (`"1"`).
- `get_data_varchar_to_wchar` — `VARCHAR(2) country` (`"US"`) read with
  `SQL_C_WCHAR`.
- `get_data_wvarchar_wchar_truncation` — `WVARCHAR(64) name` (`"Alice"`) read
  with `SQL_C_WCHAR` and a 4-byte buffer (one `SQLWCHAR` plus the terminator,
  `01004`).
- `get_data_timestamp_targets` — `TIMESTAMP created_at`
  (`2023-01-15 10:30:00.000`) read with `SQL_C_CHAR`, `SQL_C_TYPE_TIMESTAMP`,
  `SQL_C_TYPE_DATE` (time truncated, `01S07`), and `SQL_C_SLONG` (undefined
  conversion, `07006`).
- `get_data_null_targets` — the NULL integer column read with `SQL_C_SLONG` and
  `SQL_C_WCHAR`; both set the `SQL_NULL_DATA` indicator.
- `get_data_null_repeated` — the same NULL cell read twice with
  `SQL_C_SLONG`; the first call is `SQL_SUCCESS` with `SQL_NULL_DATA`, the
  second is `SQL_NO_DATA`.
- `describe_col_timestamp`, `describe_col_bit`, `describe_col_double` — the
  source types of the timestamp, bit, and approximate-numeric conversions,
  described with `SQLDescribeCol` over
  `select created_at, active, rating from customers order by customer_id`.

Each multi-conversion scenario reads the first row more than once. A complete
`SQLGetData` consumes the column, and the capture shows `SQLExecDirect` on an
open cursor returns `SQL_ERROR` / `24000`; the scenarios therefore call
`SQLCloseCursor` (captured `SQL_SUCCESS`), re-execute, and fetch before the next
conversion. The `close_cursor`, `exec_direct_2..4`, and `fetch_2..4` steps are
asserted `SQL_SUCCESS` and do not change the captured conversions.

## Target-type matrix

Captured by this fixture (`rating` is `SQL_FLOAT` per the server, not
`SQL_DOUBLE`; both are approximate numeric):

| Source SQL type | C target | Result |
|---|---|---|
| `SQL_INTEGER` | `SQL_C_SLONG` | success, 4-byte `1` |
| `SQL_INTEGER` | `SQL_C_WCHAR` | success, `"1"` |
| `SQL_INTEGER` | `SQL_C_CHAR`, buffer 0 | `22003` |
| `SQL_DECIMAL(10,2)` | `SQL_C_CHAR` | success, `"5000.00"` |
| `SQL_DECIMAL(10,2)` | `SQL_C_DOUBLE` | success, `5000.0` |
| `SQL_DECIMAL(10,2)` | `SQL_C_SLONG` | success, `5000` |
| `SQL_FLOAT` (6) | `SQL_C_DOUBLE` | success, `4.5` |
| `SQL_FLOAT` (6) | `SQL_C_CHAR`, buffer 64 | success, `"4.5"` (format not matched) |
| `SQL_FLOAT` (6) | `SQL_C_CHAR`, buffer 1 | `22003` |
| `SQL_FLOAT` (6) | `SQL_C_SLONG` | `01S07`, `4` |
| `SQL_BIT` | `SQL_C_BIT` | success, 1-byte `1` |
| `SQL_BIT` | `SQL_C_CHAR` | success, `"1"` |
| `SQL_VARCHAR(2)` | `SQL_C_WCHAR` | success, `"US"` |
| `SQL_WVARCHAR(64)` | `SQL_C_WCHAR`, buffer 4 | `01004`, `"A"` |
| `SQL_TYPE_TIMESTAMP` | `SQL_C_CHAR` | success, `"2023-01-15 10:30:00.000"` |
| `SQL_TYPE_TIMESTAMP` | `SQL_C_TYPE_TIMESTAMP` | success, 16-byte struct |
| `SQL_TYPE_TIMESTAMP` | `SQL_C_TYPE_DATE` | `01S07`, 6-byte date |
| `SQL_TYPE_TIMESTAMP` | `SQL_C_SLONG` | `07006` |
| NULL integer | `SQL_C_SLONG` | `SQL_SUCCESS`, indicator `-1` |
| NULL integer | `SQL_C_WCHAR` | `SQL_SUCCESS`, indicator `-1` |
| NULL integer | `SQL_C_SLONG` twice | second call `SQL_NO_DATA` |

The implementation slice (from the approved plan) must also cover the family
members not individually captured; the fixture pins one representative per
source/target family, and the coder adds ABI/conformance coverage for the
rest:

| Source SQL type | C targets required by the slice |
|---|---|
| `INTEGER` | integer family (`STINYINT`…`UBIGINT`), `FLOAT`, `DOUBLE`, `BIT`, `CHAR`, `WCHAR` |
| `DECIMAL` | integer family (fraction `01S07`, whole-digit loss `22003`), `FLOAT`, `DOUBLE`, `BIT`, `CHAR`, `WCHAR` |
| `FLOAT`/`DOUBLE` | `FLOAT`, `DOUBLE` (`22003` out of range), integer family (`01S07`/`22003`), `BIT`, `CHAR`, `WCHAR` |
| `BIT` | `BIT`, integer family, `FLOAT`, `DOUBLE`, `CHAR`, `WCHAR` |
| `VARCHAR`/`WVARCHAR` | `CHAR`, `WCHAR` (encoding only; character-to-numeric/temporal deferred) |
| `TIMESTAMP` | `TYPE_TIMESTAMP`, `TYPE_DATE`, `TYPE_TIME` (`01S07` when truncating), `CHAR`, `WCHAR` |

Fixed-target C sizes used by the capture and the converter:
`SQL_C_CHAR` 1, `SQL_C_WCHAR` 2 (Windows `SQLWCHAR`), `SQL_C_BIT` 1,
`SQL_C_STINYINT`/`SQL_C_UTINYINT` 1, `SQL_C_SSHORT`/`SQL_C_USHORT` 2,
`SQL_C_SLONG`/`SQL_C_ULONG` 4, `SQL_C_SBIGINT`/`SQL_C_UBIGINT` 8,
`SQL_C_FLOAT` 4, `SQL_C_DOUBLE` 8, `SQL_C_TYPE_DATE` 6,
`SQL_C_TYPE_TIME` 6, `SQL_C_TYPE_TIMESTAMP` 16. Type identifiers were verified
against the Windows SDK `um/sql.h`, `um/sqlext.h`, and `um/sqlucode.h`.

## Expected outcomes

From `test-data/expected/function-baselines.json` (87 scenarios; the 12 below
are new). `hex` is the raw C value in native little-endian byte order.
Repositioning `close_cursor`/`exec_direct`/`fetch` steps are omitted from the
table; they all capture `SQL_SUCCESS`.

| Scenario | Step | Call | Return | SQLSTATE | Result | Match |
|---|---|---|---|---|---|---|
| `describe_col_timestamp` | `describe_col` | `SQLDescribeCol(stmt, 1)` on `created_at` | `SQL_SUCCESS` | — | `SQL_TYPE_TIMESTAMP` (93), size 23, scale 3, nullable 0 | return |
| `describe_col_bit` | `describe_col` | `SQLDescribeCol(stmt, 2)` on `active` | `SQL_SUCCESS` | — | `SQL_BIT` (-7), size 1, scale 0, nullable 0 | return |
| `describe_col_double` | `describe_col` | `SQLDescribeCol(stmt, 3)` on `rating` | `SQL_SUCCESS` | — | `SQL_FLOAT` (6), size 53, scale 0, nullable 0 | return |
| `get_data_integer_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_SUCCESS` | — | indicator 4, `hex 01000000` | return, result |
| `get_data_integer_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_WCHAR, 64)` | `SQL_SUCCESS` | — | indicator 2, text `"1"` | return |
| `get_data_integer_targets` | `get_data_3` | `SQLGetData(stmt, 1, SQL_C_CHAR, 0)` | `SQL_ERROR` | `22003` | indicator 0, text `""` (undefined) | return, sql_state |
| `get_data_decimal_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_SUCCESS` | — | indicator 7, text `"5000.00"` | return, result |
| `get_data_decimal_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_DOUBLE, 0)` | `SQL_SUCCESS` | — | indicator 8, `hex 000000000088b340` | return, result |
| `get_data_decimal_targets` | `get_data_3` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_SUCCESS` | — | indicator 4, `hex 88130000` | return, result |
| `get_data_double_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_DOUBLE, 0)` | `SQL_SUCCESS` | — | indicator 8, `hex 0000000000001240` | return, result |
| `get_data_double_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_SUCCESS` | — | indicator 3, text `"4.5"` | return |
| `get_data_double_targets` | `get_data_3` | `SQLGetData(stmt, 1, SQL_C_CHAR, 1)` | `SQL_ERROR` | `22003` | indicator 0, text `""` (undefined) | return, sql_state |
| `get_data_double_targets` | `get_data_4` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_SUCCESS_WITH_INFO` | `01S07` | indicator 4, `hex 04000000` | return, sql_state, result |
| `get_data_bit_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_BIT, 0)` | `SQL_SUCCESS` | — | indicator 1, `hex 01` | return, result |
| `get_data_bit_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_CHAR, 2)` | `SQL_SUCCESS` | — | indicator 1, text `"1"` | return, result |
| `get_data_varchar_to_wchar` | `get_data` | `SQLGetData(stmt, 1, SQL_C_WCHAR, 64)` | `SQL_SUCCESS` | — | indicator 4, text `"US"` | return |
| `get_data_wvarchar_wchar_truncation` | `get_data` | `SQLGetData(stmt, 1, SQL_C_WCHAR, 4)` | `SQL_SUCCESS_WITH_INFO` | `01004` | indicator 10, text `"A"` | return, sql_state |
| `get_data_timestamp_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_SUCCESS` | — | indicator 23, text `"2023-01-15 10:30:00.000"` | return, result |
| `get_data_timestamp_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_TYPE_TIMESTAMP, 0)` | `SQL_SUCCESS` | — | indicator 16, `hex e70701000f000a001e00000000000000` | return, result |
| `get_data_timestamp_targets` | `get_data_3` | `SQLGetData(stmt, 1, SQL_C_TYPE_DATE, 0)` | `SQL_SUCCESS_WITH_INFO` | `01S07` | indicator 6, `hex e70701000f00` | return, sql_state, result |
| `get_data_timestamp_targets` | `get_data_4` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_ERROR` | `07006` | indicator 0 (undefined) | return, sql_state |
| `get_data_null_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_SUCCESS` | — | indicator -1 | return, result |
| `get_data_null_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_WCHAR, 64)` | `SQL_SUCCESS` | — | indicator -1, text null | return, result |
| `get_data_null_repeated` | `get_data` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_SUCCESS` | — | indicator -1 | return, result |
| `get_data_null_repeated` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_NO_DATA` | — | indicator 0 (undefined) | return |

Captured detail the coder needs:

- The diagnostics for the matched warning/error steps are the SQL Server
  driver's own (origin `driver`): `22003` "Numeric value out of range",
  `01S07` "Fractional truncation", `01004` "String data, right truncation",
  `07006` "Restricted data type attribute violation". They are recorded but
  never matched.
- The fixed-target hex values are decimal `1` (`01000000`), decimal `5000`
  (`88130000`), IEEE-754 `5000.0` (`000000000088b340`), IEEE-754 `4.5`
  (`0000000000001240`), `4` (`04000000`), bit `1` (`01`), and the timestamp
  struct `{2023, 1, 15, 10, 30, 0, 0}` (`e70701000f000a001e00000000000000`)
  and date struct `{2023, 1, 15}` (`e70701000f00`).
- `SQL_C_CHAR` on the `TIMESTAMP` column includes `.000` because the column's
  fractional precision is 3 (`describe_col_timestamp` scale 3); the character
  conversion must use the column's scale.
- The `SQL_C_WCHAR` indicators are byte counts in the capture: 2 for `"1"`, 4
  for `"US"`, 10 for `"Alice"`. The SQL-to-C Character table describes the
  `SQL_C_WCHAR` indicator as a character count (1, 2, 5). This is a
  reference-vs-capture conflict; the fixture records the captured indicator
  and matches only the return (see Conflicts / pending).
- `get_data_double_targets` reads `rating` as `SQL_FLOAT` (6), not
  `SQL_DOUBLE` (8). Both are approximate numeric, and the conversion matrix
  treats them the same. The existing mock's golden case advertises
  `SQL_DOUBLE` for `rating`; the coder should align the mock with the capture
  or document the difference because the replay uses the mock, not SQL Server.
- `get_data_null_repeated` confirms the second read is `SQL_NO_DATA`, matching
  the reference. The fixture-commit host returned `SQL_NULL_DATA` again; the
  follow-up fix consumes a NULL read and the scenario now replays green (see
  `docs/deferred.md`).

## Replay plan

- `DriverApi` methods needed:
  - Extend `get_data` (or add `get_data_typed`) so the replay passes the
    step's `targetType` symbol and gets back `{indicator, value}`. The runner
    allocates a buffer of `BufferLength` bytes for character targets and of the
    C type size for fixed targets (the record's `bufferLength` stays the
    authored value), then reports the captured shape:
    - fixed target: `{"indicator": n, "hex": "<lowercase native bytes>"}`;
    - `SQL_C_CHAR`/`SQL_C_WCHAR`: `{"indicator": n, "text": "..."}`;
    - NULL: `{"indicator": -1}` for fixed, `{"indicator": -1, "text": null}`
      for character.
    The runner must only report `hex`/`text` when the return is `SQL_SUCCESS`
    or `SQL_SUCCESS_WITH_INFO`; fixed buffers are undefined on error.
  - Existing mappings used by the green steps: `alloc_handle`, `set_env_attr`,
    `driver_connect`, `exec_direct`, `fetch`, `close_cursor`,
    `get_diag_rec`, `get_diag_field`.
  - The three metadata scenarios need a `SQLDescribeCol` mapping (and the mock
    must serve the columns); that entrypoint is Phase 1 and is not part of
    PR 2's conversion work.
- Replay test location and scenario filter:
  `function_baseline_replay::replay_document` is driven by
  `test-harness/tests/function_baseline_replay.rs`; the harness CLI runs the
  same replay with `--replay`. A focused conformance test can call
  `replay_scenario` for one scenario.
- Classification added by this fixture commit
  (`test-harness/src/function_baseline_replay.rs`): `KNOWN_TARGET_TYPES` lists
  every target type the catalog may contain. `classify_scenario` scans each
  `SQLGetData` step's `targetType`; an unknown symbol is a catalog error, and
  the implementation maps every known target type.
- `PENDING_REPLAY` entries this spec adds: one — `get_data_null_repeated`
  (the host does not consume a NULL column; see the repeated-NULL item). The
  three pre-existing explicit entries are unchanged. The golden set pin
  (`replayable_scenarios_are_the_expected_set`, 40 names) is unchanged at this
  fixture commit.
- Assertions: `step_matches` over the fields named in each step's `match`
  list; setup steps are skipped.
- Fixture-commit totals against the mock: **40 passed, 33 pending, 0 failed**
  (73 policy-admitted = 40 replayable + 29 auto-pending + the 4 explicit
  `PENDING_REPLAY` entries, including `get_data_null_repeated`). The baseline is deterministic: two
  captures are byte-identical and all 75 existing scenarios are unchanged
  (only the structural trailing comma before the new entries differs).

Per-scenario outcome:

| Scenario | Classification | Fixture commit | After the conversion slice lands |
|---|---|---|---|
| `get_data_integer_targets` | flex / portable | auto-pending on `SQL_C_SLONG`/`SQL_C_WCHAR` | **green** once the typed `get_data` mapping and the mock's typed cells land; enters the golden set |
| `get_data_decimal_targets` | flex / portable | auto-pending on `SQL_C_DOUBLE`/`SQL_C_SLONG` | **green**; enters the golden set |
| `get_data_double_targets` | flex / portable | auto-pending on `SQL_C_DOUBLE`/`SQL_C_SLONG` | **green**; enters the golden set |
| `get_data_bit_targets` | flex / portable | auto-pending on `SQL_C_BIT` | **green**; enters the golden set |
| `get_data_varchar_to_wchar` | flex / portable | auto-pending on `SQL_C_WCHAR` | **green**; enters the golden set |
| `get_data_wvarchar_wchar_truncation` | flex / portable | auto-pending on `SQL_C_WCHAR` | **green**; enters the golden set |
| `get_data_timestamp_targets` | flex / portable | auto-pending on `SQL_C_TYPE_TIMESTAMP`/`SQL_C_TYPE_DATE`/`SQL_C_SLONG` | **green**; enters the golden set |
| `get_data_null_targets` | flex / portable | auto-pending on `SQL_C_SLONG`/`SQL_C_WCHAR` | **green**; enters the golden set |
| `get_data_null_repeated` | flex / portable | explicit `PENDING_REPLAY` | pending at the fixture commit; the follow-up fix consumes a NULL column and the scenario replays green (`docs/deferred.md`) |
| `describe_col_timestamp` | flex / portable | auto-pending on the `SQLDescribeCol` call | stays pending until the Phase 1 metadata entrypoint replays |
| `describe_col_bit` | flex / portable | auto-pending on the `SQLDescribeCol` call | stays pending until the Phase 1 metadata entrypoint replays |
| `describe_col_double` | flex / portable | auto-pending on the `SQLDescribeCol` call | stays pending until the Phase 1 metadata entrypoint replays |

When a scenario goes green, the coder moves it into the golden pin in the same
commit; do not add golden entries for scenarios that still fail. The
`SQL_C_WCHAR` scenarios match only the return, so the indicator-unit conflict
does not block replay; the `SQL_C_CHAR` double scenario matches only the
return, so the driver-specific text format does not block replay.

## Mock sidecar data

The mock (`test-harness/src/bin/mock_sidecar.rs`) must return typed cells for
the new one-column queries (first row shown; the remaining rows should mirror
the fixture CSVs so later scenarios do not need to change it):

| Query | Column metadata | First-row typed value |
|---|---|---|
| `select credit_limit from customers order by customer_id` | `credit_limit`, `SQL_DECIMAL` (3), size 10, scale 2 | decimal 5000.00 |
| `select rating from customers order by customer_id` | `rating`, `SQL_FLOAT` (6) per the capture, size 53, scale 0 | double 4.5 |
| `select active from customers order by customer_id` | `active`, `SQL_BIT` (-7), size 1, scale 0 | bit `1` |
| `select created_at from customers order by customer_id` | `created_at`, `SQL_TYPE_TIMESTAMP` (93), size 23, scale 3 | timestamp 2023-01-15 10:30:00 |
| `select country from customers order by customer_id` | `country`, `SQL_VARCHAR` (12), size 2, scale 0 | text `"US"` |
| `select created_at, active, rating from customers order by customer_id` | the three columns above, in order | the same first-row values |

The mock currently has golden data for the full seven-column `customers`
select and the query tier's cases; the one-column queries fall through to an
empty demo page. The replay needs the cells above. Either `SQL_FLOAT` and
`SQL_DOUBLE` is acceptable for the mock's `rating` conversion replay (the same
approximate-numeric family produces the same values); the metadata capture
pins `SQL_FLOAT` for the `select created_at, active, rating` query. The mock's
existing `rating` column is `SQL_DOUBLE` and `created_at` is scale 0; align
`created_at` with the capture (scale 3) when the metadata entrypoints and the
query oracle are migrated, because the canonical character text includes the
fractional digits.

## Conflicts / pending

- **`SQL_C_WCHAR` indicator units.** The SQL-to-C Character table says the
  `SQL_C_WCHAR` indicator is a length in characters; the SQL Server capture
  reports UTF-16 byte counts (2 for `"1"`, 4 for `"US"`, 10 for `"Alice"`).
  Recorded in `docs/deferred.md`; the fixture records the captured value and
  matches only the return. **Decision (architect): bytes**, matching
  `SQLGetData`'s byte-oriented `BufferLength` and the SQL Server capture; the
  appendix "characters" wording is not adopted.
- **Approximate-numeric-to-character text.** The capture of `4.5` is `"4.5"`,
  and during iteration the second row (`3.8`) produced
  `"3.7999999999999998"`; the format is SQL Server-specific and is not the
  shortest round-trip form. The SQL-to-C Numeric table defines range and
  truncation but not the text format. Recorded in `docs/deferred.md`; the
  fixture records the text but matches only the return.
- **Repeated NULL read.** `get_data_null_repeated` shows SQL Server returns
  `SQL_NO_DATA` on the second read (reference steps 1-2). The current host
  returns `SQL_NULL_DATA` again; `docs/deferred.md` tracks the fix. The
  fixture matches the second step's return only.
- **`rating` is `SQL_FLOAT` (6), not `SQL_DOUBLE` (8).** The fixture schema
  declares `FLOAT`; the SQL Server driver describes it as `SQL_FLOAT` with
  size 53 and scale 0. The conversion matrix treats `SQL_FLOAT` and
  `SQL_DOUBLE` as the same approximate-numeric family, and the source is
  captured in `describe_col_double`. The mock currently advertises
  `SQL_DOUBLE` for the same column; align it or document the difference.
- **`created_at` fractional precision.** The capture describes the `DATETIME`
  column with scale 3, and the canonical character text includes `.000`. The
  mock's full-select golden case currently advertises scale 0; the character
  formatter must use the column scale, and the mock needs the aligned scale
  when the query oracle is re-captured through `SQLGetData(SQL_C_CHAR)` (a
  later commit; the query baselines are not re-captured here).
- **Cursor reuse.** `SQLExecDirect` on an open cursor captures `24000`; the
  scenarios close the cursor first. This is captured behavior, not a
  deviation: `SQLCloseCursor` is mapped and all re-positioning steps are
  `SQL_SUCCESS`.
- **Deferred target types.** `SQL_C_NUMERIC`, `SQL_C_BINARY`, `SQL_C_GUID`,
  and the interval C types are not captured or implemented;
  character-to-numeric/temporal conversions and `SQL_C_DEFAULT` are also
  deferred. `SQLBindCol`/`SQLBindParameter` and the `SQL...W` entrypoints stay
  separate work. The conversion module is designed for these to reuse it.
- **No timeout/cancel test.** Per-request deadlines and cancellation remain
  deferred to #1 (ADR 0002).
