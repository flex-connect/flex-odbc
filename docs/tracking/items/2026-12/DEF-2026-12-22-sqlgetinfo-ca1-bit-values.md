---
id: DEF-2026-12-22-sqlgetinfo-ca1-bit-values
kind: def
state: resolved
status_text: resolved (2026-12-23, static-cursor-self-update-detection)
title: `SQLGetInfo` `SQL_CA1_POS_*`/`SQL_CA1_LOCK_NO_CHANGE` constants are non-standard
date: 2026-12-22
track: odbc
order: 21
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetInfo
- Task: bulk-operations
- Found by: reference grill, while ADR 0040 (`bulk-operations`).
- Observed: `sdk/src/odbc/mod.rs` defines `SQL_CA1_LOCK_NO_CHANGE = 0x20`,
  `SQL_CA1_POS_POSITION = 0x80`, `SQL_CA1_POS_UPDATE = 0x100`,
  `SQL_CA1_POS_DELETE = 0x200`, and `SQL_CA1_POS_REFRESH = 0x400`; the Windows
  SDK `um/sqlext.h` values are 0x40, 0x200, 0x400, 0x800, and 0x1000. The SQL
  Server baseline capture `SQL_STATIC_CURSOR_ATTRIBUTES1 = 0x8124F` includes
  0x40, 0x200, and 0x1000 (and 0x80000 for `SQL_CA1_BULK_FETCH_BY_BOOKMARK`).
  The phase-9 spec `docs/test-specs/phase-9/sqlsetpos.md` and the host tests
  pin the non-standard values. The reference grill also flagged
  `SQL_CA2_CRC_EXACT` (host 0x1000; the grill's reading of `um/sqlext.h` is
  0x2000) for verification.
- Expected: `um/sqlext.h` `SQL_CA1_*`/`SQL_CA2_*` values; the reference's
  `SQLGetInfo` cursor-attribute bits.
- Needed: a separate fix PR (D4) correcting the constants, the phase-9 spec,
  and the host tests together; verify `SQL_CA2_CRC_EXACT` against `um/sqlext.h`
  first. ADR 0040 uses the standard values for the new `SQL_CA1_BULK_*` bits
  and does not change the pre-existing constants.
- Resolved (2026-12-23, static-cursor-self-update-detection): `sdk/src/odbc/mod.rs` now uses the standard `um/sqlext.h` `SQL_CA1_*`/`SQL_CA2_*` values (including `SQL_CA2_CRC_EXACT = 0x2000`, `SQL_CA1_LOCK_EXCLUSIVE`/`SQL_CA1_LOCK_UNLOCK`, and the `SQL_CA2_SENSITIVITY_*`/`SQL_SS_*` bits), and `sdk/src/odbc/info.rs` reports the capability-gated masks the updated conformance and ABI tests assert.
