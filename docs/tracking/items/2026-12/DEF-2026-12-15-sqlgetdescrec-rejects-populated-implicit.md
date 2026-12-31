---
id: DEF-2026-12-15-sqlgetdescrec-rejects-populated-implicit
kind: def
state: resolved
status_text: resolved (2026-12-24, task sql-documented-deviation-closeout, PR #983)
title: SQLGetDescRec rejects populated implicit ARD record 0 with 07009
date: 2026-12-15
track: odbc
order: 98
rationale: resolved by task sql-documented-deviation-closeout; reference-first bookmark record 0 on the implicit and explicit ARD, APD/IPD/IRD 07009; tested by get_desc_rec_bookmark_record_through_the_dll (ANSI and wide)
evidence: `docs/deferred/archive/2026-12.md:2203-2232`, `sdk/abi-tests/tests/statement_descriptor.rs:6214`
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLGetDescRec
- Found by: task-coder while reinterpreting the record model for task
  `9-bookmark-descriptor-record` (Phase 9)
- Observed: SQLSRV32 returns SQL_ERROR/`07009` for `SQLGetDescRec(ARD, 0)` and
  `SQLGetDescRecW(ARD, 0)` with bookmarks off
  (`get_desc_rec_bookmark_rec_number_application`,
  `get_desc_rec_w_bookmark_rec_number_application`), even though the ODBC 3.5
  reference makes record 0 the bookmark record and its `07009` text names only
  the IPD and the bookmarks-off IRD. The same scenarios' APD record 0 is
  `07009` and an explicitly allocated descriptor record 0 is `SQL_SUCCESS` in
  both the capture and the host.
- Decision (reference-first; ADR 0010 decision 14): the host exposes the
  bookmark record on the implicit and explicit ARD, so record 0 is
  `SQL_SUCCESS` with bookmarks off; the APD and IPD stay `07009`. Both
  `*_bookmark_rec_number_application` scenarios remain explicit
  `PENDING_REPLAY` entries recording the captured `07009`; the capture is never
  the host expectation. The host-only contract and its ABI coverage are in
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.
- Task: sql-documented-deviation-closeout
- PR: #983
- Resolved (2026-12-24, sql-documented-deviation-closeout): reference-first
  closeout per ADR 0010 decision 14; ODBC 3.5 makes record 0 the bookmark
  record and names only the IPD and the bookmarks-off IRD in the `07009` text,
  so the host accepts implicit and explicit ARD record 0 with `SQL_SUCCESS`
  (default TYPE `SQL_C_DEFAULT` 99, OCTET_LENGTH 0 with bookmarks off) and
  rejects implicit APD/IPD and bookmarks-off IRD record 0 with
  `SQL_ERROR`/`07009`. Pinned by the ABI test
  `get_desc_rec_bookmark_record_through_the_dll` in
  `sdk/abi-tests/tests/statement_descriptor.rs` (ANSI and wide). The SQLSRV32
  `07009` capture stays a documented deviation in both phase-5 scenarios,
  which remain explicit `PENDING_REPLAY` entries; no scenario, capture, or
  baseline change.
