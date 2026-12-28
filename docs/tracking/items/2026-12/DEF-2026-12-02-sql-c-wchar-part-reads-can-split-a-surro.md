---
id: DEF-2026-12-02-sql-c-wchar-part-reads-can-split-a-surro
kind: def
state: resolved
status_text: resolved
title: SQL_C_WCHAR part reads can split a surrogate pair
date: 2026-12-02
track: odbc
order: 389
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing the `SQLGetData` C conversions (Phase 2)
- Observed: `get_data` encodes to UTF-16LE and copies whole 2-byte units, so a
  non-BMP character can be split across calls. No capture covers one.
- Expected: truncate on whole code points, like the CP_ACP DBCS case below.
- Resolved: the `SQL_C_WCHAR` part-read path holds a high surrogate that would
  end the copied units when the value continues, so no lone surrogate is
  written; the next call completes the pair. `StrLen_or_IndPtr` (bytes remaining
  at the start of the call), the NUL terminator, and `01004` are unchanged. The
  reference truncates in bytes and is silent on surrogate boundaries, so the
  pair hold is the host's documented choice, not a capture. The one-shot
  bound-column (`SQLFetch`/`SQLBindCol`) truncation and ANSI/`CP_ACP` part reads
  keep their behavior. Pinned by
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md` ("SQL_C_WCHAR
  part-read pair safety") and the ABI tests `get_data_wchar_pair_part_read`,
  `get_data_wchar_pair_exact_fit`, and
  `get_data_wchar_pair_insufficient_buffer`. The ANSI/`CP_ACP` DBCS part-read
  item below remains open.
