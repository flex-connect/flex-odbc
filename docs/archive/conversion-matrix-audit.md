# Conversion matrix audit

Archived from `docs/developer/conversion-matrix.md`. The matrices and settled
policy stay in [conversion-matrix.md](../developer/conversion-matrix.md);
this file keeps the audit trail, replay plan, and landed slices.

## Audit against the charts

### Deviations and dispositions

| ID | Pair or behavior | Reference | Host at `ef771b9c` | Disposition |
| --- | --- | --- | --- | --- |
| D1 | Character SQL -> interval C | Character table, "All C interval types": trailing-field truncation `01S07`, leading-field precision loss `22015`, invalid interval `22018`; Interval Literals: unspecified leading precision 2, seconds precision 6, sign outside quotes | Implemented: parser states `01S07`/`22015`/`22018`; default leading precision 2, seconds 6, ARD override; implied leading precision 2 makes `INTERVAL '163' YEAR` an invalid literal (`22018`), matching the captured `get_data_interval_overflow` (golden and green) | **no deviation** — implemented by `sql-parameter-conversion-fixes`; the capture matches the reference |
| D2 | Interval SQL -> interval C / other C targets | Interval pages: any same-class interval SQL type converts to any same-class interval C type; `01S07`/`22015` rows | Implemented: non-NULL interval SQL cell carried as canonical ODBC interval literal text in `Value.text` with the column's interval `type_code`, parsed with the same interval parser (`22018`/`22015`/`01S07`); no proto change; NULL succeeds | **no deviation** — implemented by `sql-parameter-conversion-fixes` |
| D3 | Exact numeric SQL -> single-field interval C | Numeric table, single-field interval row: success, `01S07`, `22015`; footnote [c] admits the exact numeric SQL types | `HYC00` by policy (2026-12-15); multi-field `07006` | **policy-declined** — already recorded in `docs/tracking/items/` (2026-12-15) |
| D4 | `SQL_C_BINARY` from non-binary SQL sources | Each source page defines the pair; the byte layout is driver-defined | Implemented canonical images | **no deviation** — implemented canonical images; the per-area rules (`.claude/rules/odbc-bind.md`, `.claude/rules/odbc-get-data.md`) document the canonical images |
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

### Documentation inconsistency (resolved)

The former `.claude/rules/odbc-behavior.md` clauses that said `SQL_C_BINARY`
accepts a binary source only and reports `HYC00` for another source family were
replaced by the per-area rules: `.claude/rules/odbc-bind.md` and
`.claude/rules/odbc-get-data.md` now document the canonical images, matching
the code, the phase-2 `SQL_C_BINARY from non-binary sources` contract, and this
matrix.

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

| Task | State | PR | Effect on conversion-matrix.md |
| --- | --- | --- | --- |
| `3-sql-bind-parameter-numeric-c-struct` | `done`, `merged` | #701 | Implements the `SQL_C_NUMERIC` input rows (D11). |
| `3-sql-bind-parameter-guid-c-struct` | `done`, `merged` | #703 | Implements the `SQL_C_GUID` input rows (D12). |
| `3-sql-bind-parameter-character-binary` | `done`, `merged` | #705 | Implements character C -> binary SQL (D9). |
| `3-sql-bind-parameter-interval-c-sources` | `done`, `merged` | #712 | Implements the interval C source rows (D13) and fixes the cross-class family boundary (D15). |
| `sql-parameter-conversion-fixes` | in flight | — | Implements `SQL_C_DEFAULT` resolution (D8), character C -> interval SQL (D10), character -> interval C parser states (D1; implied leading precision 2 makes `INTERVAL '163' YEAR` invalid `22018`, matching the golden `get_data_interval_overflow`), and the interval SQL text cell (D2); only D3 stays deferred. |
