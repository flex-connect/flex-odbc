---
id: DEF-2026-12-06-sqlsetdescfieldw-rejects-wide-ipd-sql-de
kind: def
state: resolved
status_text: resolved (follow the reference; ANSI precedent)
title: SQLSetDescFieldW rejects wide IPD SQL_DESC_NAME with HY092
date: 2026-12-06
track: odbc
order: 296
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescFieldW
- Found by: task-tester, while capturing `SQLSetDescFieldW` (Phase 5)
- Observed: SQLSRV32 returns `SQL_ERROR`/`HY092` for wide IPD
  `SQL_DESC_NAME` for BMP text, an astral surrogate pair, `SQL_NTS`, an odd
  byte length, and a length including the terminator. The captured negative
  `BufferLength` is `HY090`, unaffected.
- Expected: the reference classifies `SQL_DESC_NAME` as IPD R/W and says it is
  undefined only if the driver does not support named parameters.
- Decision (user, 2026-12-06, inherited from `SQLSetDescField`): follow the
  reference. The host accepts and stores the wide field.
  `set_desc_field_w_ipd_name_bmp_accent`,
  `set_desc_field_w_ipd_name_surrogate_pair`, `set_desc_field_w_ipd_name_nts`,
  `set_desc_field_w_odd_character_buffer_length`, and
  `set_desc_field_w_character_buffer_length_includes_terminator` are explicit
  `PENDING_REPLAY` entries whose reasons record the `HY092` capture;
  `test-data/expected/*` is unchanged. The captured negative-length `HY090`
  scenario is `flex`/`portable` and replays green under the direct-FFI rule.
