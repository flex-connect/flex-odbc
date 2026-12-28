---
id: DEF-2026-12-05-header-field-recnumber-is-ignored-for-he
kind: def
state: resolved
status_text: resolved in the reference's favor
title: Header-field RecNumber is ignored for header fields
date: 2026-12-05
track: odbc
order: 330
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: `SQLGetDescField(ARD, 7, SQL_DESC_COUNT)` returns `SQL_NO_DATA`
  (`get_desc_field_header_with_rec_number` and the wide
  `get_desc_field_w_header_with_rec_number`) although the reference states that
  `RecNumber` is ignored for header fields; the same reference also returns
  `SQL_NO_DATA` when `RecNumber` exceeds the record count.
- Decision (reference-first, `docs/spec-precedence-audit.md` A2): the explicit
  header-field rule wins. The host ignores `RecNumber` for every header field,
  removes the application-descriptor positive out-of-range gate, and returns
  `SQL_SUCCESS` with the header value. The Returns out-of-range rule applies to
  record fields only. The negative-`RecNumber` 07009 check is explicit and
  stays. The SQLSRV32 `SQL_NO_DATA` capture stays frozen in the baseline as a
  documented deviation; both scenarios are `PENDING_REPLAY`.
- Needed: none; landed 2026-12-06 by `7-spec-fix-desc-header-recnum` (host
  read path, host unit test and ABI test; the capture stays frozen).
