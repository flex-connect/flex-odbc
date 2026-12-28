---
id: DEF-2026-12-22-sql-driver-connect-pwd-without-uid-non-prompt
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-browse-connect)
title: `SQLDriverConnect` COMPLETE/COMPLETE_REQUIRED does not prompt to collect a missing `UID` when `PWD` is supplied
date: 2026-12-22
track: odbc
order: 23
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLDriverConnect
- Found by: architect, while `driver-connect-complete-credential-prompt` (ADR 0039).
- Observed: the reference's `SQLDriverConnect` Driver Guidelines say that
  under `SQL_DRIVER_COMPLETE`/`SQL_DRIVER_COMPLETE_REQUIRED`, when information
  is missing or incorrect the driver takes the same actions as
  `SQL_DRIVER_PROMPT`. The existing ADR 0009 inference treats a connection
  string with `PWD` supplied and no `UID` as an inference error (`IM001`);
  ADR 0039 decision 1 keeps an inference error (removed credential key,
  contradictory selector, or `PWD` without `UID`) as a non-prompt trigger so
  the connect path reports its existing error. Attempting to prompt for a
  missing `UID` is out of scope for `driver-connect-complete-credential-prompt`
  and no `28000` retry occurs because no connect attempt is made.
- Expected: today `SQLDriverConnect` with `PWD` supplied and no `UID` in
  COMPLETE/COMPLETE_REQUIRED returns the existing `SQL_ERROR`/`IM001` without
  opening a prompt; this is a documented reference deviation. The missing-`UID`
  and inference-error paths remain non-prompting.
- Needed: optional follow-up; define how the dialog collects a missing user
  ID (or a schema user property) for `PWD`-without-`UID` without changing the
  ADR 0009 inference-error contract, or accept the existing `IM001` as final.
- Resolved (2026-12-23, task `sql-browse-connect`): COMPLETE and
  COMPLETE_REQUIRED now prompt for `PWD` present without `UID` when a schema is
  configured, prefill the supplied password masked, set `editable_keys` to
  `[schema_user_key, "PWD"]`, and return the existing `IM001` without a
  second prompt when the user leaves the user property blank. Other inference
  errors (removed keys, sidecar-owned OAuth2 keys, contradictory/invalid
  integrated selectors, certificate grammar errors, integrated+certificate
  conflicts) stay non-prompt `IM001`; NOPROMPT stays `IM001`; PROMPT and the
  `28000` retry are unchanged. See
  `docs/test-specs/phase-6/sql-driver-connect-prompt-modes.md`.
