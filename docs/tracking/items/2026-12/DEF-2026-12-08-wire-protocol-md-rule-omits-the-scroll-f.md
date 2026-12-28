---
id: DEF-2026-12-08-wire-protocol-md-rule-omits-the-scroll-f
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `wire-protocol.md` rule omits the scroll fields
date: 2026-12-08
track: docs
order: 201
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while landing `9-scroll-cursor-wire` (Phase 9)
- Observed: `.claude/rules/wire-protocol.md` lists the version-1 envelope and
  request fields but not the additive `static_cursor`/`row_limit`,
  `FetchRequest.start_row`, `Page.first_row`/`row_count`, or the hello
  `supports_static_cursor` bit.
- Expected: ADR 0010 decision 3 and the current `proto/*.proto` schema.
- Needed: update the path-scoped rule; the queue process is not permitted to
  write under `.claude/`, so a harness-permitted session must do it.
