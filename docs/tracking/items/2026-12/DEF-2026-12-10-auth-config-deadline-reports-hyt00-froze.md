---
id: DEF-2026-12-10-auth-config-deadline-reports-hyt00-froze
kind: def
state: resolved
status_text: resolved (deviation)
title: Auth-config deadline reports `HYT00`, frozen spec says `08001`
date: 2026-12-10
track: security
order: 164
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: task-reviewer on lane-1 task `8-auth-bare-value-impl`, folded in
  by task `8-auth-docs-reconcile`
- Observed: the mock's `auth-config-hang` mode drives the auth-config exchange
  past `SQL_ATTR_LOGIN_TIMEOUT`. `test-harness/tests/auth_wire.rs::auth_config_expiry_is_hyt00`
  asserts `SQL_ERROR`/`HYT00`; `docs/test-specs/phase-8/auth-wire.md` names
  `auth_config_transport_failure_is_08001`, and ADR 0009 decision 8 lists an
  auth-config exchange transport failure as `08001`.
- Expected: a deadline is a timeout, so the reference's timeout state (`HYT00`
  for the login-timeout source; `HYT01` is the connection-timeout source) wins
  over the frozen spec's generic transport-failure wording. A genuine
  transport failure before/after the deadline remains `08001`.
- Needed: correct the frozen spec's case name and expected state, and the ADR
  decision-8 row, when next touched; no code change. The behavior is
  reference-aligned.
- Resolved (2026-12-11, task `8-auth-deadline-sqlstate`): the phase-8 spec now
  names `auth_config_expiry_is_hyt00` and
  `auth_config_expiry_reports_hyt00_via_diag_rec` with `HYT00`, and ADR 0009
  decision 8 lists login-timeout expiry as `HYT00` alongside the genuine
  transport failure's `08001`. No code change.
