---
id: WFL027-contributing-lane-worktree-advice
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W27, PR #1140)
title: `CONTRIBUTING.md` tells contributors to use `.worktrees/lane<N>`
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: `CONTRIBUTING.md` tells contributors to use `.worktrees/lane<N>`
evidence: `CONTRIBUTING.md`
action: change `CONTRIBUTING.md:26-29` to a contributor-owned worktree name (for example `.worktrees/<slug>`) and note that `lane1`/`lane2` belong to the runner.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `CONTRIBUTING.md:26-29` says work in `.worktrees/lane<N>` and shows
  `git worktree add .worktrees/lane1 ...`; `CLAUDE.md:140-141` says
  `.worktrees/lane1` and `.worktrees/lane2` belong to the runner.
- Problem: contributors following `CONTRIBUTING.md` collide with the runner's
  lane worktrees.
- Smallest fix: change `CONTRIBUTING.md:26-29` to a contributor-owned worktree
  name (for example `.worktrees/<slug>`) and note that `lane1`/`lane2` belong
  to the runner.
- Scope: one docs-only PR.
- Status: open (from the Grok review reconciliation, Grok 2026-12-24 m4;
  re-verified at HEAD `6561b2ee`).
- PR: #1140
- Resolved (2026-12-30, task W27): `CONTRIBUTING.md` now tells contributors to
  use a contributor-owned worktree under `.worktrees/<slug>` and notes that
  `.worktrees/lane1` and `.worktrees/lane2` belong to the runner.
