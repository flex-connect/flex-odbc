---
id: DEF-2026-12-08-the-dm-posts-no-01004-for-a-truncated-sq
kind: def
state: wontfix
status_text: resolved (2026-12-24, won't-do)
title: The DM posts no 01004 for a truncated SQLDriverConnectW echo
date: 2026-12-08
track: cross-cutting
order: 212
rationale: owner decision 2026-12-24: the recordless DM path is a Driver Manager behavior, not a host defect; won't-do
evidence: `docs/deferred/archive/2026-12.md:4932-4956`
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, fixing `6-dm-wide-entrypoint-case` after the provisioned
  tier failed at scenario 1.
- Observed: through `odbc32.dll`, the Driver Manager completes the connection
  string before the driver sees it: the provisioned `flex-odbc Test` DSN
  echoes `DSN=flex-odbc Test;Driver=flex-odbc;` (36 SQLWCHAR units), not the
  application's 19-unit `DSN=flex-odbc Test;`. With an 8-unit
  `OutConnectionString` it returns `SQL_SUCCESS_WITH_INFO` and writes the first
  seven units plus the untruncated 36-unit `StringLength2Ptr`, but posts no
  diagnostic record; `SQLGetDiagRec` on the connection reports nothing. The
  driver itself posts `01004` when called directly (pinned by the ABI tier);
  the recordless path appears only through `odbc32.dll`, and the DM-to-driver
  call was not traced.
- Expected: the reference says the Driver Manager constructs the connection
  string it passes to the driver, and its `01004` row is not marked (DM), so
  the enriched, recordless copy is a DM behavior the reference does not
  describe, not a host defect. The DM tier captures the completed echo with a
  full buffer and derives its truncation expectations from it.
- Needed: none for the host. The DM tier accepts `01004` or no record and
  prints a `NOTE`; revisit only if a future DM build starts posting the record.
- Resolved (2026-12-24, won't-do): owner decision — the recordless DM path is
  a Driver Manager behavior, not a host defect, and no host change is made.
  The driver's own `01004` stays pinned by the ABI tier, and the DM tier keeps
  accepting `01004` or no record with a `NOTE`.
