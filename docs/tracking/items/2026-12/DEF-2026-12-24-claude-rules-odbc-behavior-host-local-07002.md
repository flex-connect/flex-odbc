---
id: DEF-2026-12-24-claude-rules-odbc-behavior-host-local-07002
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: `.claude/rules/odbc-behavior.md` and `wire-protocol.md` do not state the host-local `07002` rule
date: 2026-12-24
track: docs
order: 8
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while closing `sqlprepare-deferred-closeout`.
- Observed: the host now enforces the reference's fewer-bound-than-markers
  `07002` locally before any round trip on `SQLExecDirect`/`SQLExecDirectW`
  and `SQLExecute` (including the parameter-array path), but
  `.claude/rules/odbc-behavior.md` does not state the rule in the
  `SQLExecDirect`/`SQLExecute` bullets, and `.claude/rules/wire-protocol.md`
  still says only that a sidecar that counts markers may reject a count
  mismatch with `07002`.
- Expected: the behavior and wire rules describe the host pre-check (marker
  scan with the connection's `ScanRules`; every distinct APD parameter number
  counts, including data-at-execution and output-only bindings; no request on
  the mismatch; sidecar retains ordering/greater-than/per-parameter-number
  checks).
- Needed: an operator edit to `.claude/rules/odbc-behavior.md` and
  `.claude/rules/wire-protocol.md`; the lane cannot write `.claude/`. Draft:
  `docs/agent-changes/host-local-07002-rule.md`.
- Resolved (2026-12-24, interactive apply): the `SQLExecDirect` and
  `SQLExecute` bullets in `.claude/rules/odbc-behavior.md` and the parameter
  sentence in `.claude/rules/wire-protocol.md` now state the host-local
  fewer-bound-than-markers `07002` pre-check and the sidecar-owned remaining
  checks.
