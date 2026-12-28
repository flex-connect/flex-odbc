---
id: DEF-2026-12-07-claude-agents-architecture-evaluator-md
kind: def
state: resolved
status_text: resolved (2026-12-09 closeout)
title: `.claude/agents/architecture-evaluator.md` quotes the pre-G9 OS-code rule
date: 2026-12-07
track: docs
order: 236
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: reviewer, while reviewing `6-setup-dialog-placement` (G9)
- Observed: `.claude/agents/architecture-evaluator.md:27` still says
  "CLAUDE.md's \"OS-specific code stays in sdk/src/platform.rs\"". ADR 0005
  decision 13 and `CLAUDE.md` now record the setup-surface exception
  (`sdk/src/setup_engine/dialog.rs`, `setup/src/confirm.rs`, `setup/src/installer.rs`).
  The queue brief forbids writes under `.claude/`, so the agent file could not
  be updated in this PR.
- Expected: update the evaluator's placement rule to match `CLAUDE.md`.
- Reconfirmed (2026-12-09, task `7-code-map-evaluation`): the stale line is
  still present. The audit brief carried the ADR 0005 decision 13 exception so
  the evaluator did not raise a false placement finding; the edit still needs
  an interactive session.
- Needed: an interactive session outside the queue.
