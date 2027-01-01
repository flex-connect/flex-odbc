---
paths:
  - "sdk/src/odbc/diag.rs"
  - "sdk/src/odbc/error.rs"
  - "sdk/src/odbc/ffi/diagnostics.rs"
  - "sdk/src/odbc/ffi/common.rs"
  - "sdk/src/odbc/ffi/trace.rs"
  - "sdk/src/odbc/ffi/test_trust.rs"
  - "sdk/abi-tests/tests/diagnostics.rs"
  - "docs/test-specs/phase-1/**"
  - "docs/test-specs/phase-1/**/*"
  - "docs/test-specs/phase-10/**"
  - "docs/test-specs/phase-10/**/*"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/EnvironmentScenarios.cs"
---

## ODBC diagnostics

- Diagnostics are per handle: record numbers start at 1 (`SQLGetDiagRec` with
  `rec < 1` is `SQL_ERROR`), SQLSTATE is sanitized to five `[0-9A-Z]` bytes
  with the class matching severity (`HY000` error / `01000` warning fallback;
  a rejected raw value is appended to the message as `(raw SQLSTATE: <excerpt>)`),
  truncation returns `SQL_SUCCESS_WITH_INFO` (with `01004` where a diagnostic
  is expected), and negative buffer lengths are `SQL_ERROR`. Records are
  ordered first by row number (`SQL_ROW_NUMBER_UNKNOWN` -2, then
  `SQL_NO_ROW_NUMBER` -1/unset, then specific rows ascending by
  `SQL_DIAG_ROW_NUMBER`), then within a row by rank error, class `02`,
  warning (stable within a rank). The default cap is `MAX_RECORDS = 16` for
  non-fetch operations; a fetch raises it after the last clear to
  `min(rowset_size * (2 * bound_columns + 2), MAX_FETCH_RECORDS = 1_024)`
  clamped to at least 16 (where `bound_columns` counts bound column bindings
  plus a bookmark binding), and `clear` resets it to 16. A full sink evicts
  the newest warning before any error, and `push` never downgrades an existing
  `SQL_ERROR` to `SQL_SUCCESS_WITH_INFO`. Fetch records carry the 1-based
  rowset element in `SQL_DIAG_ROW_NUMBER` (including `01S01`);
  `SQLExtendedFetch` puts a failed row's error record before `01S01` and
  `01S01` before warning detail (a warning-only row starts with `01S01`), and
  row-number ordering keeps each row's records together.
  `SQLConnect`/`SQLDriverConnect` auth rejection is `08001`,
  `SQLGetInfo` no-environment is `08S01`, `SQLSetEnvAttr` stays `08S01`, and
  cancel transport stays `08001` (ADR 0002). `SQL_DIAG_MESSAGE_TEXT` is
  prefixed `[Flex Connect][flex-odbc]` for host records and
  `[Flex Connect][flex-odbc][<SQL_DBMS_NAME>]` for sidecar records when the
  connection cached a non-empty `SQL_DBMS_NAME` (two-element otherwise; ENV
  always two-element); ANSI diagnostic truncation keeps whole characters, and
  `SQL_MAX_STATEMENT_LEN` reports 33,521,664 with over-cap statement text
  `HY000`. `SQLGetDiagField` answers the header fields (`NUMBER`, `RETURNCODE`,
  `CURSOR_ROW_COUNT`, `ROW_COUNT`, `DYNAMIC_FUNCTION`, `DYNAMIC_FUNCTION_CODE`)
  without a record number, and the record fields `SQLSTATE`, `NATIVE`,
  `MESSAGE_TEXT`, `SQL_DIAG_CLASS_ORIGIN`, `SQL_DIAG_SUBCLASS_ORIGIN`,
  `SQL_DIAG_CONNECTION_NAME`, `SQL_DIAG_SERVER_NAME`, `SQL_DIAG_ROW_NUMBER`,
  and `SQL_DIAG_COLUMN_NUMBER`. `SQL_DIAG_CLASS_ORIGIN` is the sidecar's value
  or the derived default: `"ODBC 3.0"` for class `IM` only and `"ISO 9075"` for
  every other class, including class `HY` and the `HYTxx` subclasses (ADR
  0035). `SQL_DIAG_SUBCLASS_ORIGIN` is `"ODBC 3.0"`
  for the reference's 42-code list (including `HY095`/`HYT00`/`HYT01`/`IM001`-`IM012`
  except `IM009`) and `"ISO 9075"` otherwise. `SQL_DIAG_CONNECTION_NAME` is the
  DSN name, else the fail-closed redacted connection string, else empty (empty
  for an ENV handle and a never-connected DBC); `SQL_DIAG_SERVER_NAME` is the
  connection's `Server` value and equals `SQLGetInfo(SQL_DATA_SOURCE_NAME)`
  (empty for an ENV handle or unknown). `SQL_DIAG_DYNAMIC_FUNCTION` and
  `SQL_DIAG_DYNAMIC_FUNCTION_CODE` are statement-only header fields returning
  the Unknown empty string and `SQL_DIAG_UNKNOWN_STATEMENT` (0), `SQL_ERROR` on
  a non-statement handle. Every defined identifier (1-12, -1247, -1248, -1249)
  returns `SQL_SUCCESS` with its value or the undefined value; only an invalid
  identifier is `SQL_ERROR`. `SQL_DIAG_ROW_NUMBER` (`SQLLEN`) and
  `SQL_DIAG_COLUMN_NUMBER` (`SQLINTEGER`) report the record's row/column or
  `SQL_NO_ROW_NUMBER`/`SQL_NO_COLUMN_NUMBER` (-1) when unset; fetch records
  use the 1-based rowset element (`SQL_DIAG_COLUMN_NUMBER` stays -1).
  `SQLGetDiagFieldW` mirrors the ANSI form for all fields: `SQLSTATE`,
  `MESSAGE_TEXT`, `SQL_DIAG_CLASS_ORIGIN`, `SQL_DIAG_SUBCLASS_ORIGIN`,
  `SQL_DIAG_CONNECTION_NAME`, `SQL_DIAG_SERVER_NAME`, and
  `SQL_DIAG_DYNAMIC_FUNCTION` are UTF-16LE, its `BufferLength` is a **byte**
  length that must be even and its `StringLengthPtr` is a byte count (10 for
  `SQLSTATE`, 2 x units for a message or origin), unlike `SQLGetDiagRecW`'s
  unit counts; truncation is pair-safe `SQL_SUCCESS_WITH_INFO`, header fields
  ignore `RecNumber`, record below 1, negative/odd character length, an invalid
  identifier, and statement-only fields on a non-statement handle are
  `SQL_ERROR`, past the end is `SQL_NO_DATA`, and it posts no diagnostic for
  itself. The Windows DM copies a failed connect's record only when
  `SQLGetDiagFieldW` answers identifiers 8, 9, 10, and 11.
