---
id: WFL051-one-function-per-pr-bundles
kind: grooming
state: resolved
status_text: resolved (2026-12-30, task WFL051-one-function-per-pr-bundles, PR #1118)
title: "one ODBC function per PR" is the rule, but recent PRs are large bundles
date: 2026-12-27
track: workflow
priority: high
effort: L
rationale: "one ODBC function per PR" is the rule, but recent PRs are large bundles
evidence: Defect: `CLAUDE.md:183` (D18) vs PR #747 (82 files, +5,244/−430, 7 commits), #749 (37 files, +3,369), #748 (31 files, +2,405), open #746 (36 files, +3,705).
action: accepted (partial, medium) → `11-intake-batch-rule` (docs-only).
source: docs/workflow/agreed-findings.md
plan: PT-21
updated: 2026-12-31
---

- Defect: `CLAUDE.md:183` (D18) vs PR #747 (82 files, +5,244/−430, 7
  commits), #749 (37 files, +3,369), #748 (31 files, +2,405), open #746
  (36 files, +3,705).
- Correction: the review's option (a), a CI size budget with a human
  `size-exception` label, is not adopted (no label automation); option (b) is
  adopted: amend D18 with an explicit intake-batch exception (at most N
  functions, one commit per function, one reviewer pass per commit).
- Disposition: accepted (partial, medium) → `11-intake-batch-rule` (docs-only).
- Grok 2026-12-24: M10 (matched; intake-batch rule landed, no CI size check).
- PR: #1118
- Resolved (2026-12-30, task WFL051-one-function-per-pr-bundles): `CLAUDE.md` D18 matches the adopted
  intake-batch exception (at most 5 functions per PR, one commit pair and one
  reviewer pass per function); the CI size-budget option (a) was not adopted.
