---
id: DEF-2026-12-12-claude-agents-architecture-evaluator-md
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: `.claude/agents/architecture-evaluator.md` names the pre-rename setup path
date: 2026-12-12
track: docs
order: 121
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `7-architecture-audit-round`
- Observed: the definition's OS-code rule cites `sdk/src/setup/dialog.rs`, but
  the module is `sdk/src/setup_engine/dialog.rs` after the #398 rename.
- Expected: the setup-surface exception names `sdk/src/setup_engine/dialog.rs`,
  `setup/src/confirm.rs`, and `setup/src/installer.rs` (ADR 0005 decision 13).
- Needed: an interactive session outside the queue applies the exact
  before/after proposal at
  `docs/agent-changes/architecture-evaluator-setup-path.md` to
  `.claude/agents/architecture-evaluator.md`; the path-scoped rule files are
  correct.
- Resolved (2026-12-24, interactive apply): the Layering bullet now names
  `sdk/src/setup_engine/dialog.rs` (with `setup/src/confirm.rs` and
  `setup/src/installer.rs`; ADR 0005 decision 13).
