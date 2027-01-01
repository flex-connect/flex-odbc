---
id: WFL053-primary-checkout-guard-gaps
kind: grooming
state: resolved
status_text: resolved (2026-12-31, PR #1191)
title: the primary-checkout guard covers only Edit/Write and fails open
date: 2026-12-27
track: workflow
priority: medium
effort: L
rationale: the primary-checkout guard covers only Edit/Write and fails open
evidence: Defect: `.claude/settings.json:72` matcher `Edit|Write|MultiEdit|NotebookEdit`; `.claude/hooks/block-primary-checkout-edits.mjs` exits 0 on bad input, missing git, or no repo (lines 49, 54, 71, 114); `PowerShell(cargo fmt:*)` is allowed with no worktree check.
action: a `PreToolUse` hook on `Bash|PowerShell` that blocks write patterns in the primary checkout (`cargo fmt` without `--check`; `Set-Content|Out-File|Add-Content|New-Item|Remove-Item|Move-Item|Copy-Item`; `git (checkout|restore|stash|commit|add|switch)`; `>` redirection); both hooks fail closed (exit 2); a `SessionStart` hook checks `node` and `git`.
source: docs/workflow/agreed-findings.md
plan: PT-06, PT-21
updated: 2026-12-31
---

- Defect: `.claude/settings.json:72` matcher `Edit|Write|MultiEdit|NotebookEdit`;
  `.claude/hooks/block-primary-checkout-edits.mjs` exits 0 on bad input,
  missing git, or no repo (lines 49, 54, 71, 114); `PowerShell(cargo fmt:*)`
  is allowed with no worktree check.
- Fix shape: a `PreToolUse` hook on `Bash|PowerShell` that blocks write
  patterns in the primary checkout (`cargo fmt` without `--check`;
  `Set-Content|Out-File|Add-Content|New-Item|Remove-Item|Move-Item|Copy-Item`;
  `git (checkout|restore|stash|commit|add|switch)`; `>` redirection); both
  hooks fail closed (exit 2); a `SessionStart` hook checks `node` and `git`.
- Disposition: accepted (medium), operator-applied draft under
  `docs/agent-changes/` (a lane cannot write `.claude/`).
- Grok 2026-12-24: M5 (matched; still open — `settings-guardrails.md` open,
  hook still fails open).
- Resolved (2026-12-31, PR #1191, `ca2a4bb1`): `.claude/settings.json` adds a
  `PreToolUse` hook on `Bash|PowerShell` (`block-primary-checkout-shell-writes.mjs`)
  that blocks write patterns in the primary checkout and `git push` to `main`;
  both primary-checkout hooks fail closed (exit 2) on bad input, missing git,
  or no repository; a `SessionStart` hook (`check-toolchain.mjs`) checks `node`
  and `git`. Draft `docs/agent-changes/settings-guardrails.md` marked applied.
