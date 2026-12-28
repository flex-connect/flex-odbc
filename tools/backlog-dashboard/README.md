# Backlog dashboard

A local, live view of the flex-odbc backlog: queue tasks, deferred items, and
GitHub issues in one page, with totals, charts, filters, and manual
priority/category/notes overrides.

Stdlib-only Python 3.10+; no packages to install. `gh` is optional (used for
open GitHub issues; the page shows a banner if it is unavailable).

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
so changes to the queue or the deferred log appear without a reload.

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
| Queue | `.local/queue/tasks.json` (status != `done`) | pending + claimed tasks |
| Deferred | `docs/deferred/open.md` | one item per `### DEF-…` heading |
| Issues | `gh issue list --state open` (cached 60 s) | open GitHub issues |

Deferred items show their raw state label in the Status column; the status
filter groups them into `open`, `deferred`, `accepted`, `documented`,
`capture`, and `other`. The archive (`docs/deferred/archive/YYYY-MM.md`) is
not loaded as a source; each item's Detail link points at its archive entry.

## Reconciliation

Deferred items are linked to queue tasks deterministically:

- a `- Task: <id>` field on the DEF entry (the durable link; comma-separated
  ids are allowed),
- a DEF id named in a task's `goal`, `notes`, or `title`, or
- a conservative candidate match: every significant token of an open task id
  appears in the DEF id.

A deferred item linked to an open or claimed task is **covered**; one linked
only to done tasks is **stale** (needs cleanup); the rest are **open**. Covered
and stale items are hidden from the default view and the **Open items** KPI;
tick **Show covered/stale** to include them.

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

Every item gets an automatic priority; a manual override always wins.

- **Queue tasks:** claimed → P0; pending, all dependencies done, lane 1 → P1;
  pending, ready, lane 2 → P2; pending with unmet dependencies → P3.
- **Deferred items:** operator action or lane documentation lock → P1; open →
  P2; accepted, deferred, deviation, scheduled, or by design → P3.
- **GitHub issues:** a `P0`–`P3` label if present, otherwise P2.

Levels: **P0** Critical · **P1** High · **P2** Medium · **P3** Low.

## Managing items

Each row shows the item's ID under the title with a **Copy** button (the
expanded detail repeats it). The copied value is the queue task ID for queue
items (for example `perf-calibration-phase`, usable with `queue-control.ps1`),
the `DEF-…` ID for deferred items, and `#<n>` for issues.

Expand a row to:

- override the priority (Auto / P0–P3),
- override the category,
- add a note,
- dismiss the item (hidden from the default view; toggle **Show dismissed**).

Overrides are stored in `.local/queue/backlog-meta.json` (git-ignored). Source
files are never modified. Clearing a field removes the override and returns the
item to its automatic value.

Deep link to an item: `http://127.0.0.1:8765/#item=queue:dev-bundle-build`.

## Charts

- **By priority** — columns, ordinal blue ramp, count on each cap; click a
  column to toggle that priority in the Items filter.
- **By category** — ranked horizontal bars, top 10 plus Other; click a bar to
  filter.
- **By source** — tall segmented bar with legend; click a segment to filter.

Each chart has a **Table** toggle for the same values in tabular form.

## Filters

Search, show dismissed, and show covered/stale scope the KPIs, charts, and
table together.

Source, priority, category, and status are multi-select dropdowns: open one and
tick any number of values (for example Queue + Deferred, P0 + P1, or Open +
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
