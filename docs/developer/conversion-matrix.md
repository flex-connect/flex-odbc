# Data type conversion matrix

**Status:** standing reference. Audited at `origin/main` tip `ef771b9c`
(`SQLBindParameter: implement the interval C-source conversion`, PR #712) on
2026-12-15. This document states the code at that revision; it supersedes the
earlier base `14973a5c` and the interim `f6fe23f` (#701) note. Every matrix
cell is audited against the code at `ef771b9c` and carries its reference row
and proof.

**Scope.** The two data-conversion directions of the ODBC 3.5 API:

- **SQL source -> C target** for `SQLGetData` and `SQLBindCol` (the same
  converter, `sdk/src/odbc/convert/to_c.rs`).
- **C source -> SQL target** for `SQLBindParameter` at `SQLExecDirect` /
  `SQLExecute` (and `SQLParamData` for data-at-execution), in
  `sdk/src/odbc/convert/parameter.rs`.

Per-function call-state behavior, metadata, catalog functions, and handle
rules are in [`docs/developer/conformance-matrix.md`](conformance-matrix.md);
the per-function support summary is in
[`docs/developer/odbc-support.md`](odbc-support.md).
This document does not duplicate those tables.

The ODBC reference decides every outcome and SQLSTATE. A SQL Server capture is
the oracle only where the reference is silent or explicitly leaves the behavior
driver-defined. A capture that contradicts the reference is recorded as a
deviation, never adopted as the host expectation.

## How to read a cell

| Cell | Meaning |
| --- | --- |
| `ok` | `SQL_SUCCESS`; a following code is a conditional warning or failure for the stated test. |
| `ok/01004` | `SQL_SUCCESS_WITH_INFO`/`01004` "String data, right truncated" when the character or binary target is too small (part read). |
| `ok/01S07` | `SQL_SUCCESS_WITH_INFO`/`01S07` "Fractional truncation" when a fractional field is discarded. |
| `ok/22003` | Success when the whole form fits the buffer or target; `SQL_ERROR`/`22003` when it does not. |
| `ok/22015` | Success when no interval field is truncated; `SQL_ERROR`/`22015` when a field is discarded. |
| `HYC00` | Always `SQL_ERROR`/`HYC00` "Optional feature not implemented": the reference defines the pair but this driver defers or declines it. No output is written. |
| `07006` | Always `SQL_ERROR`/`07006` "Restricted data type attribute violation": the chart defines no conversion for the pair. No output is written. |
| `22018`, `22007`, `22008`, `22001`, `22015` | Always `SQL_ERROR` with that SQLSTATE. |
| `HY000*` | The cell is unreachable except for a NULL cell; see the row footnote. |

A cell may list one success and several error states because the reference's
conversion tables are mutually exclusive tests. The host applies exactly one
row per call; the listed codes are the possible outcomes, not simultaneous
results. Warning codes are `SQL_SUCCESS_WITH_INFO`, never `SQL_ERROR`.

Argument and call-state gates that precede a conversion (for example `HY003`,
`HY090`, `HY009`, `07009`, `24000`) are in the precedence notes of each matrix
and in `docs/developer/conformance-matrix.md`; they are not repeated in every
cell.

## Reference basis

The two Appendix D overview pages are the general-rule source (fetched for
this audit):

- SQL to C: <https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17>
- C to SQL: <https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17>

The two function pages are the source for the Returns, SQLSTATE, and argument
rules (fetched for this audit):

- `SQLGetData`: <https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17>
- `SQLBindParameter`: <https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17>

Verbatim general rules from those pages:

> If the *TargetType* argument in *SQLBindCol* or *SQLGetData* contains an
> identifier for an ODBC C data type not shown in the table for a given ODBC
> SQL data type, *SQLFetch*, *SQLFetchScroll*, or *SQLGetData* returns SQLSTATE
> 07006 (Restricted data type attribute violation).

> **Byte length of data** is the number of bytes of C data available to return
> in *TargetValuePtr*, whether or not the data is truncated before it's
> returned to the application. For string data, this doesn't include the space
> for the null-termination character.

> Although it's not shown in the tables, the driver returns `SQL_NULL_DATA` in
> the buffer specified by the *StrLen\_or\_IndPtr* argument when the SQL data
> value is `NULL`.

> Drivers are required to support conversions from all ODBC C data types to
> the ODBC SQL data types that they support.

> Data is sent to the data source only if SQL_SUCCESS is returned.

The per-family chart pages used for the rows below:

| Direction | Chart pages |
| --- | --- |
| SQL to C | `sql-to-c-character`, `sql-to-c-numeric`, `sql-to-c-bit`, `sql-to-c-binary`, `sql-to-c-date`, `sql-to-c-time`, `sql-to-c-timestamp`, `sql-to-c-guid`, `sql-to-c-year-month-intervals`, `sql-to-c-day-time-intervals`, `default-c-data-types` |
| C to SQL | `c-to-sql-character`, `c-to-sql-numeric`, `c-to-sql-binary`, `c-to-sql-date`, `c-to-sql-time`, `c-to-sql-timestamp`, `c-to-sql-guid`, `c-to-sql-year-month-intervals`, `c-to-sql-day-time-intervals` |

All are under
`https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/<page>?view=sql-server-ver17`.
The verbatim conversion tables and their footnotes are checked into the two
specs and are the digest this document audits:

- `docs/test-specs/phase-2/sql-get-data-c-data-types.md` (SQL to C; the
  SQLGetData Returns/SQLSTATE digest and the chart-row digests it copies,
  including the day-time interval row; the Character page's "All C interval
  types" row is quoted in the audit below).
- `docs/test-specs/phase-3/sql-bind-parameter.md` (C to SQL; the
  SQLBindParameter Returns/SQLSTATE and argument digest and the frozen
  matrix), with the conversion-row specs in
  `sql-bind-parameter-interval-scalar.md`, `sql-bind-parameter-interval.md`,
  `sql-bind-parameter-numeric-c-struct.md`,
  `sql-bind-parameter-guid-c-struct.md`, and
  `sql-bind-parameter-character-binary.md`.

`SQLGetData` returns `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`,
`SQL_STILL_EXECUTING`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`. `SQLBindParameter`
returns `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or
`SQL_INVALID_HANDLE`; a conversion error may also surface at
`SQLExecDirect`/`SQLExecute`/`SQLParamData`. Conversion-relevant SQLSTATE
meanings, condensed from the two function digests (the verbatim SQLSTATE
tables are in the specs named above):

| SQLSTATE | Reference meaning |
| --- | --- |
| `01004` | Not all of the data for the specified column could be retrieved in a single call; `SQL_NO_TOTAL` or the length remaining before the current call is returned. |
| `01S07` | The data returned was truncated: for numeric data types the fractional part was truncated; for time, timestamp, and interval data types containing a time component, the fractional portion of the time was truncated. |
| `07006` | The data value of a column in the result set cannot be converted to the C data type specified; or the data type identified by `ValueType` cannot be converted to the data type identified by `ParameterType`. |
| `22002` | `StrLen_or_IndPtr` was a null pointer and NULL data was retrieved. |
| `22003` | Returning the numeric value would have caused the whole (as opposed to fractional) part of the number to be truncated. |
| `22007` | The character column was bound to a C date, time, or timestamp structure, and the value was an invalid date, time, or timestamp. |
| `22015` | Assigning from an exact numeric or interval SQL type to an interval C type caused a loss of significant digits in the leading field; or there was no representation of the SQL value in the interval C type. |
| `22018` | The C type was an exact or approximate numeric, a datetime, or an interval data type, and a character column's value was not a valid literal of the bound C type. |
| `HYC00` | The driver or data source does not support the conversion specified by the combination of `ValueType` and the driver-specific `ParameterType`. |

## Matrix 1: SQL source -> C target (`SQLGetData` / `SQLBindCol`)

Rows are SQL source families; columns are C target groups. The 13
`SQL_C_INTERVAL_*` targets are folded into "single-field" (101-106) and
"multi-field" (107-113); each of the 13 behaves per its own qualifier. The
character targets are folded into `SQL_C_CHAR`/`SQL_C_WCHAR`; the integer
targets into the 3.x integer family (`SQL_C_STINYINT` through
`SQL_C_UBIGINT`).

| SQL source | `SQL_C_DEFAULT` | CHAR / WCHAR | integer | FLOAT / DOUBLE | BIT | BINARY | DATE | TIME | TIMESTAMP | NUMERIC | GUID | interval 1-field | interval multi |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| character | `ok` | `ok/01004` | `ok/01S07; 22018; 22003` | `ok/22018; 22003` | `ok/01S07; 22018; 22003` | `ok/01004` | `ok/01S07; 22018; 22007` | `ok/01S07; 22018; 22007` | `ok/22018; 22007` | `ok/01S07; 22018; 22003` | `07006` | `ok/22018` | `ok/22018` |
| exact numeric | `ok` | `ok/01004/22003` | `ok/01S07/22003` | `ok/22003` | `ok/01S07/22003` | `ok/22003` | `07006` | `07006` | `07006` | `ok/01S07` | `07006` | `HYC00` | `07006` |
| approximate numeric | `ok` | `ok/01004/22003` | `ok/01S07/22003` | `ok/22003` | `ok/01S07/22003` | `ok/22003` | `07006` | `07006` | `07006` | `ok/01S07/22003` | `07006` | `07006` | `07006` |
| bit | `ok` | `ok/22003` | `ok` | `ok` | `ok` | `ok/22003` | `07006` | `07006` | `07006` | `ok` | `07006` | `07006` | `07006` |
| binary | `ok` | `ok/01004` | `07006` | `07006` | `07006` | `ok/01004` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` |
| date | `ok` | `ok/01004/22003` | `07006` | `07006` | `07006` | `ok/22003` | `ok` | `07006` | `ok` | `07006` | `07006` | `07006` | `07006` |
| time | `ok` | `ok/01004/22003` | `07006` | `07006` | `07006` | `ok/22003` | `07006` | `ok/01S07` | `ok` | `07006` | `07006` | `07006` | `07006` |
| timestamp | `ok` | `ok/01004/22003` | `07006` | `07006` | `07006` | `ok/22003` | `ok/01S07` | `ok/01S07` | `ok` | `07006` | `07006` | `07006` | `07006` |
| GUID | `ok` | `ok/22003` | `07006` | `07006` | `07006` | `ok/22003` | `07006` | `07006` | `07006` | `07006` | `ok` | `07006` | `07006` |
| interval SQL single-field | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` |
| interval SQL multi-field | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` | `HY000*` |
| NULL cell | `ok` | `ok` | `ok` | `ok` | `ok` | `ok` | `ok` | `ok` | `ok` | `ok` | `ok` | `ok` | `ok` |

`HY000*` — `SqlValue` has no interval variant and `value_from_cell` accepts
only the character, numeric, bit, binary, GUID, and temporal families for
their own SQL types. A non-NULL cell on an interval SQL column therefore fails
family validation as `SQL_ERROR`/`HY000` before the target is considered. A
NULL cell is accepted first and returns `SQL_SUCCESS` with `SQL_NULL_DATA`.
The reference's interval SQL -> interval C pairs are defined but unreachable
on this wire; see the audit.

`ok/01004` on a character source to `SQL_C_BINARY` means the ANSI or UTF-16LE
bytes are part-read; the entrypoint owns `BufferLength` and `01004`. Every
other `SQL_C_BINARY` image is fixed for its family (see the notes), so an
undersized buffer is `22003` there. `SQL_C_BINARY` from a binary source is
variable length and part-reads.

### Row basis and proof

| SQL source family | Reference chart row and footnote | Proof (unit test, SDK/ABI, replay, or spec) | Replay / portability |
| --- | --- | --- | --- |
| character | SQL to C: Character, every target row; the "All C interval types" row (n/a, `01S07`, `22015`, `22018`); footnotes [a]-[g] | `to_c.rs`: `character_source_converts_to_character_and_parses_typed_targets`, `character_numeric_and_temporal_text_dispatch_by_target`, `interval_targets_parse_character_literals`; `temporal.rs`: `character_text_mismatched_temporal_kind_is_22018`, `invalid_character_datetime_text_is_22007`; `numeric.rs`: `character_numeric_text_parses_to_each_target`; spec target-type matrix; SDK `statement_get_data`; ABI `get_data_c_targets_through_the_dll`; replay `get_data_char_to_numeric`, `get_data_char_to_numeric_invalid`, `get_data_char_to_temporal`, `get_data_char_to_temporal_invalid`, `get_data_interval_targets`, `get_data_interval_overflow`, `get_data_interval_invalid` | replay (captured); SQL is ANSI interval/date literals, portable |
| exact numeric | SQL to C: Numeric, rows `SQL_C_CHAR`/`WCHAR`, integer family/`NUMERIC`, `FLOAT`/`DOUBLE`, `BIT`, `BINARY`, single-field interval; footnotes [a]-[c] | `value.rs`: `tinyint_cell_accepts_the_reference_range`; `to_c.rs`: `integer_character_forms`, `numeric_whole_part_loss_is_22003`, `numeric_character_truncation_is_left_to_the_entrypoint`, `tinyint_cell_converts_to_signed_targets_binary_and_text`, `binary_from_integer_is_natural_width`, `binary_from_decimal_is_exact_text`, `new_targets_with_no_defined_source_are_07006`; `numeric.rs`: `integers_convert_to_every_integer_width`, `decimals_truncate_fraction_and_report_it`, `decimal_to_numeric_struct_matches_the_capture`, `numeric_struct_carries_the_sign`; `interval.rs`: `numeric_to_interval_single_field_targets_are_hyc00`, `numeric_to_multifield_all_targets_are_07006`; SDK `statement_get_data`; replay `get_data_integer_targets`, `get_data_decimal_targets`, `get_data_numeric_target` | replay for integer/decimal/char readers; host-local unit-test-only for the policy-declined interval cells |
| approximate numeric | SQL to C: Numeric, approximate source rows; footnote [c] excludes approximate from interval C | `to_c.rs`: `binary_from_approximate_is_ieee`, `numeric_whole_part_loss_is_22003`; `numeric.rs`: `doubles_truncate_toward_zero_with_fractional_warning`, `doubles_out_of_integer_range_are_out_of_range`, `doubles_to_float_check_the_float_range`; `interval.rs`: `numeric_to_interval_approximate_is_07006`; replay `get_data_double_targets` | replay; portable |
| bit | SQL to C: Bit | `to_c.rs`: `bit_character_needs_two_units`, `binary_from_bit_is_one_byte`; `numeric.rs`: `bit_to_fixed`; replay `get_data_bit_targets` | replay; portable |
| binary | SQL to C: Binary | `to_c.rs`: `binary_column_renders_hex_to_character`, `binary_from_binary_and_guid_are_unchanged`; no replay scenario (the former `get_data_binary_target`/`get_data_binary_to_character` were dropped with the vendor-construct scenarios in phase-0 `sql-normalization.md`) | host-local unit-test-only; the reference defines the pair and the byte layout is driver-defined |
| date | SQL to C: Date | `to_c.rs`: `date_source_converts_to_date_timestamp_and_character`, `date_character_buffer_below_eleven_units_is_22003`, `date_to_time_numeric_or_binary_follows_the_matrix`; `temporal.rs`: `date_to_date_struct_has_no_warning`, `date_to_timestamp_zeroes_the_time` | replay `get_data_date_targets`; portable |
| time | SQL to C: Time | `to_c.rs`: `time_source_converts_to_time_and_character`, `fractional_time_to_time_struct_warns_01s07`, `time_character_buffer_below_nine_units_is_22003`, `time_to_date_numeric_or_binary_follows_the_matrix`, `time_to_timestamp_uses_the_current_date`; replay `get_data_time_targets`, `get_data_time_fraction_targets` | replay; portable |
| timestamp | SQL to C: Timestamp | `to_c.rs`: `timestamp_character_uses_the_column_scale`, `timestamp_character_buffer_below_the_whole_form_is_22003`, `timestamp_to_numeric_is_07006`; `temporal.rs`: `timestamp_struct_matches_the_capture`, `date_struct_matches_the_capture_with_time_truncation`, `time_struct_discards_the_date_and_any_fraction`; replay `get_data_timestamp_targets` | replay; portable |
| GUID | SQL to C: GUID, all three C targets; footnote [a] (fixed targets ignore `BufferLength`) | `to_c.rs`: `guid_column_converts_to_guid_and_binary`, `guid_character_buffer_below_the_whole_form_is_22003`, `guid_binary_buffer_below_the_raw_form_is_22003`; spec "SQL to C: GUID (verbatim)"; no replay scenario (the former `get_data_guid_target` was dropped with the vendor-construct scenarios in phase-0 `sql-normalization.md`); NULL is replayed by `get_data_null_new_targets` | host-local unit-test-only; the reference defines the pairs |
| interval SQL single/multi-field | SQL to C: Year-Month Intervals and Day-Time Intervals, "All ... C interval types" row, n/a / `01S07` / `22015`; footnote [a] (any same-class interval SQL type converts) | `interval.rs`: `interval_sql_text_cell_converts_to_interval_c`, `interval_sql_text_cell_overflow_is_22015`, `interval_sql_text_cell_invalid_is_22018`, plus the character parser tests; spec phase-2 D1/D2 section; no replay scenario | non-NULL interval SQL cell carried as the canonical ODBC interval literal text in `Value.text` with the column's interval `type_code` (D2); NULL is replayed by `get_data_null_new_targets`; host-local / mock wire |
| NULL cell | Converting Data from SQL to C: the NULL rule quoted above | `result_set.rs`: `a_null_cell_without_an_indicator_is_22002`; SDK `statement_get_data`; ABI `get_data_c_targets_through_the_dll`; replay `get_data_null_new_targets`, `get_data_null_targets` | replay; portable |

The `SQL_C_DEFAULT` column resolves from `default_c_type`:

| SQL type | Default C type | Reference row |
| --- | --- | --- |
| CHAR, VARCHAR, LONGVARCHAR, NUMERIC, DECIMAL | `SQL_C_CHAR` | Default C data types |
| WCHAR, WVARCHAR, WLONGVARCHAR | `SQL_C_WCHAR` | Default C data types |
| TINYINT, SMALLINT, INTEGER, BIGINT | `SQL_C_STINYINT`, `SQL_C_SSHORT`, `SQL_C_SLONG`, `SQL_C_SBIGINT` | Default C data types |
| REAL | `SQL_C_FLOAT` | Default C data types |
| FLOAT, DOUBLE | `SQL_C_DOUBLE` | Default C data types |
| BIT | `SQL_C_BIT` | Default C data types |
| BINARY, VARBINARY, LONGVARBINARY | `SQL_C_BINARY` | Default C data types |
| DATE/TIME/TIMESTAMP | `SQL_C_TYPE_DATE`/`TYPE_TIME`/`TYPE_TIMESTAMP` | Default C data types |
| GUID | `SQL_C_GUID` | Default C data types |
| interval SQL type | matching `SQL_C_INTERVAL_*` | Default C data types |

`SQL_C_DEFAULT` is not resolved for a NULL cell: the NULL branch precedes the
conversion, so any known C target, including `SQL_C_DEFAULT`, succeeds with
`SQL_NULL_DATA`. An unknown C identifier is `HY003` even for NULL.

The Appendix D default table is an image; the checked-in default-target
captures (`get_data_default_targets` and `get_data_default_wvarchar_deviation`)
pin the INTEGER, DECIMAL, FLOAT/DOUBLE, BIT, VARCHAR, WVARCHAR, and TIMESTAMP
rows (the BINARY source step and the former GUID default scenario were dropped
with the vendor-construct scenarios, phase-0 `sql-normalization.md`), and the
interval default is the `default_target_resolves_interval_sql_types` unit test.
The TINYINT, SMALLINT, BIGINT, REAL, BINARY, and GUID rows above are the code's
`default_c_type` mapping and are not separately captured. The `ok` in a
`SQL_C_DEFAULT` cell means the default resolves and reaches the corresponding
target's success path; a small buffer or a `SQL_TINYINT` value above the
signed default's range takes that target's `01004`/`22003` state. The host
accepts `SQL_TINYINT` cells and parameters in `-128..=255` (the union of the
reference's signed and unsigned ranges), while the signed `SQL_C_STINYINT`
default still reports `22003` above 127.

### Matrix 1 notes

- **Character source parsing.** Leading and trailing blanks are ignored.
  Character -> exact/approximate/bit parses an ODBC numeric literal: invalid
  text `22018`, discarded fraction `01S07`, whole-part loss `22003`.
  Character -> date/time/timestamp parses an ODBC date/time/timestamp
  literal: text that is not a valid literal at all is `22007` (the SQLGetData
  SQLSTATE table's invalid-datetime state); a valid literal of a different
  temporal kind is `22018` (the Character table's "not a valid ...-value"
  state); a timestamp literal's ignored time/fraction is `01S07` where the
  target cannot keep it.
- **Character -> interval C.** Implemented (D1). The target must name the
  same interval type as the literal qualifier. The parser implements the
  Character table's "All C interval types" states: success on an untruncated
  literal; trailing-field or fractional-second truncation `SQL_SUCCESS_WITH_INFO`/`01S07`;
  leading-field precision loss `22015` for a valid literal whose declared
  precision exceeds the target's; invalid literal or qualifier mismatch
  `22018`. Leading and trailing spaces are ignored; the default leading
  precision is 2 and seconds precision 6 unless `SQL_ARD_TYPE` overrides them.
  Per the Interval Literals rules the sign is outside the quoted string and an
  unspecified leading precision defaults to 2 (seconds precision 6), so a
  literal whose leading field has more digits than its declared or implied
  precision is invalid (`22018`): `INTERVAL '163' YEAR` and
  `INTERVAL '123' YEAR(2)` are invalid literals, while
  `INTERVAL '123' YEAR(3)` against the target's default 2 is `22015`. The
  captured `get_data_interval_overflow` (`INTERVAL '163' YEAR` -> `22018`)
  matches the reference and is golden and green; there is no capture deviation
  and no `PENDING_REPLAY` entry.
- **Exact numeric -> `SQL_C_NUMERIC`.** The struct uses target scale 0, so a
  fractional source truncates with `01S07`; the 16-byte magnitude fits every
  driver-represented exact value, so there is no `22003` path from an exact
  source. An approximate source truncates with `01S07` and is `22003` only
  outside the representable magnitude.
- **Exact numeric -> interval C.** Single-field targets are `HYC00` by the
  2026-12-15 policy (interval conversions are character-only); multi-field
  targets are `07006` because the numeric chart lists no successful
  multi-field conversion (its only row is a whole-part-truncation `22015`
  guard with no success row, and `SQL_C_INTERVAL_MINUTE_TO_SECOND` is absent
  from the page). See D3.
- **`SQL_C_BINARY` images.** Binary layouts are driver-defined; the host
  canonical image is little-endian, no terminator: character text bytes
  (ANSI or UTF-16LE), integer at its natural 1/2/4/8-byte width, decimal as
  exact-scale text bytes, approximate as IEEE-754, bit as one byte, temporal
  as its 6/6/16-byte C struct, binary unchanged, GUID as the 16-byte
  `SQLGUID`. Character and binary sources are variable length and part-read
  (`01004`); every other image needs its whole buffer (`22003`). This is the
  `SQL_C_BINARY from non-binary sources` contract in the phase-2 spec; the
  reference defines each pair and leaves the layout to the driver.
- **GUID character form.** The canonical GUID is 36 uppercase text
  characters plus a terminator: 37 ANSI bytes or 37 `SQLWCHAR` units
  (74 `BufferLength` bytes for `SQL_C_WCHAR`). Below that, `22003`; the raw
  `SQL_C_BINARY` form needs 16 bytes; `SQL_C_GUID` ignores `BufferLength`.
- **Binary -> character** is uppercase hexadecimal text; **binary ->
  `SQL_C_BINARY`** is the raw bytes. **GUID -> character** is canonical text;
  **GUID -> `SQL_C_BINARY`** is the 16 raw bytes.
- **Interval SQL source.** Implemented (D2). The chart defines interval SQL
  -> same-class interval C (and, for the numeric SQL sources, the single-field
  interval C pair). There is no proto interval variant; a non-NULL interval SQL
  cell is carried as the canonical ODBC interval literal text in `Value.text`
  with the column's `type_code` naming the interval SQL type. The host parses
  that text with the same interval parser (invalid `22018`, leading-precision
  loss `22015`, trailing truncation `01S07`). The proto schema is unchanged.
- **NULL.** A NULL cell requires a non-null indicator (`22002` otherwise),
  writes `SQL_NULL_DATA`, leaves the data buffer untouched, and consumes the
  column. `SQL_C_GUID` on a non-GUID column succeeds for NULL because NULL is
  handled before the source/target pair check; this follows the reference.
  The SQL Server capture returns `07006` there (D5).
- **Column 0 (bookmarks).** `SQL_C_VARBOOKMARK` is `SQL_C_BINARY` (8-byte
  position) and `SQL_C_BOOKMARK` is `SQL_C_ULONG` (4-byte position). With
  bookmarks off, column 0 is `07009`; a non-bookmark target is `HY003`; a
  negative `BufferLength` is `HY090`; a null target is `HY009`. A cursor with
  no bookmark (forward-only) returns `SQL_SUCCESS` with `SQL_NULL_DATA`, or
  `22002` if the indicator is null. Variable bookmarks part-read with `01004`.
  See `get_data_bookmark_off`, `get_data_bookmark_variable`, and
  `get_data_bookmark_wrong_target`.
- **Precedence.** `SQLGetData`: no positioned row `24000`; column 0 bookmark
  dispatch; column out of range `07009`; unknown C type `HY003`; negative
  buffer `HY090`; null target `HY009`; cell decode/family `HY000`; read state
  `SQL_NO_DATA`; NULL (`22002` or `SQL_NULL_DATA`); conversion
  (`07006`/`HYC00`/`22003`/`01S07`/`22018`/`22007`); entrypoint write
  (`01004`). NULL is handled before the source/target pair check, not before
  the argument gates. `SQLBindCol`'s fetch uses the same order after its
  bind-time `07009`/`HY003`/`HY090` gates.
- **Ownership.** `SQLGetData` reads the buffered page; a successful read
  consumes the column, and a later read of that column is `SQL_NO_DATA`.
  Character part reads continue; a target-type switch restarts the read.

## Matrix 2: C source -> SQL target (`SQLBindParameter`)

Rows are C source families; columns are SQL target groups. The interval
targets are split by class and field count because the C-to-SQL interval
tables are class-local and the exact-numeric boundary is single-field only.
Each of the 13 SQL interval identifiers behaves per its class and field count.

| C source | CHAR SQL | exact SQL | approx SQL | BIT SQL | BINARY SQL | DATE SQL | TIME SQL | TS SQL | INT YM 1-field | INT YM multi | INT DT 1-field | INT DT multi | GUID SQL |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `SQL_C_DEFAULT` | resolves (D8) | resolves (D8) | resolves (D8) | resolves (D8) | resolves (D8) | resolves (D8) | resolves (D8) | resolves (D8) | resolves (D8) | resolves (D8) | resolves (D8) | resolves (D8) | resolves (D8) |
| character | `ok/22001` | `ok/22001; 22018; 22003` | `ok/22018; 22003` | `ok/22018; 22001; 22003` | `ok/22001; 22018` | `ok/22001; 22018; 22008` | `ok/22001; 22018; 22008` | `ok/22001; 22018; 22008` | `ok/22015; 22018` | `ok/22015; 22018` | `ok/22015; 22018` | `ok/22015; 22018` | `07006` |
| exact numeric | `ok/22001` | `ok/22003` | `ok/22003` | `ok/22001; 22003` | `07006` | `07006` | `07006` | `07006` | `HYC00` | `07006` | `HYC00` | `07006` | `07006` |
| approximate numeric | `ok/22001` | `ok/22003` | `ok/22003` | `ok/22001; 22003` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` |
| bit | `ok` | `ok` | `ok` | `ok` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` |
| binary | `ok/22001` | `ok/22003` | `ok/22003` | `ok/22003` | `ok/22001` | `ok/22003` | `ok/22003` | `ok/22003` | `07006` | `07006` | `07006` | `07006` | `07006` |
| date | `ok/22001; 22008` | `07006` | `07006` | `07006` | `07006` | `ok/22007` | `07006` | `ok/22007` | `07006` | `07006` | `07006` | `07006` | `07006` |
| time | `ok/22001; 22008` | `07006` | `07006` | `07006` | `07006` | `07006` | `ok/22007` | `ok/22007` | `07006` | `07006` | `07006` | `07006` | `07006` |
| timestamp | `ok/22001; 22008` | `07006` | `07006` | `07006` | `07006` | `ok/22007; 22008` | `ok/22007; 22008` | `ok/22007; 22008` | `07006` | `07006` | `07006` | `07006` | `07006` |
| `SQL_C_NUMERIC` | `ok/22001` | `ok/01S07; 22003` | `ok` | `ok/22001; 22003` | `07006` | `07006` | `07006` | `07006` | `HYC00` | `07006` | `HYC00` | `07006` | `07006` |
| `SQL_C_GUID` | `ok/22001` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `ok` |
| interval C YM single (101-102) | `ok/22001` | `ok/22003` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `ok/22015` | `ok/22015` | `07006` | `07006` | `07006` |
| interval C YM multi (107) | `ok/22001` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `ok/22015` | `ok/22015` | `07006` | `07006` | `07006` |
| interval C DT single (103-106) | `ok/22001` | `ok/22003` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `ok/22015` | `ok/22015` | `07006` |
| interval C DT multi (108-113) | `ok/22001` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `07006` | `ok/22015` | `ok/22015` | `07006` |

`ok/22001` in the character column means success unless the converted text is
longer than `ColumnSize`. For character sources to datetime targets the
reference table defines only the validity states (n/a / `22008` / `22018`);
the over-length `22001` is the host's general right-truncation rule and is
driver-defined, not reference-derived. `ok/22003` in the binary row means the
byte length must equal the target's SQL data length; the reference leaves "SQL
data length" driver-defined, and the host uses the corresponding C structure
size (6 for date/time, 16 for timestamp, and the fixed numeric width:
1/2/4/8 for the integer types and 19 for `NUMERIC`/`DECIMAL`).

The interval C source rows show the landed conversion (PR #712): character
`ok/22001`, a single-field C source to an exact numeric target `ok/22003`, a
same-class interval target `ok/22015`, and every cross-class or out-of-table
target `07006`. The same-class interval target is carried host-locally as the
rendered interval literal text (the wire has no interval value variant); the
`Parameter`'s SQL type still identifies the interval. The former
family-predicate defect that reported a cross-class pair as `HYC00` (D15) is
fixed by the class-local `check_pair`.

### Row basis and proof

| C source family | Reference chart row and footnote | Proof (unit test, SDK/ABI, replay, or spec) | Replay / portability |
| --- | --- | --- | --- |
| `SQL_C_DEFAULT` | C to SQL overview: a `SQL_C_DEFAULT` input asks for the C type corresponding to the SQL type; it is not a row in any C-to-SQL table | `parameter.rs`: `default_c_type_resolves_before_classification`, `conversion_states_follow_the_reference_tables`; SDK `statement_parameter_conversions`; replay `bind_parameter_execute_default_integer`, `bind_parameter_execute_default_varchar`, `bind_parameter_execute_default_decimal`, `bind_parameter_execute_default_double`, `bind_parameter_execute_default_float`, `bind_parameter_execute_default_timestamp`, `bind_parameter_execute_default_input_output`, `bind_parameter_execute_default_output` | implemented (D8); replay; portable; each target follows its resolved default C type's row; `HYC00` only when the SQL type has no default C type |
| character | C to SQL: Character, all rows; footnotes [a]-[g] | `parameter.rs`: `character_decimal_text_states_follow_the_character_table`, `character_timestamp_text_error_states_follow_the_character_table`, `character_text_converts_to_date_and_time_targets`, `conversion_states_follow_the_reference_tables`, `character_hex_pairs_convert_to_binary`, `character_hex_column_size_is_a_hard_limit`, `character_hex_non_hexadecimal_is_22018`, `wide_character_hex_pairs_convert_like_ansi`; SDK `statement_parameter_conversions`; replay `bind_parameter_execute_character_integer`, `bind_parameter_execute_character_varchar`, `bind_parameter_execute_date`, `bind_parameter_execute_date_to_timestamp` | replay for the character/exact/temporal pairs; host-local unit tests for character -> binary (the mock rejects binary parameter literals); character -> interval implemented (D10): target literal text cell with `22015`/`22018`; captured SQL is ANSI/ODBC (`?` markers and standard literals) |
| exact numeric | C to SQL: Numeric, integer/`NUMERIC` rows; footnote [a] (fraction truncation is n/a, whole loss `22003`) | `parameter.rs`: `tinyint_parameter_accepts_the_reference_range`, `integer_bindings_are_range_checked`, `unsigned_bindings_use_the_full_range`, `decimal_bindings_apply_the_scale_and_precision`, `odbc2_numeric_c_ids_follow_the_c_to_sql_numeric_rows`; replay `bind_parameter_execute_integer`, `bind_parameter_input_integer` | replay; portable |
| approximate numeric | C to SQL: Numeric, approximate source rows; footnote [a] | `parameter.rs`: `approximate_values_convert_to_decimal_targets`, `conversion_states_follow_the_reference_tables`; replay `bind_parameter_execute_double`, `bind_parameter_execute_float`, `bind_parameter_execute_double_to_decimal` | replay; portable |
| bit | C to SQL: Bit | `parameter.rs`: `conversion_states_follow_the_reference_tables`, `bit_to_interval_is_undefined`; `numeric_bit` | host-local unit-test-only; portable |
| binary | C to SQL: Binary, both character/binary and fixed-target rows | `parameter.rs`: `binary_values_convert_to_binary_character_and_fixed_targets`, `binary_length_states_follow_the_binary_table`, `binary_sql_length_pins_the_driver_defined_layouts` | host-local unit-test-only; driver-defined lengths documented |
| date | C to SQL: Date | `parameter.rs`: `temporal_structures_convert_across_the_temporal_and_character_targets`, `character_text_converts_to_date_and_time_targets`; replay `bind_parameter_execute_date` | replay; portable |
| time | C to SQL: Time | same tests; replay `bind_parameter_execute_time` | replay; portable |
| timestamp | C to SQL: Timestamp | same tests; replay `bind_parameter_execute_timestamp`, `bind_parameter_execute_date_to_timestamp` | replay; portable |
| `SQL_C_NUMERIC` | C to SQL: Numeric, `SQL_C_NUMERIC` rows; single-field interval footnote [a] | `parameter.rs`: `numeric_struct_decodes_the_little_endian_magnitude`, `numeric_struct_ignores_its_precision_and_scale_bytes`, `numeric_struct_uses_the_apd_scale`, `numeric_struct_rejects_a_magnitude_beyond_i128`, `numeric_struct_decodes_assembled_data_at_execution_bytes`, `undefined_and_deferred_pairs_follow_the_family_check`; spec `sql-bind-parameter-numeric-c-struct.md`; landed PR #701 | host-local unit-test-only (the capture executes parameterized statements, but no execute scenario binds a `SQL_C_NUMERIC` source); the single-field interval `HYC00` is the frozen policy (D3) |
| `SQL_C_GUID` | C to SQL: GUID, the six character targets and `SQL_GUID` | `parameter.rs`: `guid_struct_reorders_to_canonical`, `guid_struct_renders_canonical_uppercase_text`, `guid_character_target_36_succeeds`, `guid_character_target_35_is_22001`, `guid_character_target_zero_is_22001`, `guid_wide_character_target_counts_characters`, `guid_undefined_target_is_07006`, `guid_null_data_is_a_null_parameter`, `guid_default_param_is_07s01`; spec `sql-bind-parameter-guid-c-struct.md`; landed PR #703 | host-local unit-test-only (the mock rejects binary parameter literals; no execute scenario binds a `SQL_C_GUID` source) |
| interval C YM single (101-102) | C to SQL: Year-Month Intervals; exact numeric target only for a single-field C source | `parameter.rs`: `interval_character_lengths_follow_the_type`, `interval_single_field_to_exact_numeric`, `interval_single_field_whole_digit_truncation_is_22003`, `interval_same_class_target_succeeds`, `interval_cross_class_target_is_07006`, `interval_and_guid_family_boundaries_follow_the_tables`; spec `sql-bind-parameter-interval.md`; landed PR #712 | host-local unit-test-only; the same-class interval target is rendered text (no wire interval variant) |
| interval C YM multi (107) | C to SQL: Year-Month Intervals; no exact numeric target for a multi-field C source | `parameter.rs`: `interval_multi_field_to_exact_numeric_is_07006`, `interval_field_truncation_is_22015`, `interval_same_class_target_succeeds`, `interval_cross_class_target_is_07006`; spec `sql-bind-parameter-interval.md`; landed PR #712 | host-local unit-test-only; the same-class interval target is rendered text |
| interval C DT single (103-106) | C to SQL: Day-Time Intervals; exact numeric target only for a single-field C source | `parameter.rs`: `interval_character_lengths_follow_the_type`, `interval_single_field_to_exact_numeric`, `interval_single_field_fraction_to_integer_succeeds`, `interval_same_class_target_succeeds`, `interval_cross_class_target_is_07006`; spec `sql-bind-parameter-interval.md`; landed PR #712 | host-local unit-test-only; the same-class interval target is rendered text |
| interval C DT multi (108-113) | C to SQL: Day-Time Intervals; no exact numeric target for a multi-field C source | `parameter.rs`: `interval_multi_field_to_exact_numeric_is_07006`, `interval_field_truncation_is_22015`, `interval_leading_precision_overflow_is_22015`, `interval_seconds_precision_truncation_is_22015`, `interval_same_class_target_succeeds`; spec `sql-bind-parameter-interval.md`; landed PR #712 | host-local unit-test-only; the same-class interval target is rendered text |

### Matrix 2 notes

- **ODBC 2.x identifiers.** `SQL_C_DATE`/`TIME`/`TIMESTAMP` (9/10/11) use the
  same date/time/timestamp rows and structures as 91/92/93. The 2.x numeric C
  identifiers `SQL_C_LONG`/`SHORT`/`TINYINT` (4/5/-6) use the signed 3.x numeric
  rows everywhere: `SQLBindParameter` accepts them as `ValueType`, and
  `SQLGetData`/`SQLBindCol` accept them as output targets, normalizing to
  `SQL_C_SLONG`/`SSHORT`/`STINYINT` while the descriptor keeps the
  application's identifier. The 2.x SQL type names `SQL_DATE`/`TIME`/`TIMESTAMP`
  (9/10/11) select the same target rows as the `SQL_TYPE_*` names (91/92/93) by
  argument position.
- **Descriptor pseudo C types.** `SQLGetData` accepts `SQL_ARD_TYPE` (-99) and
  resolves the column's ARD `SQL_DESC_CONCISE_TYPE`; a missing or zero concise
  type is `HY003`. `SQL_APD_TYPE` (-100) is
  parameter-data only, so `SQLGetData` rejects it with `HY003` and
  `SQLBindParameter` resolves the APD record's concise type instead.
- **Character source.** The source buffer is decoded as the active code page
  (`SQL_C_CHAR`) or UTF-16LE (`SQL_C_WCHAR`); the indicator is bytes for both.
  Leading/trailing blanks are ignored for numeric/date/time/timestamp targets.
  A character source may pair with any SQL target except GUID; a runtime
  parse/range failure is expected. Character -> exact numeric uses the
  Character table's `22001` for either fractional or whole-digit truncation
  (not `01S07`), `22018` for a non-literal, and `22003` only for a value
  outside the driver's representable numeric domain. Character -> interval SQL
  is implemented (D10): it converts to the target literal text and reports
  `22015`/`22018` per the Character table.
- **Exact numeric source.** Integer targets range-check to `22003`; a DECIMAL
  target applies the binding's scale and precision; fractional truncation is
  allowed without a warning (the reference makes `01S07` optional). Numeric ->
  BIT uses 0/1 success, a value strictly between 0 and 2 is `22001`, and
  anything else is `22003`. An interval target is defined only for a
  single-field SQL interval type and is deferred `HYC00`; a multi-field target
  is `07006`. Approximate sources are never defined for an interval target
  (footnote [a]) and are `07006`.
- **Binary source.** The reference's only test is byte length against the
  target's SQL data length. Character and binary targets over the column
  length are `22001`; fixed targets with a mismatched length are `22003`.
  The SQL data lengths are driver-defined by the host (see above).
- **Temporal sources.** A structure with an invalid calendar field is
  `22007` when the target preserves it. `timestamp -> date` with a nonzero
  time, `timestamp -> time` with a nonzero fraction, and `timestamp ->
  timestamp` with fraction beyond the bound precision are `22008`. A temporal
  source to a character target with an invalid structure is `22008`; an
  over-length rendering is `22001`. `time -> timestamp` uses the current date
  and drops the fraction; `date -> timestamp` uses midnight.
- **`SQL_C_NUMERIC`.** Implemented (PR #701). Character targets are
  `ok/22001`; exact numeric `ok/01S07; 22003` (nonzero fractional truncation
  warns `01S07`, whole-digit/precision loss is `22003`); approximate `ok` (the
  reference's `22003` row is unreachable under the driver's `i64` domain);
  bit `ok/22001; 22003`; a single-field interval target stays `HYC00` (the
  frozen exact-numeric-to-interval policy, D3); a multi-field interval target
  and every other target are `07006`.
- **`SQL_C_GUID`.** Implemented (PR #703). The six character SQL types are
  `ok/22001` (`22018` is unreachable from a 16-byte struct); `SQL_GUID` is
  `ok`; every other target is `07006`.
- **Interval C sources.** Implemented (PR #712). Character targets are
  `ok/22001`; a single-field C source to an exact numeric target is
  `ok/22003`; a same-class interval target is `ok/22015`; a multi-field C
  source to an exact numeric target and every approximate, bit, binary,
  datetime, GUID, or cross-class interval target are `07006`. The same-class
  interval target is carried host-locally as rendered literal text because the
  wire has no interval value variant; the `Parameter`'s SQL type identifies
  the interval.
- **Precedence.** Bind-time gates first: `07009` (number below 1),
  `HY105` (bad kind), `HY003`/`HY004`
  (unknown `ValueType`/`ParameterType`), `HY009` (both value and indicator
  null for input/input-output; an output-only discard is allowed), `HY090`
  (negative length), `HY104` (size/digits). The streamed kinds bind
  (`SQL_SUCCESS`) and map to wire `input_output_type` 2/4; at execute a kind-8
  binding whose indicator is not `SQL_NULL_DATA`, `SQL_DEFAULT_PARAM`,
  `SQL_DATA_AT_EXEC`, or `SQL_LEN_DATA_AT_EXEC(len)` is `07007` before any
  request, and the output capability gate is `HYC00` after that check (see
  `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`). At execute:
  `SQL_DEFAULT_PARAM`
  is `07S01`; a data-at-
  execution marker defers its value to the final `SQLParamData`; a
  `SQL_NULL_DATA` value suppresses the value but **not** the pair check.
  The family check then runs before any value/length test: an undefined pair
  is `07006`, a defined-but-deferred pair (only the D3 exact-numeric-to-
  single-field-interval pairs) is `HYC00`. Only after that are
  `22001`/`22003`/`22018`/`22007`/`22008`/`22015` applied. A rejected
  parameter sends no frame and leaves the statement unchanged.
- **Output write-back.** After a successful execute, or at the final streamed
  `SQLParamData` when a streamed-kind binding makes write-back deferred, an
  output or input/output binding's value is written back with Matrix 1 (NULL
  `SQL_NULL_DATA`, character truncation `01004`, D3-deferred interval C target
  `HYC00`, undefined pair `07006`, whole-digit loss `22003`, fractional
  truncation `01S07`; `SQL_C_DEFAULT` resolves to the binding's SQL type's
  default C type first). Streamed parameters are read by `SQLGetData` with the same matrix
  and read-state continuation; an explicit NULL cell sets `SQL_NULL_DATA`, and
  an absent record is skipped (no `SQL_NULL_DATA` write-back). See
  `bind_parameter_execute_output_value` and
  `bind_parameter_execute_input_output_value`.

## Settled policy

These are settled product decisions; the code above is audited against them.

1. **Character <-> interval is defined in both directions.**
   - SQL -> C (character SQL source -> interval C target): implemented (D1).
     The source must be a full ODBC interval literal
     (`INTERVAL '<value>' <qualifier>`) whose qualifier names the same
     interval type as the target. The parser implements the Character table's
     "All C interval types" states: trailing-field or fractional-second
     truncation `01S07`, leading-field precision loss `22015` for a valid
     literal whose declared precision exceeds the target's, invalid or
     mismatched text `22018`; leading and trailing spaces are ignored and the
     default leading precision is 2 (seconds precision 6) unless the ARD
     overrides them. An unspecified leading precision defaults to 2, so
     `INTERVAL '163' YEAR` is an invalid literal (`22018`); the captured
     `get_data_interval_overflow` matches the reference and is golden.
   - C -> SQL (character C source -> interval SQL target): implemented (D10).
     The reference defines the pair with a closed outcome list (n/a / `22015` /
     `22018`; no `01S07` and no `22001` for an interval target). The host
     converts to the target literal text (the rendered literal text used by
     the interval C source, PR #712) and reports `22015`/`22018`; see
     `sql-bind-parameter-interval-scalar.md`.
2. **Exact numeric <-> interval is not supported.**
   - SQL exact numeric -> interval C: `HYC00` for the six single-field
     targets (policy, 2026-12-15), `07006` for multi-field targets.
     Approximate and bit SQL -> interval C: `07006`.
   - C exact numeric or `SQL_C_NUMERIC` -> interval SQL: `HYC00` for the six
     single-field SQL interval types, `07006` for multi-field types.
     Approximate and bit C -> interval SQL: `07006`.
3. **A character source may pair with any target except GUID.** Character C
   input to a GUID SQL target is `07006` (the GUID table does not list a
   character source). Otherwise it may fail at runtime
   when the text is not a valid literal of the target: `22018` for an invalid
   numeric/interval literal or a mismatched temporal kind, `22007` for
   malformed datetime text on the SQL-to-C path, `22001`/`22003`/`22008` for
   the binding's own size/range rules. The pair is not rejected merely because
   parsing can fail.
4. **Per-function status is not duplicated here.** Use
   [`docs/developer/conformance-matrix.md`](conformance-matrix.md) for each
   export's gates and tests of record and
   [`docs/developer/odbc-support.md`](odbc-support.md) for the support
   summary. This document owns only the type-pair outcomes.
5. **No capture is the oracle for a reference-defined pair.** SQL Server has
   no interval column and cannot exercise interval SQL sources, GUID C
   structs, or the exact-numeric-to-interval policy; the capture also has no
   execute scenario that binds a `SQL_C_NUMERIC`, `SQL_C_GUID`, or interval C
   source. Those rows, and every Matrix 2 C-source row without a capture, are
   host-local unit-test contracts; the reference decides.

## Audit against the charts

### Deviations and dispositions

| ID | Pair or behavior | Reference | Host at `ef771b9c` | Disposition |
| --- | --- | --- | --- | --- |
| D1 | Character SQL -> interval C | Character table, "All C interval types": trailing-field truncation `01S07`, leading-field precision loss `22015`, invalid interval `22018`; Interval Literals: unspecified leading precision 2, seconds precision 6, sign outside quotes | Implemented: parser states `01S07`/`22015`/`22018`; default leading precision 2, seconds 6, ARD override; implied leading precision 2 makes `INTERVAL '163' YEAR` an invalid literal (`22018`), matching the captured `get_data_interval_overflow` (golden and green) | **no deviation** — implemented by `sql-parameter-conversion-fixes`; the capture matches the reference |
| D2 | Interval SQL -> interval C / other C targets | Interval pages: any same-class interval SQL type converts to any same-class interval C type; `01S07`/`22015` rows | Implemented: non-NULL interval SQL cell carried as canonical ODBC interval literal text in `Value.text` with the column's interval `type_code`, parsed with the same interval parser (`22018`/`22015`/`01S07`); no proto change; NULL succeeds | **no deviation** — implemented by `sql-parameter-conversion-fixes` |
| D3 | Exact numeric SQL -> single-field interval C | Numeric table, single-field interval row: success, `01S07`, `22015`; footnote [c] admits the exact numeric SQL types | `HYC00` by policy (2026-12-15); multi-field `07006` | **policy-declined** — already recorded in `docs/tracking/items/` (2026-12-15) |
| D4 | `SQL_C_BINARY` from non-binary SQL sources | Each source page defines the pair; the byte layout is driver-defined | Implemented canonical images | **no deviation**; `.claude/rules/odbc-behavior.md` still says `HYC00` — documentation inconsistency, see below |
| D5 | NULL + `SQL_C_GUID` on a non-GUID source | NULL rule: `SQL_NULL_DATA` before conversion | `SQL_SUCCESS`/`SQL_NULL_DATA` | **capture deviation** — SQL Server returns `07006`; host follows the reference; already a `PENDING_REPLAY` entry |
| D6 | `SQL_C_DEFAULT` over `SQL_WVARCHAR` | Default C types: `SQL_C_WCHAR` | `SQL_C_WCHAR` | **capture deviation** — SQL Server returns `SQL_C_CHAR`; host follows the reference; recorded |
| D7 | `SQL_C_DEFAULT` over `SQL_GUID` | Default C types: `SQL_C_GUID` | `SQL_C_GUID` | **reference-followed** — the former `get_data_default_guid_deviation` scenario was dropped with the vendor-construct scenarios (phase-0 `sql-normalization.md`); the row is host-local and the host follows the reference |
| D8 | `SQL_C_DEFAULT` C source -> any SQL target (C to SQL) | Default-type rule makes the pair defined | Implemented: resolves to the bound SQL type's default C type before classification (`SqlType::default_c_type`), same for input, input/output, output write-back, and `SQLSetPos` UPDATE bound columns; `HYC00` only when the SQL type has no default C type | **no deviation** — implemented by `sql-parameter-conversion-fixes` |
| D9 | Character C -> binary SQL | Character table defines the pair: `(Byte length of data) / 2 <= column byte length` n/a; `> column byte length` `22001`; not a hexadecimal value `22018` | Implemented: `floor(D/2)` bytes; over-length `22001`; non-hex `22018` | **no deviation** — landed PR #705; host-local unit tests `character_hex_*` (the mock rejects binary parameter literals) |
| D10 | Character C -> interval SQL | Character table defines the pair (`22015`/`22018`); the interval row's outcomes are a closed list with no `01S07` and no `22001` | Implemented: converts to the target literal text (rendered interval literal, the same text cell the interval C source uses) with `22015`/`22018` | **no deviation** — implemented by `sql-parameter-conversion-fixes` |
| D11 | `SQL_C_NUMERIC` C source | Numeric table defines the numeric/character/bit/single-field-interval pairs | Implemented: character `ok/22001`; exact `ok/01S07; 22003`; approximate `ok`; bit `ok/22001; 22003`; single-field interval `HYC00`; multi-field/other `07006` | **no deviation** — landed PR #701; the single-field interval `HYC00` is the frozen policy (D3) |
| D12 | `SQL_C_GUID` C source | GUID table defines the six character targets and `SQL_GUID` | Implemented: character `ok/22001` (`22018` unreachable); `SQL_GUID` `ok`; other `07006` | **no deviation** — landed PR #703; host-local unit tests |
| D13 | Interval C source | Year-Month/Day-Time tables define character, same-class interval, and single-field exact numeric | Implemented: character `ok/22001`; single-field exact `ok/22003`; same-class interval `ok/22015`; multi-field exact and cross-class/other `07006` | **no deviation** — landed PR #712; the same-class interval target is host-local rendered text (no wire interval variant) |
| D14 | Character SQL -> temporal C with malformed text | Character table: `22018` for "not a valid ...-value" | `22007` for text that is not a valid literal at all; `22018` for a valid literal of the wrong kind | **defer** — already recorded in the phase-2 Conflicts section and `docs/tracking/items/`; the SQLGetData SQLSTATE table has its own `22007` invalid-datetime state |
| D15 | Cross-class interval C -> interval SQL | Year-Month and Day-Time tables are class-local, so a cross-class pair is undefined (`07006`); the frozen spec's `interval_cross_class_target_is_07006` expects it | `07006`; `check_pair` confines an interval source to its own class | **no deviation** — fixed PR #712; `interval_cross_class_target_is_07006` is green |

D8, D10, D1, and D2 are implemented by `sql-parameter-conversion-fixes`
(only the D3 policy-declined exact-numeric-to-single-field-interval pair stays
deferred). D9, D11, D12, D13, and D15 landed earlier; none is a deviation.
The D1 `get_data_interval_overflow` capture (`22018`) matches the reference and
is golden and green; it is not a capture deviation.

### Reference-silent, driver-defined choices (not deviations)

- `SQL_C_BINARY` byte layout for each non-binary SQL source: the pages define
  the pair but not the bytes. The host canonical image is documented in the
  Matrix 1 notes.
- Binary C source -> fixed numeric/datetime SQL target: the page tests only
  the byte length, and "SQL data length" is not defined. The host uses the C
  structure/numeric width and returns `22003` on a mismatch.
- Character C -> datetime SQL over `ColumnSize`: the C to SQL Character table
  defines only validity states, so `22001` is the host's general
  right-truncation rule, not a reference rule.
- Character C -> exact numeric `22003`: the C to SQL Character table reports
  `22001` for both fractional and whole-digit truncation; the host reports
  `22003` for a value outside the representable numeric domain (resolved in
  the phase-3 spec), which is driver-defined.
- Approximate C -> exact numeric SQL fractional truncation: the reference
  makes `01S07` optional; the host truncates silently and reports only a
  whole-digit loss as `22003`.
- `SQL_C_DEFAULT` -> any C-to-SQL target: the reference leaves the default C
  type to the SQL type's entry in the Default C Data Types table; the host uses
  `SqlType::default_c_type` and follows that C type's row (D8, implemented).
  An SQL type with no default C type is `HYC00`.

### Captures that deviate

The captured `get_data_default_wvarchar_deviation` and
`get_data_null_new_targets` (the `SQL_C_GUID`-on-non-GUID NULL case) are
capture deviations: the host follows the reference. The harness lists both in
its `PENDING_REPLAY` set with those reasons. The former GUID-default deviation
scenario (`get_data_default_guid_deviation`) was dropped with the
vendor-construct scenarios (phase-0 `sql-normalization.md`), so the GUID
default row is now host-local. `get_data_interval_overflow` is not a deviation:
SQLSRV32 returns `22018` for `INTERVAL '163' YEAR` → `SQL_C_INTERVAL_YEAR`,
which matches the reference (implied leading precision 2 makes the literal
invalid); the scenario is golden and green. The captured `bind_parameter_*` success
paths (character, numeric, approximate, NULL, date-to-timestamp) are
reference-conformant and are the replay basis for Matrix 2.

### Documentation inconsistency found

`.claude/rules/odbc-behavior.md:316-317` (the `SQLBindCol` bullet) and `:621`
(the `SQLGetData` bullet) still say `SQL_C_BINARY` accepts a binary source only
and reports `HYC00` for another source family. The code, the phase-2
`SQL_C_BINARY from non-binary sources` contract, and this matrix implement the
canonical images. The D56 finding (2026-12-14 doc-audit round 4) is
resolved; its fix removed the "deferred" wording but left this clause. The
`7-rules-doc-sweep` task is merged (PR #502) and its proposal
`docs/archive/agent-changes/rules-doc-sweep.md` already replaces both clauses; only the
apply to `.claude/rules/odbc-behavior.md` remains. This audit may not edit
`.claude/`, so it reports a proposed `docs/tracking/items/<YYYY-MM>/<id>.md` entry rather than
editing the rules.

## Replay plan

This audit adds no scenario, baseline, capture, `REQUIRED_SCENARIOS` entry, or
`PENDING_REPLAY` entry. The matrices are the expected-outcomes table.

- **Matrix 1 replay basis.** Existing captured scenarios: `get_data_*`
  (`get_data_default_targets`, `get_data_numeric_target`,
  `get_data_interval_targets`,
  `get_data_interval_overflow`, `get_data_interval_invalid`,
  `get_data_char_to_numeric`, `get_data_char_to_numeric_invalid`,
  `get_data_char_to_temporal`, `get_data_char_to_temporal_invalid`,
  `get_data_null_new_targets`, the `get_data_*_targets` family,
  `get_data_bookmark_*`, and `bind_col_default_wvarchar_deviation`). Green
  except the entries the harness lists in `PENDING_REPLAY`:
  `get_data_default_wvarchar_deviation`, `get_data_null_new_targets` (the
  NULL + `SQL_C_GUID` case), `bind_col_default_wvarchar_deviation`,
  `get_data_bookmark_wrong_target` (a SQLSRV32 capture deviation), and
  `get_data_read_state_column_switch` / `get_data_read_state_character_targets`
  (SQLSRV32 capture deviations of the read-state reset); each stays
  `PENDING_REPLAY` with its recorded reason. The former
  `get_data_binary_target`/`get_data_binary_to_character` and
  `get_data_guid_target`/`get_data_default_guid_deviation` scenarios were
  dropped with the vendor-construct scenarios (phase-0
  `sql-normalization.md`), so the binary and GUID rows are now host-local.
- **Matrix 1 host-local rows.** `SQL_C_BINARY` from non-binary sources, the
  binary and GUID source rows (their captured scenarios were dropped), exact
  numeric -> interval C policy, the character -> interval C parser (D1), and
  the interval SQL text cell (D2) are unit-test-only. The D1/D2 cases are named
  in `docs/test-specs/phase-2/sql-get-data-c-data-types.md`; the interval SQL
  source carries its canonical interval literal text in `Value.text` with the
  column's interval `type_code`, with no proto change. The character overflow
  row (`get_data_interval_overflow`) is golden and matches the reference.
- **Matrix 2 replay basis.** Existing captured scenarios:
  `bind_parameter_execute_character_integer`,
  `bind_parameter_execute_character_varchar`, `bind_parameter_execute_date`,
  `bind_parameter_execute_date_to_timestamp`, `bind_parameter_execute_double`,
  `bind_parameter_execute_double_to_decimal`, `bind_parameter_execute_float`,
  `bind_parameter_execute_integer`, `bind_parameter_execute_null`,
  `bind_parameter_execute_output_value`,
  `bind_parameter_execute_input_output_value`, `bind_parameter_execute_time`,
  `bind_parameter_execute_timestamp`, and `bind_parameter_deferred_c_types`.
  Two are `PENDING_REPLAY` with their recorded reasons: SQLSRV32 rejects the
  `SQL_TYPE_DATE`/`SQL_TYPE_TIME` targets (`_date`, `_time`). The
  `sql-parameter-conversion-fixes` fixture adds `bind_parameter_execute_default_*`
  (D8), `bind_parameter_execute_output_binary`, `_output_numeric`, and
  `_output_guid`; they stay `PENDING_REPLAY` red-first until the host and mock
  implement them. The rest replay green; the mock sidecar models the
  character, timestamp, and date-cast predicates and the `{call}` echo
  procedure output.
- **Matrix 2 host-local rows.** `SQL_C_NUMERIC`, `SQL_C_GUID`, and the interval
  C input sources, character -> binary (D9), and character -> interval (D10)
  are unit-test-only for input: the capture executes parameterized statements
  but no execute scenario binds these C sources, and the mock rejects binary
  parameter literals. `SQL_C_DEFAULT` (D8) is unit-tested and captured
  (replay scenarios above). The landed rows are proven by the
  `numeric_struct_*`, `guid_*`, `interval_*`, `character_hex_*`, and
  `default_c_type_*` unit tests; the only still-deferred pair is D3 (exact
  numeric -> single-field interval), a unit test asserting `HYC00`.
- **Portability.** Captured SQL is ANSI/ODBC standard: `?` markers, standard
  date/time/timestamp and numeric literals. No SQL Server spelling is captured
  or required by these matrices. Interval and GUID C structs are host-local
  and cannot be captured against SQL Server.

## Landed conversion slices

The earlier conversion-matrix slices have landed on `origin/main` at the audit
revision; `sql-parameter-conversion-fixes` is the current in-flight task.

| Task | State | PR | Effect on this document |
| --- | --- | --- | --- |
| `3-sql-bind-parameter-numeric-c-struct` | `done`, `merged` | #701 | Implements the `SQL_C_NUMERIC` input rows (D11). |
| `3-sql-bind-parameter-guid-c-struct` | `done`, `merged` | #703 | Implements the `SQL_C_GUID` input rows (D12). |
| `3-sql-bind-parameter-character-binary` | `done`, `merged` | #705 | Implements character C -> binary SQL (D9). |
| `3-sql-bind-parameter-interval-c-sources` | `done`, `merged` | #712 | Implements the interval C source rows (D13) and fixes the cross-class family boundary (D15). |
| `sql-parameter-conversion-fixes` | in flight | — | Implements `SQL_C_DEFAULT` resolution (D8), character C -> interval SQL (D10), character -> interval C parser states (D1; implied leading precision 2 makes `INTERVAL '163' YEAR` invalid `22018`, matching the golden `get_data_interval_overflow`), and the interval SQL text cell (D2); only D3 stays deferred. |

## Cross-references

- [`docs/developer/conformance-matrix.md`](conformance-matrix.md) — per-export
  gates, tests of record, and replay scenarios.
- [`docs/developer/odbc-support.md`](odbc-support.md) — per-function support
  summary.
- `docs/test-specs/phase-2/sql-get-data-c-data-types.md` — SQL-to-C reference
  digest, target matrix, interval/GUID/binary sections, and capture
  deviations.
- `docs/test-specs/phase-3/sql-bind-parameter.md` — C-to-SQL reference digest,
  frozen input-conversion matrix, implemented-versus-deferred pairs, and
  SQLSTATE precedence.
- `docs/test-specs/phase-3/sql-bind-parameter-{interval-scalar,interval,numeric-c-struct,guid-c-struct,character-binary}.md`
  — the conversion rows and their landed PRs; only the policy-declined
  exact-numeric -> single-field interval rows (D3) remain deferred.
