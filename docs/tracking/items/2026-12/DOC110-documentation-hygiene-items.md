---
id: DOC110-documentation-hygiene-items
kind: grooming
state: resolved
status_text: resolved (2026-12-30, already fixed)
title: documentation and hygiene items
date: 2026-12-27
track: docs
priority: low
effort: L
rationale: documentation and hygiene items
evidence: `AGENTS.md` pointer, `CONTRIBUTING.md` gate alignment, `.gitattributes`, and MSRV pin → `11-low-docs-hygiene`.
action: apply the docs/hygiene drafts (AGENTS.md pointer, CONTRIBUTING.md gate alignment, .gitattributes, MSRV pin); deny.toml [bans] is S5; pre-commit folded into WFL055-no-fast-feedback-turn-budgets
source: docs/workflow/agreed-findings.md
plan: PT-21
updated: 2026-12-30
---

- `AGENTS.md` pointer, `CONTRIBUTING.md` gate alignment, `.gitattributes`,
  and MSRV pin → `11-low-docs-hygiene`.
- Correction: `.gitattributes` is scoped to `*.ps1 text eol=lf` only
  (renormalizes the 5 CRLF `.ps1` files, all lane-writable); the tree has 343
  CRLF files including 18 under `.claude/`, so full-repo normalization is
  recorded in `docs/deferred.md` as an operator item. MSRV is set to
  `rust-version = "1.100.1"` (the pinned toolchain).
- `deny.toml` `[bans]` is already tracked as security ledger S5.
- The pre-commit hook is low value; folded into WFL055-no-fast-feedback-turn-budgets (PostToolUse rustfmt).
- Grok 2026-12-24: m8 and m9 (matched; `deny.toml` `[bans]` still S5;
  pre-commit still folded into WFL055-no-fast-feedback-turn-budgets).
- Resolved (2026-12-30, already fixed): all four items landed — `AGENTS.md`
  points to `CLAUDE.md`; `CONTRIBUTING.md:52` matches the gate's clippy command
  after #1097 (`13abf54b`); `.gitattributes` was extended repo-wide in #801
  (`149ae8f5`); `Cargo.toml:22` pins `rust-version = "1.100.1"`. `deny.toml`
  `[bans]` stays tracked as S5; the pre-commit hook stays folded into WFL055-no-fast-feedback-turn-budgets.
  No residual.
