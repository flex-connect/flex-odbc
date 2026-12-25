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
  `rec < 1` is `SQL_ERROR`), SQLSTATE is 5 bytes, truncation returns
  `SQL_SUCCESS_WITH_INFO` (with `01004` where a diagnostic is expected), and
  negative buffer lengths are `SQL_ERROR`. `SQLGetDiagField` answers the header
  fields (`NUMBER`, `RETURNCODE`, `CURSOR_ROW_COUNT`, `ROW_COUNT`) without a
  record number, and the record fields `SQLSTATE`, `NATIVE`, `MESSAGE_TEXT`,
  `SQL_DIAG_CLASS_ORIGIN`, `SQL_DIAG_ROW_NUMBER`, and
  `SQL_DIAG_COLUMN_NUMBER`. `SQL_DIAG_CLASS_ORIGIN` is the sidecar's value or
  the derived default: `"ODBC 3.0"` for class `IM` or `HY` (including `HYTxx`;
  the reference is ambiguous for `HY`, a documented deviation) and `"ISO 9075"`
  for every other class. `SQL_DIAG_ROW_NUMBER` (`SQLLEN`) and
  `SQL_DIAG_COLUMN_NUMBER` (`SQLINTEGER`) report the record's row/column or
  `SQL_NO_ROW_NUMBER`/`SQL_NO_COLUMN_NUMBER` (-1) when unset.
  `SQLGetDiagFieldW` mirrors the ANSI form for the implemented fields
  (`NUMBER`, `RETURNCODE`, `CURSOR_ROW_COUNT`, `ROW_COUNT`, `SQLSTATE`,
  `NATIVE`, `MESSAGE_TEXT`, `SQL_DIAG_CLASS_ORIGIN`, `SQL_DIAG_ROW_NUMBER`,
  `SQL_DIAG_COLUMN_NUMBER`): `SQLSTATE`, `MESSAGE_TEXT`, and
  `SQL_DIAG_CLASS_ORIGIN` are UTF-16LE, its `BufferLength` is a **byte** length
  that must be even and its `StringLengthPtr` is a byte count (10 for
  `SQLSTATE`, 2 x units for a message or class origin), unlike
  `SQLGetDiagRecW`'s unit counts; truncation is pair-safe
  `SQL_SUCCESS_WITH_INFO`, header fields ignore `RecNumber`, record below 1 and
  an unknown identifier are `SQL_ERROR`, past the end is `SQL_NO_DATA`, and it
  posts no diagnostic for itself.
