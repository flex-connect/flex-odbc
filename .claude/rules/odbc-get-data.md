---
paths:
  - "sdk/src/odbc/result_set.rs"
  - "sdk/src/odbc/ffi/statement/fetch.rs"
  - "sdk/src/odbc/convert/**"
  - "sdk/src/odbc/convert/**/*"
  - "sdk/abi-tests/tests/statement_execution.rs"
  - "docs/test-specs/phase-2/**"
  - "docs/test-specs/phase-2/**/*"
  - "docs/test-specs/phase-9/**"
  - "docs/test-specs/phase-9/**/*"
  - "tools/sqlserver-baseline/Scenarios/FetchScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/BindScenarios.cs"
---

## ODBC SQLGetData

- `SQLGetData` reads the buffered `Page` without IPC. A never-executed/no-result
  statement, including a prepared but not executed statement, is `HY010`; an
  executed statement without a fetched row (nothing
  fetched, or the cursor ran past the end) is `24000`; a column outside
  `1..=result.columns.len()` is `07009`. A forward-only cursor with a rowset
  size greater than 1 is `HY109`; a scrollable block rowset reads the
  positioned row (the first row of the rowset after a fetch, or the row named
  by `SQLSetPos(SQL_POSITION)`), and a positioned row that was deleted or
  could not be fetched is `HY109` (ADR 0010 decision 15). The ANSI entrypoint
  supports the C targets in
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`: `SQL_C_CHAR`,
  `SQL_C_WCHAR`, the integer family (`STINYINT` through `UBIGINT`),
  `SQL_C_FLOAT`, `SQL_C_DOUBLE`, `SQL_C_BIT`, `SQL_C_TYPE_DATE`/`TIME`/
  `TIMESTAMP` (with the ODBC 2.x `SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP`
  identifiers 9/10/11 selecting the same structures), `SQL_C_NUMERIC`,
  `SQL_C_BINARY`, `SQL_C_GUID`, and every `SQL_C_INTERVAL_*`; `SQL_C_DEFAULT`
  resolves to the column's default C type (`HYC00` when the SQL type has no
  default). Character-to-numeric/temporal parsing and binary/GUID-to-character
  rendering follow the appendix tables. Fixed targets ignore `BufferLength`,
  write exactly the C type's size, and report that size as the indicator.
  Character targets use `BufferLength` bytes, NUL-terminate, and report the
  converted byte length available before this call's truncation (the remaining
  length on a continuation). `SQL_C_WCHAR` is UTF-16LE and both its
  `BufferLength` and indicator are bytes. A NULL cell sets `SQL_NULL_DATA` and
  returns `SQL_SUCCESS`; a null `StrLen_or_IndPtr` on NULL data is
  `SQL_ERROR`/`22002` before the column is consumed. A successful read consumes
  the column, so any later read of that column is `SQL_NO_DATA`, whatever the C
  target. Character text is
  canonical ODBC: bit `0`/`1`, decimals at their exact scale, doubles in
  shortest round-trip form, and timestamps `YYYY-MM-DD HH:MM:SS[.f...]` using
  the column's fractional digits. Error precedence: an unknown C identifier is
  `HY003`; `SQL_C_BINARY` converts every representable source family to the
  canonical little-endian image (character ANSI/UTF-16LE text bytes with the
  entrypoint's `01004` part read, exact numeric at its natural width or exact
  decimal text, approximate IEEE-754 LE, one bit byte, and the temporal
  `SQL_C_TYPE_*` struct bytes), and the non-character families reject an
  undersized buffer with `22003`; a source/target
  pair the appendix does not define is `07006`;
  whole-part loss is `22003`; fractional truncation is `01S07`; right
  truncation is `01004`. A negative buffer length is `HY090` and a null target
  is `HY009`. Column 0 is the bookmark column (ADR 0010 decision 12): with
  bookmarks off it is `07009`; a non-bookmark C target is `HY003`; a variable
  bookmark is 8 little-endian bytes and a fixed bookmark 4 bytes; a
  forward-only row has no bookmark and sets `SQL_NULL_DATA` (a null indicator
  is `22002`). Read state is keyed by `(column, target type)`: fixed targets are
  consumed after one successful read, character and binary part reads continue,
  and fetch/execute/page replacement reset the read. A consumed column —
  including a NULL cell — answers `SQL_NO_DATA` for every target. `SQLGetData`
  still reads a cell for a column that is also bound (the captured
  bound-column `07009` is Driver-Manager-only). During a streamed-output phase,
  `SQLGetData` reads the current streamed parameter by its 1-based ordinal with
  the same matrix and read-state rules: `SQL_APD_TYPE` resolves the binding's C
  type, `SQL_ARD_TYPE` and unknown targets are `HY003`, before the token is
  `HY010`, a wrong ordinal is `07009`, a consumed parameter is `SQL_NO_DATA`, a
  null target is `HY009`, and an explicit NULL cell reports `SQL_NULL_DATA`.
  There is no `SQLGetDataW`;
  `SQL_C_WCHAR` is the wide result target.
