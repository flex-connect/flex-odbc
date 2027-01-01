---
id: WFL014-pr-followup-denied-tools-gaps
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W12, PR #1122)
title: `Get-PrFollowUpDeniedTools` misses `MultiEdit`/`NotebookEdit` and `git worktree`
date: 2026-12-27
track: workflow
priority: medium
effort: M
rationale: `Get-PrFollowUpDeniedTools` misses `MultiEdit`/`NotebookEdit` and `git worktree`
evidence: `scripts/queue-runner/briefs.ps1`
action: add `'MultiEdit', 'NotebookEdit'` and `'Bash(git worktree:*)', 'PowerShell(git worktree:*)'` to `Get-PrFollowUpDeniedTools`.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/ai-assisted-development.md:340` (task-pr-watcher read-only);
  `scripts/queue-runner/briefs.ps1:501` ("Do not edit, commit, push, merge,
  comment, or mutate the queue"); `scripts/queue-runner/briefs.ps1:538-552`
  denies `Write`, `Edit` but not `MultiEdit`, `NotebookEdit`, or `git worktree`;
  applied at `scripts/queue-runner/delivery.ps1:1681-1682`.
- Problem: the follow-up architect can still edit files via
  `MultiEdit`/`NotebookEdit` and create/remove worktrees, contrary to the
  brief's "Do not edit".
- Smallest fix: add `'MultiEdit', 'NotebookEdit'` and
  `'Bash(git worktree:*)', 'PowerShell(git worktree:*)'` to
  `Get-PrFollowUpDeniedTools`.
- Scope: one PR in `scripts/queue-runner/briefs.ps1` plus a self-test.
- Status: open (new, W14).
- Task: W12
- PR: #1122
- Resolved (2026-12-30, task W12): `Get-PrFollowUpDeniedTools` now denies
  `MultiEdit`, `NotebookEdit`, `Bash(git worktree:*)`, and
  `PowerShell(git worktree:*)`; self-test assertions in `pr-followup-parsing`
  in `scripts/queue-runner/selftest.ps1`.
