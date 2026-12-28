# Backlog dashboard

A local, live view of the flex-odbc backlog: queue tasks and tracking items in
one page, with totals, charts, filters, and manual priority/category/notes
overrides.

Stdlib-only Python 3.10+; no packages to install. `gh` is optional (used by
the Groom scan for open GitHub issues; the page shows a banner if it is
unavailable).

## Run

From the repo root in PowerShell 7:

```powershell
.\scripts\backlog-dashboard.ps1 -Start      # start in the background and open the browser
.\scripts\backlog-dashboard.ps1 -Status     # show whether it is running
.\scripts\backlog-dashboard.ps1 -Restart    # stop, then start
.\scripts\backlog-dashboard.ps1 -Stop       # stop the background server
```

With no action switch the script starts the dashboard. `-Start` and `-Restart`
accept `-Port <n>` (default `8765`) and `-NoOpen` (do not open the browser).
The script runs `tools/backlog-dashboard/server.py` detached and tracks it with
`.local/queue/backlog-dashboard.pid`; server output goes to
`.local/queue/backlog-dashboard.out.log` and `.err.log`.

Then open <http://127.0.0.1:8765/>. The page polls the server every 5 seconds,
so changes to the queue or the tracking item store appear without a reload.

You can also run the server in the foreground:

```powershell
python tools\backlog-dashboard\server.py --open
```

Server options:

| Flag | Default | Meaning |
|---|---|---|
| `--port` | `8765` | Port to bind |
| `--host` | `127.0.0.1` | Bind address (loopback only by default) |
| `--root` | primary checkout | Checkout root to read |
| `--open` | off | Open the dashboard in the default browser |
| `--verbose` | off | Log every HTTP request |
| `--self-test` | off | Run the built-in tests and exit |

The tool may live in a linked worktree; it resolves the primary checkout (the
one that owns `.local/queue/`) automatically.

## Sources

| Source | Where it reads | Open items |
|---|---|---|
| Queue | `.local/queue/tasks.json` (status != `done`) joined to `docs/tracking/items.csv` | items with a live queue task, plus legacy tasks with a synthetic id |
| Tracking | `docs/tracking/items.csv` | non-terminal items (`resolved` and `wontfix` excluded) without a queue task |

A queue task's id is its tracking item id, so the dashboard shows one row per
item: the tracking item merged with its live queue task (status, stage, lane,
attempts, PR, progress). Legacy tasks with a synthetic id join through the
item's `task` column, or an item id matching the task id.

Tracking items show their `state` in the Status column; the status filter
groups them into `open`, `pending`, `doing`, `deferred`, `blocked`,
`disputed`, `accepted`, and `other`. A queued item shows its queue status
(`Fixing`, `Pending`, `Blocked`) instead. The `track` column is the category.
Each item's link points at its file under
`docs/tracking/items/<YYYY-MM>/<id>.md`.

A grouped task's `closes` children stay open in the tracking store. The
dashboard hides them from the list by default, lists them under the parent's
**Covered items** detail, and uses the highest priority among the parent and
its children. Enable **Show covered items** to list them as rows.

## Groom

The single **Groom** button (top right; `POST /api/groom`) does two things in
order:

1. Runs the deterministic local reconciliation scan — no LLM and no mutation —
   and writes `.local/queue/backlog-scan.json`. It reports stale DEFs, missing
   tasks, resolved entries still in `open.md`, archive integrity findings
   (missing archive entries, duplicate ids, stale Detail anchors), roadmap
   ledger drift (an `in progress` branch that is merged into `origin/main`),
   candidate links, and open issues referenced by a task.
2. Runs `scripts/backlog-audit.ps1` in the background. The script runs the
   `backlog-audit` skill (cartographer, evaluator, and architect
   reconciliation), writes a verdict (Priority, Effort, rationale, and
   evidence) onto every non-terminal item in `docs/tracking/items/`, regenerates
   the views, and commits only the item store, generated views, index, and
   roadmap on the audit branch. It never pushes and never edits the queue
   except through add-only `scripts/queue-control.ps1 -AddTask`.

The dashboard shows a one-line status while it runs and the deliverable path
when it finishes; the status file is `.local/queue/backlog-groom-status.json`
and the log is `.local/queue/backlog-groom.log`. `GET /api/groom/status`
returns the last scan report and the job status.

`scripts/check-tracking.ps1` enforces the store and view invariants in the gate
and CI: a non-terminal item whose `- Task:` names only done tasks fails, a
`- PR:` naming a merged pull request fails, and a stale generated view fails.
`docs/deferred.md` is an index only and carries no open-item counter.
`scripts/check-backlog.ps1` keeps the deferred-view consistency checks.

## Priority

Every item gets an automatic priority from its tracking item's `priority`
column; a manual override is a local view setting and always wins.

- **Tracking items:** `high` → P1; `medium` → P2; `low` → P3; missing → P2.
- **Queue tasks:** a queue task's id is its tracking item id, so the merged row
  uses the item's priority. Legacy tasks with a synthetic id use the linked
  tracking item's `priority` column (the item's `task` column, or an item id
  matching the task id).
- **Grouped tasks:** the parent row takes the highest priority among the parent
  item and its `closes` children.

Levels: **P0** Critical · **P1** High · **P2** Medium · **P3** Low.

## Managing items

Each row shows the item's ID under the title with a **Copy** button (the
expanded detail repeats it). The copied value is the tracking item ID (for
example `C4-2` or `DEF-2026-12-26-token-opt-compaction-window`), which is also
the queue task ID for queued items. Legacy queue tasks keep their synthetic
task ID (for example `perf-calibration-phase`).

Expand a row to:

- override the priority (Auto / P0–P3),
- override the category,
- add a note,
- dismiss the item (hidden from the default view; toggle **Show dismissed**).

Overrides are stored in `.local/queue/backlog-meta.json` (git-ignored). Source
files are never modified. Clearing a field removes the override and returns the
item to its automatic value.

Deep link to an item: `http://127.0.0.1:8765/#item=tracking:T-1`.

## Charts

- **By priority** — columns, ordinal blue ramp, count on each cap; click a
  column to toggle that priority in the Items filter.
- **By category** — ranked horizontal bars, top 10 plus Other; click a bar to
  filter.
- **By source** — tall segmented bar with legend; click a segment to filter.

Each chart has a **Table** toggle for the same values in tabular form.

## Filters

Search, show dismissed, and show covered items scope the KPIs, charts, and
table together.

Source, priority, category, and status are multi-select dropdowns: open one and
tick any number of values (for example Queue + Tracking, P0 + P1, or Open +
Deferred). Each option shows its faceted count — how many items would match if
you added it — and the button label reads "All …", the single value, or "N
selected". The **All** row clears that dimension. Clicking a priority column,
KPI tile, category bar, or source segment toggles that value in the matching
dropdown.

The priority, status, source, and category selections are lenses on the
**Items list only** — the KPI row and charts keep showing the full
distribution, so the counts stay stable and the charts do not cross-filter
each other while you toggle. The selections combine to filter the Items list,
and its subtitle shows the active selections.
