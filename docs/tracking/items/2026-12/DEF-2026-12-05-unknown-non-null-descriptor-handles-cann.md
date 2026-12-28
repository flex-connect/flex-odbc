---
id: DEF-2026-12-05-unknown-non-null-descriptor-handles-cann
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-get-desc-field-deferred-closeout)
title: Unknown non-null descriptor handles cannot be captured
date: 2026-12-05
track: odbc
order: 333
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: an unknown non-null `SQLHDESC` access-violates in `odbc32.dll`
  (`0xC0000005`), so only the null and wrong-type probes are captured
  (`get_desc_field_invalid_handle`, `get_desc_field_wrong_handle_type`, both
  `flex`/`dm`). Direct-FFI callers still get `SQL_INVALID_HANDLE` from the
  host.
- Expected: undefined behavior in the Driver Manager; the host contract is
  `SQL_INVALID_HANDLE` for a stale or bogus token.
- Needed: none.
- Resolved (2026-12-23, sql-get-desc-field-deferred-closeout): closed as a
  documented Driver Manager capture limitation with no host change. The
  Windows Driver Manager access-violates on an unknown non-null `SQLHDESC`
  before the driver sees the call, so only the null and wrong-type probes are
  captured; direct FFI resolves the token through
  `handles::from_handle`/`get_desc` (`DescCtx::resolve`) and returns
  `SQL_INVALID_HANDLE` for a bogus or stale handle. No host, baseline, or
  capture change.
