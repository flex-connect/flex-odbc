---
id: WFL047-stale-def-perf-ci-stage2
kind: grooming
state: wontfix
status_text: resolved (2026-12-30, won't-do: accepted false positive)
title: stale-DEF warning for `CI024-perf-ci-stage2-compare-enforce`
date: 2026-12-27
track: workflow
priority: low
effort: S
rationale: false positive: done task `perf-ci-stage2-enforce` explicitly leaves Stage 3 open; no open `- Task:` link
evidence: `backlog-scan.json:26-34`, `docs/deferred/archive/2026-12.md:41-47`, `tasks.json:61867`
action: accept the warning as a false positive; revisit if a Stage 3 task is queued
source: docs/deferred/backlog-audit.md
updated: 2026-12-30
---

- Evidence: `backlog-scan.json:26-34` warns that done task
  `perf-ci-stage2-enforce` mentions the open DEF. The task goal
  (`tasks.json:61867`) explicitly leaves Stage 3 open; the archive
  (`docs/deferred/archive/2026-12.md:41-47`) records Stage 2 only;
  `docs/test-specs/phase-0/perf-ci-per-push.md:515-528` keeps the DEF open for
  Stage 3.
- Smallest action: accept the warning as a false positive; no `- Task:` link
  and no new queue task. Revisit if a Stage 3 task is queued.
- Resolved (2026-12-30, won't-do: accepted false positive): the stale-DEF
  warning is a false positive. Done task `perf-ci-stage2-enforce` mentions
  `CI024-perf-ci-stage2-compare-enforce`; the task landed Stage 2 only
  and explicitly leaves Stage 3 (20 green enforced runs across ≥2 runner
  images, then the owner decision for required-check promotion) open. No open
  `- Task:` link exists because no Stage 3 task is queued. Revisit if a Stage 3
  task is queued.
