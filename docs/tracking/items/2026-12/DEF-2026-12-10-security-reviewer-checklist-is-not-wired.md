---
id: DEF-2026-12-10-security-reviewer-checklist-is-not-wired
kind: def
state: resolved
status_text: resolved (2026-12-11, main session)
title: Security reviewer checklist is not wired into the reviewer agent
date: 2026-12-10
track: tooling
order: 168
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: task-coder, while implementing `7-security-scanning-ci` (Phase 7)
- Observed: `docs/security-review.md` records the reviewer checklist (no
  secrets in logs, SQLSTATE text, or error strings; zeroize token paths; TLS
  verification never disabled; length validation before allocation;
  registry/config values untrusted), but `.claude/agents/task-reviewer.md` does
  not reference it. The queue brief forbids writes under `.claude/`, and the
  harness denies them.
- Proposal: `docs/agent-changes/reviewer-security-checklist.md` holds the exact
  `.claude/agents/task-reviewer.md` bullet and the driver-diff applicability
  map. The `docs/roadmap.md` reviewer brief now requires the five points and
  the `security:` finding line.
- Resolved (2026-12-11, main session): the five-point checklist bullet from
  `docs/agent-changes/reviewer-security-checklist.md` is in
  `.claude/agents/task-reviewer.md`. No driver or wire change.
