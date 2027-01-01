---
id: WFL025-second-family-risky-path-gaps
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W11, PR #1126)
title: risky-path list for the second-family trigger misses security paths
date: 2026-12-27
track: workflow
priority: medium
effort: L
rationale: risky-path list for the second-family trigger misses security paths
evidence: `docs/ai-assisted-development.md`, `docs/agent-changes/second-family-reviewer.md`
action: add the missing prefixes to both lists and move the check into a script the runner or architect calls.
source: docs/workflow/agreed-findings.md
plan: PT-06, PT-21
updated: 2026-12-31
---

- Evidence: `docs/ai-assisted-development.md:190-205` (table) and `:215-226`
  (prefix list); `docs/agent-changes/second-family-reviewer.md:194-240`
  repeats the same list. Missing prefixes include `sdk/src/oauth/`,
  `sdk/src/secret.rs`, `sdk/src/session.rs`, `sdk/src/connstr.rs`,
  `sdk/src/odbc/descriptor/`, `sdk/src/odbc/sql_normalize/`,
  `sdk/src/odbc/parameters.rs`, `setup/`, `sdk/abi-tests/`,
  `scripts/check-fixture-freeze.ps1`, and `scripts/check-secrets.ps1`. The
  trigger is a PowerShell snippet the architect runs by hand (`:211-233`); no
  script owns it.
- Problem: a diff touching those security-sensitive paths is classified
  non-risky and does not spawn `second-family-reviewer`; Pass 6 found a High
  issue in `sdk/src/oauth/device.rs`.
- Smallest fix: add the missing prefixes to both lists and move the check into
  a script the runner or architect calls.
- Scope: one PR in `docs/ai-assisted-development.md` and
  `docs/agent-changes/second-family-reviewer.md` (operator-applied for
  `.claude/`), plus a script if chosen.
- Status: open (from the Grok review reconciliation, Grok 2026-12-24 M9;
  re-verified at HEAD `6561b2ee`).
- Task: W11
- PR: #1126
- Resolved (2026-12-30, task W11): the missing security prefixes are in both
  risky-path lists (`docs/ai-assisted-development.md` §3.1 and
  `docs/agent-changes/second-family-reviewer.md` §4), and
  `scripts/check-risky-diff.ps1` owns the trigger with `-SelfTest` registered
  in `scripts/gate.ps1` and CI.
