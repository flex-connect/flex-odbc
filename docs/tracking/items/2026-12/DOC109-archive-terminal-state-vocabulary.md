---
id: DOC109-archive-terminal-state-vocabulary
kind: grooming
state: resolved
title: archive terminal-state vocabulary
date: 2026-12-27
track: docs
rationale: fixed this run: the three non-standard archive headings (`implemented`, `superseded`, `retired`) were normalized to `resolved (...)` with the reason
evidence: `docs/deferred/archive/2026-12.md:1204,3380,5646`, `docs/deferred.md:27-29`, `tools/backlog-dashboard/backlog_scan.py:550,601-612,622`
source: docs/deferred/backlog-audit.md
updated: 2026-12-27
---

- Evidence: `docs/deferred/archive/2026-12.md:1204` used `implemented`,
  `:3380` used `superseded`, `:5646` used `retired`; `docs/deferred.md:27-29`
  says `resolved (...)`; `tools/backlog-dashboard/backlog_scan.py:550,601-612,622`
  tests `startswith("resolved")` and `^open`, so these three states fell outside
  both drift predicates.
- Fix applied: the three headings were normalized to `resolved (...)` with the
  reason (`resolved (2026-12-17, implemented in 3fdd0ef6)`,
  `resolved (2026-12-15, superseded: HYC00 policy)`,
  `resolved (2026-12-10, retired: obsolete, task 8-auth-docs-reconcile)`).
