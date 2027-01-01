---
id: WFL056-readonly-roles-write-shells
kind: grooming
state: resolved
status_text: resolved (2026-12-31, PR #1191)
title: "read-only" roles have write-capable shells
date: 2026-12-27
track: workflow
priority: medium
effort: L
rationale: "read-only" roles have write-capable shells
evidence: Defect: `.claude/agents/task-reviewer.md:4` tools `Bash, PowerShell, Read, Glob, Grep, WebFetch`; `.claude/agents/task-pr-watcher.md:4` `Bash, PowerShell, Read, Grep`; `docs/ai-assisted-development.md` §4.1 says both "May write: Nothing (read-only)".
action: take the shell away from `task-pr-watcher` (use `scripts/pr-state.ps1` from WFL055-no-fast-feedback-turn-budgets) or add a `PreToolUse` hook keyed on agent type; for `task-reviewer`, a hook denying `git (add|commit|checkout|restore|stash)` and file-writing cmdlets; the runner verifies the branch tip and `git status --porcelain` are unchanged after the reviewer returns.
source: docs/workflow/agreed-findings.md
plan: PT-06, PT-21
updated: 2026-12-31
---

- Defect: `.claude/agents/task-reviewer.md:4` tools `Bash, PowerShell, Read,
  Glob, Grep, WebFetch`; `.claude/agents/task-pr-watcher.md:4` `Bash,
  PowerShell, Read, Grep`; `docs/ai-assisted-development.md` §4.1 says both
  "May write: Nothing (read-only)".
- Fix shape: take the shell away from `task-pr-watcher` (use
  `scripts/pr-state.ps1` from WFL055-no-fast-feedback-turn-budgets) or add a `PreToolUse` hook keyed on agent
  type; for `task-reviewer`, a hook denying `git (add|commit|checkout|restore|stash)`
  and file-writing cmdlets; the runner verifies the branch tip and
  `git status --porcelain` are unchanged after the reviewer returns.
- Disposition: accepted (medium): the runner half is
  `11-reviewer-tree-verification` (the checkpoint command captures the tip);
  the hooks are an operator-applied draft.
- Grok 2026-12-24: M7 (matched; still open — `task-reviewer.md:4` and
  `task-pr-watcher.md:4` retain Bash/PowerShell; watcher now uses
  `pr-state.ps1`).
- Resolved (2026-12-31, PR #1191, `ca2a4bb1`): `task-pr-watcher` has
  `tools: Read, Grep` and no shell (the architect runs `scripts/pr-state.ps1`
  and passes the JSON); `block-reviewer-writes.mjs` denies `Edit`/`Write`/
  `MultiEdit`/`NotebookEdit`, shell writes, `git push`, and mutating `gh pr`
  commands for `task-reviewer`; `task-reviewer.md` states the hook; the runner
  half (reviewer-start tip and status, reviewer-tree guard) is in
  `scripts/queue-control.ps1` and `scripts/queue-monitor.ps1`. Draft
  `docs/agent-changes/reviewer-readonly-hooks.md` marked applied.
