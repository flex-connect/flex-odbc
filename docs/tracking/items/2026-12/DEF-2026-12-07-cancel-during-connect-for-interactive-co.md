---
id: DEF-2026-12-07-cancel-during-connect-for-interactive-co
kind: def
state: resolved
status_text: resolved (2026-12-10, task `8-auth-cancel-connect`)
title: Cancel-during-connect for interactive consent
date: 2026-12-07
track: security
order: 244
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while writing ADR 0009
- Observed: the consent wait is bounded by `OAuth2InteractiveTimeoutMs`; there
  is no `SQLCancelHandle(SQL_HANDLE_DBC, ...)` path to abort it. `SQLCancel`
  takes a statement handle, and connect has no statement. The reference permits
  the another-thread connection-handle cancel without asynchronous execution.
- Expected: ADR 0009 decisions 7 and 11 and
  `docs/test-specs/phase-8/cancel-connect.md` freeze the contract: a winning
  cancel returns the original connect `SQL_ERROR`/`HY008`, the cancel is an
  advisory `SQL_SUCCESS` with no diagnostic, the host-side consent wait needs
  no sidecar frame, and a cancelled connect leaves the DBC allocated and
  disconnected.
- Needed: the lane-1 follow-up `8-auth-cancel-connect` implements it without
  editing docs. Close this entry when that task lands.
- Resolved (2026-12-10, task `8-auth-cancel-connect`): the another-thread
  `SQLCancelHandle(SQL_HANDLE_DBC, ...)` path wakes the host-side consent and
  token-acquisition wait, the original connect returns `HY008`, the cancel is
  an advisory `SQL_SUCCESS` with no diagnostic, and the DBC stays allocated
  and disconnected. The sidecar round-trip window keeps the ADR 0002
  `supports_cancel` rule, and `NOPROMPT`/`SQLConnect` are unchanged.
