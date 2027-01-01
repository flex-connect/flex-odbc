---
id: WFL046-stale-def-longvarchar-capture
kind: grooming
state: wontfix
status_text: resolved (2026-12-30, won't-do: accepted false positive)
title: stale-DEF warning for `TST049-longvarchar-200kb-capture-uses-text-type`
date: 2026-12-27
track: workflow
priority: low
effort: S
rationale: false positive: done task `longvarchar-200kb-fixture` mentions the DEF, which stays conditional on the Trino sidecar; no open task link
evidence: `scripts/check-backlog.ps1` warning on `8964e0f3`; `docs/deferred/archive/2026-12.md:576-609,1637-1653`
action: accept the warning as a false positive; revisit if a Trino baseline task is queued
source: docs/deferred/backlog-audit.md
updated: 2026-12-30
---

- Evidence: `scripts/check-backlog.ps1` warns that done task
  `longvarchar-200kb-fixture` mentions the open DEF. The task's archive entry
  (`docs/deferred/archive/2026-12.md:1637-1653`) records the fixture-table
  resolution and names the remaining conditional; the DEF
  (`docs/deferred/archive/2026-12.md:576-609`) stays open as conditional on the
  Trino sidecar's missing `LONGVARCHAR` type and fixture seed. The scan reads
  open.md `- Task:` fields and task text, not archive `- Task:` fields, so
  annotating the archive would not silence it.
- Smallest action: accept the warning as a false positive; no `- Task:` link
  and no new queue task. Revisit if a Trino baseline task is queued.
- Resolved (2026-12-30, won't-do: accepted false positive): the stale-DEF
  warning is a false positive. Done task `longvarchar-200kb-fixture` mentions
  `TST049-longvarchar-200kb-capture-uses-text-type`; the task resolved
  the fixture-table portability part, and the DEF stays open only for the Trino
  sidecar's missing `LONGVARCHAR` type and fixture seed. No open `- Task:` link
  exists because no Trino baseline task is queued. `scripts/check-backlog.ps1`
  matches done-task text (goal/notes/title/closes), not archive `- Task:`
  fields, so annotating the archive would not silence it. Revisit if a Trino
  baseline task is queued.
