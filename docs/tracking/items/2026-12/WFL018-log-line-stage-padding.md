---
id: WFL018-log-line-stage-padding
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W18, PR #1137)
title: `queue-progress.md` log example pads the stage; `Format-LogLine` pads only the actor
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: `queue-progress.md` log example pads the stage; `Format-LogLine` pads only the actor
evidence: `docs/queue-progress.md`, `scripts/queue-runner/queue-store.ps1`
action: change the example lines to `task -` and the comment to "actor padded".
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/queue-progress.md:37,51` (`task      -`); `:33-34` says the
  actor column is padded; `scripts/queue-runner/queue-store.ps1:35-43`
  (`"{0} {1,-9}: {2} - {3}"` pads only actor); comment `:35-36` says "actor and
  stage are padded"; self-test `log-format` at
  `scripts/queue-runner/selftest.ps1:2671-2697` expects unpadded stage.
- Problem: the example and comment contradict the code.
- Smallest fix: change the example lines to `task -` and the comment to "actor
  padded".
- Scope: one docs-only PR (plus the comment in `queue-store.ps1`).
- Status: open (new, W18).
- PR: #1137
- Resolved (2026-12-30, task W18): `docs/queue-progress.md` example lines now
  show `task -` and the `Format-LogLine` comment says only the actor is padded;
  no behavior change.
