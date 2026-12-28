---
id: DEF-2026-12-21-sql-normalization-seam-wire-rule
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: `.claude/rules/wire-protocol.md` SQL-text bullet still says normalization is unconditional with no capability negotiation
date: 2026-12-21
track: docs
order: 33
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: coder, while `sql-normalization-seam`.
- Observed: the SQL-text bullet in `.claude/rules/wire-protocol.md` says
  normalization is unconditional ("There is no capability negotiation;
  `HelloResponse` field 12 (the former `supports_normalized_sql`) is
  reserved") and does not mention `HelloResponse.supports_raw_sql = 17`, the
  `SqlDialect` profiles (`tsql` default; `postgres`/`ansi` stage-1
  pass-through), the `SqlDialect` driver key and connection-string/DSN
  override, or the profile-aware `SQLNumParams` rule; the host now implements
  ADR 0022 stage 1.
- Expected: ADR 0022 §4-§5 and `docs/test-specs/phase-11/sql-normalization-seam.md`
  (field 17 `supports_raw_sql`, default normalized, raw opt-out keeps encoding
  validation, `SqlDialect` profiles/key/override, profile-aware `SQLNumParams`).
- Needed: an operator edit to `.claude/rules/wire-protocol.md`; the lane cannot
  write `.claude/`. Draft:
  `docs/agent-changes/sql-normalization-seam-wire-rule.md`.
- Resolved (2026-12-24, interactive apply): the SQL-text bullet now states the
  ADR 0022 stage-1 contract (`SqlDialect` profiles, `HelloResponse.supports_raw_sql
  = 17` opt-out, field 12 reserved, `SQLNativeSql` both modes, `SqlDialect`
  driver key and override, profile-aware `SQLNumParams`, non-T-SQL `[`
  handling).
