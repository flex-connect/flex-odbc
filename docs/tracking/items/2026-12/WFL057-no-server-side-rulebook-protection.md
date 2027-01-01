---
id: WFL057-no-server-side-rulebook-protection
kind: grooming
state: resolved
status_text: resolved (2026-12-30, task WFL057-no-server-side-rulebook-protection; branch protection operator-applied, PR #1129)
title: no server-side protection for the agent rulebook and CI
date: 2026-12-27
track: workflow
priority: medium
effort: L
rationale: no server-side protection for the agent rulebook and CI
evidence: Defect: no `.github/CODEOWNERS`; PR #745 changed `.claude/agents/*` and merged; the runner refuses lane tasks that touch `.claude/` but interactive sessions are not bound; `ci.yml:87` classes root `*.md`, including `CLAUDE.md`, as docs-only.
action: `.github/CODEOWNERS` covering `.claude/`, `CLAUDE.md`, `.github/workflows/`, `scripts/queue-*.ps1`, `proto/`, `sdk/src/odbc/ffi/`, `deny.toml`, and `Cargo.toml`; require code-owner review on `main`; treat `CLAUDE.md` as tooling in the `changes` job.
source: docs/workflow/agreed-findings.md
plan: PT-06, PT-21
updated: 2026-12-31
---

- Defect: no `.github/CODEOWNERS`; PR #745 changed `.claude/agents/*` and
  merged; the runner refuses lane tasks that touch `.claude/` but interactive
  sessions are not bound; `ci.yml:87` classes root `*.md`, including
  `CLAUDE.md`, as docs-only.
- Fix shape: `.github/CODEOWNERS` covering `.claude/**`, `CLAUDE.md`,
  `.github/workflows/**`, `scripts/queue-*.ps1`, `proto/`,
  `sdk/src/odbc/ffi/`, `deny.toml`, and `Cargo.toml`; require code-owner
  review on `main`; treat `CLAUDE.md` as tooling in the `changes` job.
- Disposition: accepted (medium) → `11-merge-policy-codeowners`.
- Grok 2026-12-24: H1 (matched; CODEOWNERS exists, merge check absent) and m1
  (related; `scripts/queue-runner/` gap added as W26).
- PR: #1129
- Resolved (2026-12-30, task WFL057-no-server-side-rulebook-protection): `.github/CODEOWNERS` covers the listed
  surfaces plus `scripts/queue-runner/` (W26); `scripts/queue-runner/delivery.ps1`
  refuses to auto-merge a PR that touches a CODEOWNERS path and blocks it as an
  operator block for a human merge; `ci.yml` and `gate.ps1` treat `CLAUDE.md`
  as tooling. The external branch-protection requirement (Require review from
  Code Owners on `main`) is operator-applied and recorded in
  `docs/ai-assisted-development.md` §8.
