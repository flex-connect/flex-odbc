---
id: WFL034-delivery-guard-catchup-merges
kind: issue
state: resolved
status_text: resolved (2026-12-29, PR #1072)
title: runner delivery guard and conflict repair fail on catch-up merges, behind branches, and denied git merge
date: 2026-12-29
track: workflow
priority: high
effort: M
rationale: the runner's catch-up merge of origin/main fails Test-ReviewerTreeUnchanged, conflict repair tells the coder to run a denied git merge, and a branch behind origin/<branch> becomes diverged after the merge.
evidence: `scripts/queue-runner/delivery.ps1`, `scripts/queue-runner/briefs.ps1`, `scripts/gate.ps1`, `scripts/queue-runner/triage.ps1`, `docs/agent-changes/g3-3-remaining-delivery-guard.md`
action: accept the runner's catch-up merge in the reviewer-tree guard, start the merge in the runner and leave MERGE_HEAD for conflict repair, fast-forward a behind branch before the catch-up merge, restore the lane tip on repair failure, and complete the deny lists and Rust-read docs lists.
source: operator note (2026-12-29)
updated: 2026-12-29
---

- PR: #1072
- Evidence: `docs/agent-changes/g3-3-remaining-delivery-guard.md` lists the ten
  remaining delivery-guard bugs; `scripts/queue-runner/delivery.ps1`
  `Test-ReviewerTreeUnchanged`, `Merge-OriginMainIntoBranch`,
  `Invoke-ArchitectConflictRepair`, and `Get-CombinedReplayFixRefusal` carry
  the fixes.
- Problem: a branch behind `origin/main` dies with `reviewer-tree-violation`
  after the runner's catch-up merge; conflict repair asks the coder to run
  `git merge`, which `.claude/settings.json` denies; a behind branch becomes
  `diverged` after the merge; a failed repair push leaves the merge in place;
  `FLEX_ODBC_QUEUE_TASK` breaks `gate.ps1 -SelfTest`; a missing `origin/main`
  looks like success; the Rust-read docs list and deny lists are incomplete;
  `Get-CombinedReplayFixRefusal` accepts any two-parent merge.
- Scope: `scripts/queue-runner/delivery.ps1`, `scripts/queue-runner/briefs.ps1`,
  `scripts/queue-runner/selftest.ps1`, `scripts/gate.ps1`,
  `scripts/queue-runner/triage.ps1`, `.claude/agents/task-coder.md`, and
  `docs/queue-lanes.md`.
- Resolved (2026-12-29, PR #1072): the runner accepts its catch-up merge in
  the reviewer-tree guard, starts the merge and leaves `MERGE_HEAD` for
  conflict repair, fast-forwards a behind branch before the catch-up merge,
  restores the lane tip on repair failure, and completes the deny lists and
  Rust-read docs lists.
