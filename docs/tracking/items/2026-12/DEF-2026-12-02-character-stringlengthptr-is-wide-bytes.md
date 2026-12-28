---
id: DEF-2026-12-02-character-stringlengthptr-is-wide-bytes
kind: def
state: resolved
status_text: resolved (2026-12-15)
title: Character StringLengthPtr is wide bytes on the DM truncation paths
date: 2026-12-02
track: odbc
order: 350
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetInfo
- Found by: tester, while capturing `get_info_name_truncated`,
  `get_info_buffer_length_zero`, and `get_info_null_info_value` (Phase 4)
- Observed: SQL_DRIVER_NAME is 12 ANSI bytes ("SQLSRV32.DLL"), but the
  truncation path (`BufferLength` 4), the zero buffer, and the null
  `InfoValuePtr` path all report `StringLengthPtr` 24, the UTF-16 byte count
  left behind by the Driver Manager's ANSI-to-Unicode thunk. A full 256-byte
  read reports 12.
- Expected: the [SQLGetInfo
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  defines `StringLengthPtr` as the ANSI byte count excluding the terminator.
  This is the same DM artifact recorded for SQLColAttribute.
- Needed: the host implements the reference's ANSI byte count
  (`sdk/src/odbc/info.rs` and the `SQLGetInfo` adapter) and the host-only
  `test-harness/tests/connection_get_info.rs` asserts the untruncated ANSI
  length; the fixture matches only `return`/`sql_state`, so the captured 24 is
  not pinned. The DM wide-byte artifact remains on the capture path; revisit
  only if the DM tier needs the captured value pinned.
- Resolution: closed 2026-12-15. The host returns the reference's untruncated
  ANSI byte count (`sdk/src/odbc/info.rs` and the `SQLGetInfo` adapter), and
  `test-harness/tests/connection_get_info.rs` pins it for the truncation,
  zero-buffer, and null-`InfoValuePtr` reads. The fixture matches only
  `return`/`sql_state`, so the DM's wide-byte `StringLengthPtr` is a capture
  artifact, never the host expectation.
