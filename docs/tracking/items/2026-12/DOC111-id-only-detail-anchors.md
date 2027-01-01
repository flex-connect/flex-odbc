---
id: DOC111-id-only-detail-anchors
kind: grooming
state: resolved
status_text: resolved (2026-12-30, task G8, PR #1134)
title: id-only Detail anchors
date: 2026-12-27
track: docs
priority: low
effort: S
rationale: `open.md` and `archive/2026-12.md` use `#def-...` id-only anchors that do not match GitHub heading slugs; the scan rewrites in memory and never validates the written anchor
evidence: `docs/deferred/open.md:9,14,19,24,29,34,39`, `scripts/tracking/lib.ps1:190`, `tools/backlog-dashboard/backlog_scan.py:80-112,566-584`, `docs/test-specs/phase-11/rulebook-consolidation.md:833`
action: align the rulebook and generator with GitHub slugs, or document the id-only convention as dashboard-only and make the scan validate the written anchor
source: docs/deferred/backlog-audit.md
updated: 2026-12-31
---

- Evidence: `docs/deferred/open.md:9,14,19,24,29,34,39` and the generated
  `docs/deferred/archive/2026-12.md` use
  `docs/deferred/archive/2026-12.md#def-<id>` (emitted by
  `scripts/tracking/lib.ps1:190`); GitHub's heading slug includes
  the full heading text (`tools/backlog-dashboard/backlog_scan.py:80-84`), so
  the written anchors do not match. `backlog_scan.py:87-112` resolves each
  Detail by DEF id and rewrites it in memory before the stale-anchor check
  (`:566-584`), so the written anchor is never validated. The id-only
  convention is prescribed by
  `docs/test-specs/phase-11/rulebook-consolidation.md:833`.
- Smallest action: update the rulebook and the generator
  (`scripts/tracking/lib.ps1`) to emit GitHub heading slugs, or document that
  id-only anchors are dashboard-only and make the scan validate the written
  anchor. Not queued as of 2026-12-28 (the 2026-12-27 queue consolidation dropped the task id).
- PR: #1134
- Resolved (2026-12-30, task G8): the phase-11 rulebook documents the written
  id-only Detail anchor as dashboard-only while the dashboard resolves it to
  the GitHub heading slug in memory; `tools/backlog-dashboard/backlog_scan.py`
  now preserves the written Detail and validates the id-only anchor, target
  path, and `### <ID> — ...` heading, emitting `stale-detail-anchor` warnings.
