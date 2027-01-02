# Backlog dashboard

A local, live view of the flex-odbc backlog: queue tasks and tracking items in
one page, with totals, charts, filters, and manual priority/category/notes
overrides.

Stdlib-only Python 3.10+; no packages to install. `gh` is optional (used by
the Groom scan for open GitHub issues; a scan error is recorded in the scan
report, not the page banner). The page banner reports only an unavailable data
source (queue or tracking view).

## Run

From the repo root in PowerShell 7:

```powershell
.\scripts\backlog-dashboard.ps1 -Start      # start in the background and open the browser
.\scripts\backlog-dashboard.ps1 -Status     # show whether it is running
.\scripts\backlog-dashboard.ps1 -Restart    # stop, then start
.\scripts\backlog-dashboard.ps1 -Stop       # stop the background server
```

With no action switch the script starts the dashboard. `-Start` and `-Restart`
accept `-BindHost <addr>` (default `0.0.0.0`, all interfaces; pass `127.0.0.1`
for loopback only), `-Port <n>` (default `8765`), and `-NoOpen` (do not open
the browser). The script runs `tools/backlog-dashboard/server.py` detached and
tracks it with `.local/queue/backlog-dashboard.pid`; server output goes to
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
| `--host` | `127.0.0.1` | Bind address (loopback only by default; the wrapper passes `-BindHost`, default `0.0.0.0`) |
| `--root` | primary checkout | Checkout root to read |
| `--open` | off | Open the dashboard in the default browser |
| `--verbose` | off | Log every HTTP request |
| `--self-test` | off | Run the built-in tests and exit |

The tool may live in a linked worktree; it resolves the primary checkout (the
one that owns `.local/queue/`) automatically.

## Data

Every row comes from `docs/tracking/items.csv`. By default only non-terminal
items are shown; **Show done items** adds terminal items (`resolved` and
`wontfix`, shown capitalized). A queue task's id is its tracking item id, so
the dashboard shows one row per item: the tracking item merged with its live
queue task from `.local/queue/tasks.json` (status, stage, lane, attempts, PR,
progress). Legacy tasks with a synthetic id join through the item's `task`
column, or an item id matching the task id.

Queued items show their queue status from `tasks.json`: `Blocked`, `Fixing`,
or `Pending`. A claimed task shows `Fixing · <stage>`. A pending task with
attempts left after a failed attempt shows `Fixing · retry`. A pending task
with zero attempts is a new task (`Pending`) or an out-of-band requeue from
`Blocked` (`Pending · <stage>`). Non-queued items show `Open` or `Deferred`;
other non-terminal tracking states group under `Open`. The status filter lists
`Blocked`, `Fixing`, `Pending`, `Open`, and `Deferred`; `Resolved` and
`Wontfix` appear when **Show done items** is checked. The `track` column is
the category. The Lane column shows the queue lane for queued items and `-`
otherwise. Each item's link points at its file under
`docs/tracking/items/<YYYY-MM>/<id>.md`.

Grouped-task `closes` behavior is in
[docs/developer/queue-commands.md](../../docs/developer/queue-commands.md#grouped-tasks-and-closes).

## Groom

The single **Groom** button (top right; `POST /api/groom`) does two things in
order:

1. Runs the deterministic local reconciliation scan (`backlog_scan.py`) — no
   LLM and no mutation — and writes `.local/queue/backlog-scan.json`. It reads
   `docs/tracking/items/<YYYY-MM>/*.md` and `.local/queue/tasks.json` and
   reports candidate links, stale DEFs, missing tasks, resolved items still
   non-terminal, stale Detail anchors, duplicate ids, archive/open mismatches,
   open tasks referencing resolved items, and open issues covered by a task.
2. Runs `scripts/backlog-audit.ps1` in the background. The audit, its write
   surface, and its commit rules are in
   [docs/developer/queue-commands.md](../../docs/developer/queue-commands.md#backlog-audit-grooming).

The dashboard shows a one-line status while it runs and the deliverable path
when it finishes; the status file is `.local/queue/backlog-groom-status.json`
and the log is `.local/queue/backlog-groom.log`. `GET /api/groom/status`
returns the last scan report and the job status.

Store and view invariants are enforced by `scripts/check-tracking.ps1`; see
[docs/developer/queue-commands.md](../../docs/developer/queue-commands.md#backlog-audit-grooming).

## Priority

Every item gets an automatic priority from its tracking item's `priority`
column; a manual override is a local view setting and always wins.

- **Tracking items:** `high` → P1; `medium` → P2; `low` → P3; missing → P2.
- **Queue tasks:** a queue task's id is its tracking item id, so the merged row
  uses the item's priority. Legacy tasks with a synthetic id use the linked
  tracking item's `priority` column.
- **Grouped tasks:** see
  [queue-commands.md](../../docs/developer/queue-commands.md#grouped-tasks-and-closes).

Levels: **P0** Critical · **P1** High · **P2** Medium · **P3** Low.

## Managing items

Each row shows the item's ID under the title with a **Copy** button (the
expanded detail repeats it). The copied value is the tracking item ID (for
example `CMP002-autocommit-endtran-txn-capable`), which is also the queue task
ID for queued items. Legacy queue tasks keep their synthetic task ID.

Expand a row to override the priority (Auto / P0–P3), override the category,
add a note, or dismiss the item (hidden from the view). Overrides are stored in
`.local/queue/backlog-meta.json` (git-ignored); source files are never
modified. Clearing a field removes the override and returns the item to its
automatic value.

Deep link to an item: `http://127.0.0.1:8765/#item=tracking:T-1`.

## Charts and filters

- **By priority** — columns, ordinal blue ramp, count on each cap; click a
  column to toggle that priority in the Items filter.
- **By category** — ranked horizontal bars, top 10 plus Other; click a bar to
  filter. Other selects every category outside the top 10.
- **By status** — ranked horizontal bars per status; click a bar to toggle that
  status in the Items filter.

Each chart has a **Table** toggle for the same values in tabular form. The
chart row also shows two count cards: **Total items** (all visible items,
unaffected by filters) and **Filtered items** (items matching the current
filters).

Search and **Show done items** scope the charts and table together. Priority,
category, and status are multi-select dropdowns with faceted counts; the
**All** row clears that dimension. The priority, status, and category
selections are lenses on the **Items list only** — the charts keep showing the
full distribution, so the counts stay stable and the charts do not
cross-filter each other while you toggle.
