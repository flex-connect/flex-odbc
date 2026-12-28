---
id: DEF-2026-12-08-infotype-999-odbc-reserved-undefined-ret
kind: def
state: resolved
status_text: resolved (2026-12-10, task `4-docs-hy096-closeout`)
title: InfoType 999 (ODBC-reserved, undefined) returns HYC00 in the capture; the host returns HY096
date: 2026-12-08
track: odbc
order: 210
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetInfo
- Found by: tester, capturing `get_info_reserved_undefined_info_type` (Phase 4)
- Observed: SQLSRV32 returns SQL_ERROR/HYC00 for InfoType 999. In the Windows
  SDK headers (`um/sql.h`, read through the windows-sys-generated constants),
  `SQL_INFO_FIRST` is 0, `SQL_INFO_LAST` is 114, and
  `SQL_INFO_DRIVER_START` is 1000; the ODBC-reserved low block therefore runs
  0-999, and 999 is a literal probe inside it, not `SQL_INFO_LAST`. The
  supported version (the driver targets ODBC 3.5 and reports "03.50") defines no InfoType 999. The
  reference page gives no numeric boundary; the header values are the source.
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  Comments say SQLGetInfo returns SQLSTATE HY096 (Invalid argument value) for
  values in the range reserved by ODBC but not defined by the supported
  version, and HYC00 (Optional feature not implemented) for unsupported
  driver-specific values.
- Decision (architect): the host returns HY096 for ODBC-reserved-undefined
  values and HYC00 for driver-specific values (1000 and 9999). The capture is
  kept as a documented deviation.
- Resolved (2026-12-10): the HY096 rule landed in #244 (commit a8855c6).
  `range_error` in `sdk/src/odbc/info.rs` classifies 0-999 and 10000-19999 as
  `InfoError::Reserved`, the FFI adapter posts `HY096`, and
  `test-harness/tests/connection_get_info.rs` pins 999, 10023, and 19999.
  `get_info_reserved_undefined_info_type` is a permanent `PENDING_REPLAY`
  entry in `test-harness/src/function_baseline_replay.rs`, and the
  reference-over-capture reason is recorded in
  `docs/test-specs/phase-4/sql-get-info.md`.
- Needed: none.
