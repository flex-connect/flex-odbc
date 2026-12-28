---
id: DEF-2026-12-06-checkpoint-has-no-notes-option-for-the-a
kind: def
state: resolved
status_text: resolved (2026-12-10, task `7-queue-runner-checkpoint-notes`)
title: `-Checkpoint` has no `-Notes` option for the architect's gate result
date: 2026-12-06
track: tooling
order: 283
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while finishing `5-runner-coder-stages`
- Observed: the task-architect role says to record the gate result in the task
  record's `notes`, but `scripts/queue-runner.ps1 -Checkpoint` supports only
  `-Event`, `-Detail`, and `-Stage`. `docs/queue-progress.md` says not to
  hand-edit `tasks.json`, so the architect had to make a task-local file edit.
- Expected: a `-Notes <text>` option on `-Checkpoint` that sets `notes` under
  the same queue lock, so the documented checkpoint path covers the whole
  architect write.
- Needed: a later tooling task; no driver, wire, or baseline change.
- Resolved: `Set-TaskCheckpoint` applies `-Notes` to the record's `notes` field
  in the same locked write as `-Event`, `-Stage`, and the `claimed_at` refresh;
  `-SelfTestTooling` covers the field update and the omit case.
