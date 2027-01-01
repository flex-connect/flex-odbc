---
id: WFL022-triage-fix-refusal-codeql-policy
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W22, PR #1144)
title: `Get-TriageFixRefusal` does not forbid the CodeQL dismissal policy
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: `Get-TriageFixRefusal` does not forbid the CodeQL dismissal policy
evidence: `scripts/queue-runner/triage.ps1`
action: add `docs/security-review.md` to the forbidden list at `triage.ps1:216` and to the §4.1 task-triage row.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `.claude/agents/task-triage.md:18-19` ("Do not change ... the CodeQL
  dismissal policy"); `docs/ai-assisted-development.md:338` (task-triage denied
  list omits it); `scripts/queue-runner/triage.ps1:216-240` forbidden list is
  `.claude/`, `test-data/expected/`, `docs/test-specs/`, `proto/`,
  `.github/workflows/`, scripts outside touches; `docs/security-review.md:78`
  is the policy; contrast `scripts/queue-runner/delivery.ps1:2336-2339` checks
  tooling-fix diffs for the policy pattern.
- Problem: a triage `fix` touching `docs/security-review.md` would be accepted,
  contrary to the agent file.
- Smallest fix: add `docs/security-review.md` to the forbidden list at
  `triage.ps1:216` and to the §4.1 task-triage row.
- Scope: one PR in `scripts/queue-runner/triage.ps1` plus a self-test and the
  §4.1 row.
- Status: open (new, W22).
- PR: #1144
- Resolved (2026-12-30, task W22): `docs/security-review.md` is in the
  `Get-TriageFixRefusal` forbidden list and the §4.1 `task-triage` denied row;
  the `triage-fix-gate` self-test covers it.
