---
id: DEF-2026-12-05-descriptor-diagnostics-are-posted-on-the
kind: def
state: resolved
status_text: resolved (reference-first)
title: Descriptor diagnostics are posted on the statement handle
date: 2026-12-05
track: odbc
order: 329
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField
- Found by: task-tester, while capturing `SQLGetDescField` (Phase 5)
- Observed: SQLSRV32 posts `SQLGetDescField` SQLSTATEs on
  `SQL_HANDLE_DESC`/the descriptor handle; the reference says to read them with
  `SQL_HANDLE_STMT`/the statement.
- Decision (reference-first, `docs/spec-precedence-audit.md` A3): the host
  clears and posts `SQLGetDescField`/`SQLGetDescFieldW` diagnostics on the
  parent statement's sink for the four implicit descriptors (ARD/APD/IRD/IPD),
  and the ABI and replay tests read `SQL_HANDLE_STMT`. A standalone explicit
  descriptor that is not bound to a statement has no statement handle, so it
  keeps posting on `SQL_HANDLE_DESC`; that is the documented driver choice
  where the reference wording presumes an association.
- Needed: none; landed 2026-12-07 by `7-spec-fix-desc-diagnostics-handle`
  (shared ANSI/wide host body, ABI and replay tests, both Phase 5 specs). The
  SQLSRV32 capture stays frozen in the baseline as a documented deviation; the
  replay runner reads the live SQLSTATE from the owning statement, so no
  `PENDING_REPLAY` entry is added.
