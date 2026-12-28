---
id: DEF-2026-12-16-claude-rules-wire-protocol-md-omits-the
kind: def
state: resolved
status_text: resolved (2026-12-20, docs/rules-sweep)
title: `.claude/rules/wire-protocol.md` omits the phase-10 additive wire surface
date: 2026-12-16
track: docs
order: 71
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: tester, while phase-10 wire evolution.
- Observed: the path-scoped wire rule still describes the version-1 envelope
  without `max_bytes` on the page-carrying requests, without
  `DecimalValue.unscaled_be` / `HelloResponse.supports_wide_decimal`, without
  `Diagnostic`/multi-record diagnostics, without the protocol default and
  maximum for `max_rows = 0`, and without the non-fatal oversized-reply rule.
- Expected: the spec `docs/test-specs/phase-10/wire-evolution.md` and the
  updated `docs/sidecar-guide.md` define them; the rule file is the normative
  summary and must agree.
- Needed: an operator with write access to `.claude/` applies the update; the
  lane cannot write `.claude/` (sensitive-path guard). The exact wording is in
  the spec's "Wire contract" sections.
- Resolved: the wire rule now covers `max_rows`/`max_bytes` on every
  page-carrying request, the protocol default and maximum for `max_rows = 0`,
  `DecimalValue.unscaled_be` and `HelloResponse.supports_wide_decimal`,
  multi-record `Diagnostic` lists, and the non-fatal oversized-reply rule.
