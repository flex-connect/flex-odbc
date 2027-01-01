---
id: WFL041-delivery-crash-triage-traps
kind: issue
state: resolved
status_text: resolved (2026-12-30, branch fix/triage-workflow-hardening)
title: delivery crash on an unpushed branch and triage workflow traps block a reviewed task
date: 2026-12-30
track: workflow
priority: medium
effort: M
rationale: a reviewed task whose branch was never pushed crashes delivery in Get-DeliveryPushState, and the triage path then cannot diagnose or route the runner defect: the error loses its stack trace, the brief invites a refused scripts/ fix, the tooling marker matches the task's own title, the reviewer-tree guard counts untracked temp files, and the 60-minute triage timeout expires on the slow preset model.
evidence: `scripts/queue-runner/delivery.ps1`, `scripts/queue-runner/briefs.ps1`, `scripts/queue-runner/triage.ps1`, `scripts/queue-runner/queue-store.ps1`, `scripts/queue-control.ps1`, `scripts/queue-runner/selftest.ps1`
action: add `?? ''` before `.Trim()` on the git tip lookups, log the delivery exception stack trace to the attempt log, align the triage brief with Get-TriageFixRefusal, strip the task title before the tooling marker scan, ignore untracked files in the reviewer-tree status snapshot, and add regression self-tests.
source: operator note (2026-12-30)
updated: 2026-12-30
---

- Function: workflow
- Found by: operator note (2026-12-30)
- Observed: W22 reached stage `reviewed` with a green gate and a clean review,
  but its branch was never pushed (the architect skipped the `implemented`
  checkpoint, so early PR submit never ran). Delivery called
  `Get-DeliveryPushState` (`delivery.ps1:1783`), where `[string]$null` is
  `$null` and `.Trim()` threw `You cannot call a method on a null-valued
  expression.` The triage child then timed out twice: the error carried no
  stack trace, the brief invited a `scripts/` fix that `Get-TriageFixRefusal`
  refuses, the `tooling` verdict marker matched the task's own title
  (`CodeQL dismissal policy`), and the child's `.tmp-triage-w22.ps1` failed the
  reviewer-tree guard.
- Expected: a never-pushed branch reports push state `new`; a delivery failure
  logs its throw site; the triage brief matches the refusal rules; a task title
  echo does not refuse a tooling verdict; untracked files do not fail the
  reviewer-tree guard.
- Needed: fix the null `.Trim()` sites, log the stack trace, align the brief,
  strip the task title from the tooling marker scan, ignore untracked files in
  the reviewer-tree status snapshot, and add self-tests.
- Resolved (2026-12-30, branch `fix/triage-workflow-hardening`): the git tip
  lookups in `delivery.ps1` coalesce a missing ref to `''` before `.Trim()`;
  the `Invoke-Delivery` catch logs the exception stack trace to the attempt
  log; `Build-TriageBrief` states the `scripts/`-outside-touches and
  `.github/workflows/` refusal rules; `Get-ToolingRepairRefusal` strips the
  task title before the marker scan; `Get-RepoHeadAndStatus` and the
  `reviewer-start` checkpoint use `git status --porcelain
  --untracked-files=no`; self-tests cover the never-pushed branch, the title
  echo, and the untracked-file snapshot.
