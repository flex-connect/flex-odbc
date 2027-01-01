---
id: WFL019-reviewer-tree-operator-fixed
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W19, PR #1138)
title: `Test-ReviewerTreeUnchanged` accepts `operator-fixed`; `queue-lanes.md` documents only `triage-fix`/`review-fix-done`
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: `Test-ReviewerTreeUnchanged` accepts `operator-fixed`; `queue-lanes.md` documents only `triage-fix`/`review-fix-done`
evidence: `docs/queue-lanes.md`
action: add the `operator-fixed` case to `queue-lanes.md:1082-1104`.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/queue-lanes.md:1082-1104`; `scripts/queue-runner/delivery.ps1:2063`
  (`$eventName -eq 'review-fix-done' -or $eventName -eq 'operator-fixed'`);
  self-test `reviewer-tree-operator-fixed-flow` at
  `scripts/queue-runner/selftest.ps1:4990`.
- Problem: the documented guard description omits the `operator-fixed`
  exception.
- Smallest fix: add the `operator-fixed` case to `queue-lanes.md:1082-1104`.
- Scope: one docs-only PR.
- Status: open (new, W19).
- PR: #1138
- Resolved (2026-12-30, task W19): `docs/queue-lanes.md` documents the
  `operator-fixed` exception in `Test-ReviewerTreeUnchanged`; no behavior
  change.
