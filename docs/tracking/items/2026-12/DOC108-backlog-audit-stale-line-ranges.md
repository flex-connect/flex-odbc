---
id: DOC108-backlog-audit-stale-line-ranges
kind: grooming
state: resolved
title: stale line-range citations in `docs/deferred/backlog-audit.md`
date: 2026-12-27
track: docs
rationale: fixed this run: the stale line-range citations in this deliverable were refreshed to the current archive ranges after #996 inserted 28 lines
evidence: `docs/deferred/archive/2026-12.md` headings at `:5,12,19,26,33,41,49,148,576,1109,1388,1435,1637,2203,2841,3082,4846,4932,5516,7238,7350`
source: docs/deferred/backlog-audit.md
updated: 2026-12-27
---

- Evidence: #996 (`76fb8e69`) inserted 28 lines into
  `docs/deferred/archive/2026-12.md`, shifting every later entry; 13 prior
  line-range citations were stale.
- Fix applied: this deliverable's citations were refreshed to the current
  archive ranges (verified against the archive headings).
