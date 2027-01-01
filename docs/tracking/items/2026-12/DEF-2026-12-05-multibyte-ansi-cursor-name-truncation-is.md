---
id: DEF-2026-12-05-multibyte-ansi-cursor-name-truncation-is
kind: def
state: resolved
status_text: resolved (2026-12-24, task sql-get-cursor-name-multibyte-ansi-capture, PR #979)
title: Multibyte ANSI cursor-name truncation is uncaptured
date: 2026-12-05
track: odbc
order: 321
rationale: resolved by task sql-get-cursor-name-multibyte-ansi-capture; UTF-8 manifest capture and CP_ACP replay landed
evidence: `docs/deferred/archive/2026-12.md:7238-7280`, queue task `sql-get-cursor-name-multibyte-ansi-capture` (done, PR #979)
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLGetCursorName
- Found by: coder, while implementing `SQLGetCursorName` (Phase 5)
- Observed: every captured cursor name is ASCII, so the oracle cannot
  distinguish character-count from byte-count truncation. The host copies the
  longest whole-character ANSI prefix that fits in `BufferLength - 1` bytes
  and warns `01004` whenever the full encoded name does not fit; a unit test
  pins the no-split rule under any `CP_ACP`.
- Expected: [SQLGetCursorName
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetcursorname-function?view=sql-server-ver17)
  — `BufferLength` and `NameLengthPtr` are described as character counts, and
  truncation leaves room for the NUL terminator.
- Capture attempt (2026-12-11): the capture environment is single-byte — the
  client `GetACP()` is 1252, the only installed SQL Server driver is the
  legacy `SQL Server` (SQLSRV32), and both `SERVERPROPERTY('Collation')` and
  the `flex_odbc_test` database collation are `SQL_Latin1_General_CP1_CI_AS`
  — so no multibyte name can cross the ANSI boundary. Changing the database
  collation does not help: the ANSI ABI converts with the client's
  per-process `CP_ACP`. The planned scenario
  `get_cursor_name_ansi_multibyte_truncation` is recorded in
  `docs/test-specs/phase-5/sql-get-cursor-name.md` but stays uncaptured; no
  baseline, scenario, or `REQUIRED_SCENARIOS` entry was fabricated.
- Needed: capture a non-ASCII (DBCS) cursor name on a client whose active code
  page is DBCS (for example CP936 with a `Chinese_PRC_CI_AS` database) before
  treating the byte-capacity convention as oracle-backed. A per-process
  alternative is a capture-tool manifest `activeCodePage=65001`, which changes
  the code page for every ANSI scenario and needs its own tooling review. The
  harness must also encode a captured non-ASCII ANSI name in `CP_ACP` before
  the scenario can replay (the mapping currently uses `str::as_bytes()`,
  UTF-8, while the host decodes `CP_ACP`).
- Task: sql-get-cursor-name-multibyte-ansi-capture
- PR: #979
- Resolved (2026-12-24, sql-get-cursor-name-multibyte-ansi-capture): the baseline tool now embeds `app.manifest` with
  `<activeCodePage>UTF-8</activeCodePage>`, so its process `GetACP()` is 65001,
  and `--capture` records `activeCodePage` in `capturedWith`. Under ODBC Driver
  18 for SQL Server (`msodbcsql18.dll` 18.07.0001), DBMS 16.00.4245, database
  `flex_odbc_test`, the new scenario
  `get_cursor_name_ansi_multibyte_truncation` sets cursor name `"ab中cd"` and
  captures `SQL_SUCCESS_WITH_INFO`/`01004` with text `"ab"` and `NameLengthPtr`
  5 for `BufferLength` 4, backing the host's whole-character byte truncation.
  The scenario is `flex`/`portable`, in `REQUIRED_SCENARIOS`, and documented
  in `docs/test-specs/phase-5/sql-get-cursor-name.md`; replay expects it green
  in the golden list once the harness `SQLSetCursorName` mapping encodes the
  name with `encode_ansi` (CP_ACP) and the harness CLI embeds the UTF-8
  manifest.
