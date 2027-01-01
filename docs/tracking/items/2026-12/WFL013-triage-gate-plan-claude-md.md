---
id: WFL013-triage-gate-plan-claude-md
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W13, PR #1124)
title: `Get-TriageGatePlan` docs-only mirror omits `CLAUDE.md`
date: 2026-12-27
track: workflow
priority: medium
effort: M
rationale: `Get-TriageGatePlan` docs-only mirror omits `CLAUDE.md`
evidence: `scripts/queue-runner/triage.ps1`
action: add `$path -eq 'CLAUDE.md'` to the non-docs condition at `triage.ps1:560-561`.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/ai-assisted-development.md:673` ("docs 5 minutes, Java sample
  12 minutes, otherwise the full D3 gate with 20"); `scripts/queue-runner/triage.ps1:555-568`
  mirrors `Test-DocsOnly` but omits `CLAUDE.md`; `scripts/gate.ps1:62` treats
  `CLAUDE.md` as non-docs.
- Problem: a triage fix touching `CLAUDE.md` is classified docs-only (5-minute
  timeout) while `gate.ps1` runs the full Rust gate, risking a timeout.
- Smallest fix: add `$path -eq 'CLAUDE.md'` to the non-docs condition at
  `triage.ps1:560-561`.
- Scope: one PR in `scripts/queue-runner/triage.ps1` plus a self-test.
- Status: open (new, W13).
- PR: #1124
- Resolved (2026-12-30, task W13): `Get-TriageGatePlan` treats `CLAUDE.md` as
  non-docs, so a triage fix touching it gets the full gate with the 20-minute
  cap; self-test assertions in `triage-gate-scope` in
  `scripts/queue-runner/selftest.ps1`.
