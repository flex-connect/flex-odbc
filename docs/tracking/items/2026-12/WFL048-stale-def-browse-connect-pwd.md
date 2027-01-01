---
id: WFL048-stale-def-browse-connect-pwd
kind: grooming
state: wontfix
status_text: resolved (2026-12-30, won't-do: accepted false positive)
title: stale-DEF warning for `SEC046-browse-connect-pwd-residual`
date: 2026-12-27
track: workflow
priority: low
effort: S
rationale: false positive: done task `structured-auth-mandatory` explicitly records the residual; the DEF stays accepted
evidence: `backlog-scan.json:36-44`, `docs/deferred/archive/2026-12.md:148-153`, `tasks.json:61717`
action: accept the warning as a false positive; revisit if a browse wire-change task is queued
source: docs/deferred/backlog-audit.md
updated: 2026-12-30
---

- Evidence: `backlog-scan.json:36-44` warns that done task
  `structured-auth-mandatory` mentions the accepted DEF. The task goal
  (`tasks.json:61717`) says keep `browse_connect` as-is and record the residual;
  `sdk/src/odbc/auth/echo.rs:55-63` still drops only four keys;
  `proto/connection.proto:75-78` has no auth field.
- Smallest action: accept the warning as a false positive; no `- Task:` link
  and no new queue task. Revisit if a browse wire-change task is queued.
- Resolved (2026-12-30, won't-do: accepted false positive): the stale-DEF
  warning is a false positive. Done task `structured-auth-mandatory` mentions
  `SEC046-browse-connect-pwd-residual`; the task explicitly kept
  `browse_connect` as-is and recorded the residual (ADR 0009 decision 9). The
  DEF stays accepted: `browse_wire_connection_string` still drops only four
  keys (`sdk/src/odbc/auth/echo.rs:55-63`) and `BrowseConnectRequest` has no
  auth field (`proto/connection.proto:75-78`). No open `- Task:` link exists
  because no browse wire-change task is queued. Revisit if a browse wire-change
  task is queued.
