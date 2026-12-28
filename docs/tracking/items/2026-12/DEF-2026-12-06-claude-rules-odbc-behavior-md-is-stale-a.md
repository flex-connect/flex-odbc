---
id: DEF-2026-12-06-claude-rules-odbc-behavior-md-is-stale-a
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/rules/odbc-behavior.md` is stale after the config-failure change
date: 2026-12-06
track: tooling
order: 289
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while implementing `6-config-bad-driver-diagnostic`
- Observed: the connection bullet still says `SQLAllocEnv` fails when the
  configuration fails, with details on stderr because there is no handle yet. A
  discovery failure now returns a host-only ENV and surfaces `IM002`/`IM001` on
  the DBC at connect; only spawn/handshake failures keep the stderr path.
- Expected: the rule files track the landed behavior (architect-owned writes
  under `.claude/` are guarded in this harness).
- Needed: update the connection bullet when `.claude/` writes are permitted.
