# `SQLGetDiagField`/`SQLGetDiagFieldW` remaining fields rule — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the diagnostics bullet (the last
  bullet of the file)
- Status: proposed 2026-12-21 (task `sql-get-diag-field-record-fields`);
  pending operator apply.
- Scope: the diagnostics bullet only. The rest of the file is unchanged. Do not
  reflow or renumber the rest of the file.

## Apply step

In `.claude/rules/odbc-behavior.md`, replace the diagnostics bullet identified
below with the replacement. The preceding `SQLNativeSql` bullet and the
following "To add an entrypoint" bullet are unchanged.

## Before (verbatim)

```markdown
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
```

## After (verbatim replacement)

```markdown
- Diagnostics are per handle: record numbers start at 1 (`SQLGetDiagRec` with
  `rec < 1` is `SQL_ERROR`), SQLSTATE is 5 bytes, truncation returns
  `SQL_SUCCESS_WITH_INFO` (with `01004` where a diagnostic is expected), and
  negative buffer lengths are `SQL_ERROR`. `SQLGetDiagField` answers the header
  fields (`NUMBER`, `RETURNCODE`, `CURSOR_ROW_COUNT`, `ROW_COUNT`,
  `DYNAMIC_FUNCTION`, `DYNAMIC_FUNCTION_CODE`) without a record number, and the
  record fields `SQLSTATE`, `NATIVE`, `MESSAGE_TEXT`, `SQL_DIAG_CLASS_ORIGIN`,
  `SQL_DIAG_SUBCLASS_ORIGIN`, `SQL_DIAG_CONNECTION_NAME`,
  `SQL_DIAG_SERVER_NAME`, `SQL_DIAG_ROW_NUMBER`, and
  `SQL_DIAG_COLUMN_NUMBER`. `SQL_DIAG_CLASS_ORIGIN` is the sidecar's value or
  the derived default: `"ODBC 3.0"` for class `IM` or `HY` (including `HYTxx`;
  the reference is ambiguous for `HY`, a documented deviation) and `"ISO 9075"`
  for every other class. `SQL_DIAG_SUBCLASS_ORIGIN` is `"ODBC 3.0"` for the
  reference's 42-code list (including `HY095`/`HYT00`/`HYT01`/`IM001`-`IM012`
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
  `SQL_NO_ROW_NUMBER`/`SQL_NO_COLUMN_NUMBER` (-1) when unset.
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
```

## Verification

- After the task lands, the claim holds: `sdk/src/odbc/ffi/diagnostics.rs` implements the new fields
  on both `SQLGetDiagField` and `SQLGetDiagFieldW`, the 42-code subclass-origin
  list, the defined-but-undefined rule, and the connection/server name
  derivation; `SQLGetInfo(SQL_DATA_SOURCE_NAME)` returns the same server name.
- `sdk/src/odbc/ffi/diagnostics.rs` unit tests
  (`subclass_origin_follows_the_reference_list`,
  `diag_field_reads_connection_and_server_names`,
  `connection_name_redacts_secrets_and_malformed_strings`,
  `dynamic_function_fields_are_statement_header_fields`,
  `defined_diag_identifiers_succeed_and_invalid_ones_fail`,
  `new_string_fields_*`, `diag_field_new_string_fields_ansi_w_parity`) and
  `sdk/abi-tests/tests/diagnostics.rs`
  (`get_diag_field_record_fields_through_the_dll`,
  `failed_driver_connect_w_answers_the_dm_copy_sequence`) pin the rule.
- `docs/test-specs/phase-5/sql-get-diag-field-record-fields.md` carries the
  full contract; `docs/test-specs/phase-5/sql-get-diag-field-w.md` points at it.
- No code, spec, or baseline change is part of this proposal.
