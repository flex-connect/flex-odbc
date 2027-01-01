---
id: WFL055-no-fast-feedback-turn-budgets
kind: grooming
state: resolved
status_text: resolved (2026-12-31, PR #1191)
title: no fast in-loop feedback and no turn budgets
date: 2026-12-27
track: workflow
priority: medium
effort: L
rationale: no fast in-loop feedback and no turn budgets
evidence: Defect: `.claude/settings.json` has only `PreToolUse` hooks; no agent file sets `maxTurns` or `effort`; `.claude/agents/task-pr-watcher.md` polls `gh` every 15–30 s for up to 5 minutes inside model turns.
action: a `PostToolUse` hook (matcher `Edit|Write|MultiEdit`) running `rustfmt --edition 2024 <file>` on edited `.rs` files; a `Stop` hook running `cargo check -q -p <crate>` for changed crates; `maxTurns` on every agent; `scripts/pr-state.ps1` using `gh pr checks --watch` and printing the same JSON.
source: docs/workflow/agreed-findings.md
plan: PT-06, PT-21
updated: 2026-12-31
---

- Defect: `.claude/settings.json` has only `PreToolUse` hooks; no agent file
  sets `maxTurns` or `effort`; `.claude/agents/task-pr-watcher.md` polls `gh`
  every 15–30 s for up to 5 minutes inside model turns.
- Fix shape: a `PostToolUse` hook (matcher `Edit|Write|MultiEdit`) running
  `rustfmt --edition 2024 <file>` on edited `.rs` files; a `Stop` hook running
  `cargo check -q -p <crate>` for changed crates; `maxTurns` on every agent;
  `scripts/pr-state.ps1` using `gh pr checks --watch` and printing the same
  JSON.
- Disposition: accepted (medium): `scripts/pr-state.ps1` and docs in
  `11-agent-loop-bounds`; hooks and `maxTurns` operator-applied draft under
  `docs/agent-changes/`.
- Grok 2026-12-24: M12 and m9 (matched; watcher polling fixed via
  `pr-state.ps1`; hooks/maxTurns still open; pre-commit folded here).
- Merged from `WFL103-token-opt-soft-maxturns` (2026-12-30): the soft
  `maxTurns` cap on `task-coder`/`task-tester` is the same work as "maxTurns on
  every agent"; `docs/agent-changes/settings-guardrails.md` §8 already drafts
  `maxTurns` for every agent. Verify the installed CLI supports the `maxTurns`
  frontmatter key first, then trial and measure turns/task and rework, or drop.
- Resolved (2026-12-31, PR #1191, `ca2a4bb1`): `rustfmt-edited-file.mjs` runs
  on `PostToolUse` `Edit|Write|MultiEdit`; `cargo-check-changed-crates.mjs`
  runs on `Stop`; every `.claude/agents/*.md` file carries `maxTurns` (35 of
  35); `scripts/pr-state.ps1` landed earlier. Draft
  `docs/agent-changes/settings-guardrails.md` marked applied.
