# Tracking

One canonical item store, generated views, and transient inlets.

## Model

- **Inlets** are transient sources that propose candidates: the audit ledgers
  (`docs/*/agreed-findings.md`), GitHub issues, the deterministic backlog scan
  (`tools/backlog-dashboard/backlog_scan.py`), ADR grill open questions, and
  operator notes. An inlet never owns an item's state. When an inlet finding is
  accepted, record it as an item and link the inlet in `source`.
- **Items** are the canonical store: one file per item under
  `docs/tracking/items/<YYYY-MM>/<id>.md`, bucketed by the item's `date` month.
  The item carries its state, verdict, and links. Git is the store; no external
  service is required to read or edit it.
- **Views** are generated from the items and never edited by hand:
  `docs/tracking/items.csv` (one line per item), `docs/deferred/open.md`
  (non-terminal DEF items), and `docs/deferred/archive/YYYY-MM.md` (every DEF
  item, grouped by month).
- **Sprint views** are transient: a dated plan under `.local/plans/` (for
  example the PT table) selects items for a wave. It is not tracked and never
  owns state.
- **GitHub issues** are an optional inlet and outlet mirror. They are never the
  store: a local agent must be able to read and update tracking offline.
- **SQLite** (`.local/queue/backlog.sqlite`) is an optional local cache only;
  it is never authoritative.

## Item file

`docs/tracking/items/<YYYY-MM>/<id>.md` is frontmatter between `---` lines,
then the item body as markdown bullets. The bucket directory is the `date`
month; the checker fails when they disagree.

```markdown
---
id: DEF-2026-12-26-token-opt-compaction-window
kind: def
state: deferred
status_text: open
title: compaction window 256000 -> 192000/160000 decision waits for a week of per-model usage data
date: 2026-12-26
track: tooling
order: 1
priority: low
effort: S
rationale: one line
evidence: `path:line`, ...
action: what to do, or the trigger that reopens the decision
summary: one-line condensed Needed for docs/deferred/open.md
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: ...
- Observed: ...
- Expected: ...
- Needed: ...
```

Fields:

- `id` (required): stable, never reused. DEF ids are
  `DEF-<YYYY-MM-DD>-<slug>`; grooming findings are `G<n>`; other kinds use a
  short uppercase prefix. The file name is `<id>.md`.
- `kind` (required): `def`, `grooming`, `task`, or `issue`. `issue` is a
  tracked issue from any inlet (an accepted audit finding from a
  `docs/*/agreed-findings.md` ledger, a GitHub issue, a scan finding, a grill
  question, or an operator note); `grooming` is a Grok-review grooming finding
  (`G<n>` or `G<n>-<m>`).
- `state` (required): `open`, `pending`, `doing`, `deferred`, `blocked`,
  `disputed`, `accepted`, `resolved`, or `wontfix`. `resolved` and `wontfix`
  are terminal.
- `status_text` (optional): the exact trailing text of the archive heading
  (for example `resolved (2026-12-24, won't-do)`). It must agree with `state`:
  terminal states start with `resolved`/`implemented`/`superseded`/`retired`,
  `accepted` starts with `accepted`, and active states start with `open`.
  When omitted, the view uses `state`.
- `title` (required): one line.
- `date` (required): item date, `YYYY-MM-DD`; for a DEF it matches the id.
- `track` (required): lowercase slug (`odbc`, `docs`, `tooling`, `security`,
  `ci`, `performance`, `cross-cutting`, `wire`, ...).
- `order` (optional): archive order within the date; lower sorts first.
- `priority` (`high`/`medium`/`low`), `effort` (`S`/`M`/`L`), `rationale`,
  `evidence`, `action`: the verdict. Every non-terminal item must carry all
  five. Terminal items may omit them.
- `summary` (optional): the condensed `- Needed:` line for
  `docs/deferred/open.md`; when omitted the generator uses the body's
  `- Needed:` bullet.
- `source` (optional): the inlet that proposed the item.
- `plan` (optional): the transient sprint/plan id that selects the item.
- `updated` (optional): last edit date.

The body keeps the full record: `- Function:`, `- Found by:`, `- Observed:`,
`- Expected:`, `- Needed:`, and any `- Resolved (...)` or `- Progress` bullets.
`- Task:` and `- PR:` in the body are durable links; the checker validates
them against the local queue and merged PRs. A queue task's id is its tracking
item id, so a task whose id equals the item id is linked implicitly; the
`task` column is only needed for legacy synthetic task ids.

A grouped queue task lists the child item ids it closes in its `closes` array
(any kind). The parent item and its children stay open until the task
completes; the PR that closes the task closes the parent and every child. The
backlog dashboard hides covered children under the parent row and uses the
highest priority among the parent and its children.

## Workflow

1. Edit or add an item under `docs/tracking/items/<YYYY-MM>/`.
2. Run `.\scripts\update-tracking.ps1` to regenerate the views.
3. Run `.\scripts\check-tracking.ps1` (or `-SkipQueue` without a local queue).
4. Commit the item and the regenerated views together.

Close an item in the same PR that completes its linked task: set `state` to
`resolved` or `wontfix`, update `status_text` (for example
`resolved (2026-12-27, task <id>)`), add a `- Resolved (...)` bullet to the
body, and regenerate the views. A grouped task closes its parent item and every
item in its `closes` array. The queue runner records the `- PR: #NNNN` link
(and `PR #NNNN` in `status_text`) in the closed items after it opens the PR,
because the PR number does not exist when the architect closes the items.
A PR merged outside the queue runner never reaches delivery; run
`.\scripts\backfill-tracking-pr-links.ps1 -Pr <n>` (or `-FromQueue`) to record
its link in the closed items it names. Never edit a generated view directly.

## Grooming

`.\scripts\backlog-audit.ps1` (or the dashboard's **Groom** button) runs the
deterministic scan, then the `backlog-audit` skill. The audit writes verdicts
onto the items and adds grooming findings as `G<n>` items; it never edits code
and adds queue tasks only through `scripts/queue-control.ps1 -AddTask`.
`scripts/check-tracking.ps1` enforces the store and view invariants in the
gate and CI, including the cumulative-ledger guard (`-BaselineRef`).

## Checks

`scripts/update-tracking.ps1` and `scripts/check-tracking.ps1` are thin entry
points; the functions live in `scripts/tracking/` (`lib.ps1`, `update.ps1`,
`check.ps1`).

```powershell
.\scripts\update-tracking.ps1
.\scripts\check-tracking.ps1
.\scripts\check-tracking.ps1 -SkipQueue
.\scripts\check-tracking.ps1 -BaselineRef origin/main
.\scripts\check-tracking.ps1 -SelfTest
```
