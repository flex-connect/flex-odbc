---
id: WFL116-backlog-dashboard-category-id-scan
kind: issue
state: resolved
status_text: resolved (2027-01-01, task WFL116-backlog-dashboard-category-id-scan, PR #1233)
title: backlog dashboard scan does not recognize category-code item IDs
date: 2027-01-01
track: workflow
priority: low
effort: S
rationale: the 2027-01 ID rename replaces `DEF-<date>-<slug>` with `<CODE><NNN>-<slug>`, but the local backlog dashboard still matches only the old DEF form.
evidence: `tools/backlog-dashboard/backlog_scan.py:29` (`_DEF_ID_RE`), `tools/backlog-dashboard/backlog_scan.py:444` (`_age_days` parses the date from the DEF id), `tools/backlog-dashboard/backlog_scan.py:617` (open-task resolved-item warning)
action: match the category-code item ID pattern in `backlog_scan.py`, derive item age from the frontmatter `date` field, and update the dashboard self-test fixtures.
source: operator note (2027-01-01)
updated: 2027-01-02
---

- Function: workflow
- Found by: operator, during the 2027-01 tracking ID rename
- Observed: `tools/backlog-dashboard/backlog_scan.py` matches item IDs with
  `_DEF_ID_RE` (`DEF-<date>-<slug>`) and derives `age_days` from the date in
  the ID. After the rename, open tasks that name a resolved item no longer
  raise `open-task-resolved-def`, and `age_days` is null for every item.
- Expected: the dashboard scan recognizes the category-code item IDs
  (`<CODE><NNN>-<slug>`) and reads the item date from frontmatter.
- Needed: update `_DEF_ID_RE`, `_age_days`, and the self-test fixtures in
  `tools/backlog-dashboard/backlog_scan.py` and `server.py`.
- PR: #1233
- Resolved (2027-01-01, task WFL116-backlog-dashboard-category-id-scan):
  `_DEF_ID_RE` matches category-code item IDs (and the legacy DEF form),
  `_age_days` reads the frontmatter `date` field, and the `backlog_scan.py`
  and `server.py` self-test fixtures use category-code IDs with an
  open-task-resolved case and a frontmatter-date age check.
