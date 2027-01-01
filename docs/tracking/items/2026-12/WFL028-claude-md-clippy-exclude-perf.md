---
id: WFL028-claude-md-clippy-exclude-perf
kind: issue
state: resolved
status_text: resolved (2026-12-30, already fixed in 13abf54b / #1097)
title: `CLAUDE.md` clippy command omits `--exclude flex-odbc-perf`
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: `CLAUDE.md` clippy command omits `--exclude flex-odbc-perf`
evidence: `CLAUDE.md`, `scripts/gate.ps1`
action: add `--exclude flex-odbc-perf` to `CLAUDE.md:36` (or state that the gate excludes it).
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-30
---

- Evidence: `CLAUDE.md:35-36` says the gate runs
  `cargo clippy --workspace --all-targets -- -D warnings`;
  `scripts/gate.ps1:232` runs
  `cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings`
  (ADR 0016 decision 6).
- Problem: the documented command differs from the gate; an agent running the
  documented command lints the perf crate the gate excludes.
- Smallest fix: add `--exclude flex-odbc-perf` to `CLAUDE.md:36` (or state
  that the gate excludes it).
- Scope: one docs-only PR.
- Status: open (from the Grok review reconciliation, Grok 2026-12-24 m5;
  re-verified at HEAD `6561b2ee`).
- Resolved (2026-12-30, already fixed): #1097 (`13abf54b`) changed
  `scripts/gate.ps1:1219` to `cargo clippy --workspace --all-targets -- -D warnings`
  (no `--exclude flex-odbc-perf`), matching `CLAUDE.md:38,188` and
  `CONTRIBUTING.md:52`; ADR 0016 §1 now says the gate and CI clippy include
  `flex-odbc-perf`. The documented command and the gate agree.
