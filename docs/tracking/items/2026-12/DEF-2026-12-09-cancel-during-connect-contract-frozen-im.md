---
id: DEF-2026-12-09-cancel-during-connect-contract-frozen-im
kind: def
state: resolved
status_text: resolved (2026-12-10, task `8-auth-cancel-connect`)
title: Cancel-during-connect contract frozen; implementation landed
date: 2026-12-09
track: security
order: 190
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, task `8-auth-cancel-connect-contract`
- Observed: ADR 0009 decision 11 and
  `docs/test-specs/phase-8/cancel-connect.md` freeze
  `SQLCancelHandle(SQL_HANDLE_DBC, ...)` during `SQLConnect`/`SQLDriverConnect`:
  the another-thread reference path, `HY008` on the original call, the advisory
  race (a connect that finishes first keeps its result), the host-local
  consent/token-acquisition window, the `HYC00` capability rule for an
  in-flight sidecar round trip, `NOPROMPT`/`SQLConnect` behavior, sidecar
  connection fate, and thread safety. The host exports `SQLCancelHandle` and
  has the statement and connection-target paths (ADR 0002); the connect's
  host-side consent wait is not yet wakeable.
- Expected: the contract is normative; the lane-1 follow-up
  `8-auth-cancel-connect` implements it without editing docs. No proto
  message, export, or `PROTOCOL_VERSION` change.
- Needed: close this entry when that task lands; no further design work.
- Resolved (2026-12-10, task `8-auth-cancel-connect`): implemented as frozen;
  the SDK-conformance cases and the unit tests cover the winning cancel, the
  advisory race, the sidecar round-trip window, and the no-prompt families.
