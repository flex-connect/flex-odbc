---
id: WIR012-wire-capabilities-rule-drift
kind: grooming
state: resolved
status_text: resolved (2026-12-30, duplicate of V8)
title: wire-capabilities rule drift
date: 2026-12-27
track: wire
priority: low
effort: S
rationale: `.claude/rules/wire-capabilities.md:74-76` says `PWD`/`ApiKey`/`AccessToken` drop "when `ConnectRequest.auth` is present"; `echo.rs:39-50` drops all seven unconditionally after #991
evidence: `.claude/rules/wire-capabilities.md:74-76`, `sdk/src/odbc/auth/echo.rs:30-50`, #991 (`98972442`)
action: update the rule text to say all seven keys are dropped unconditionally (operator-applied; the lane cannot write `.claude/`)
source: docs/deferred/backlog-audit.md
updated: 2026-12-30
---

- Evidence: `.claude/rules/wire-capabilities.md:74-76` says
  `wire_connection_string` drops `PWD`, `ApiKey`, and `AccessToken` "when
  `ConnectRequest.auth` is present"; `sdk/src/odbc/auth/echo.rs:30-50` drops
  all seven unconditionally after #991 (`98972442`). The rule text predates the
  structured-auth-mandatory change.
- Smallest action: update the rule text to say all seven keys are dropped
  unconditionally (operator-applied; the lane cannot write `.claude/`). Not queued as of 2026-12-28 (the 2026-12-27 queue consolidation dropped the task id).
- Resolved (2026-12-30, duplicate): the same `wire-capabilities.md` redaction
  drift is tracked as `V8` (open), which also covers the `auth_config` gate.
  No separate work.
