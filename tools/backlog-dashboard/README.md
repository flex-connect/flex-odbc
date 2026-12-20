# Backlog dashboard

A local, live view of the flex-odbc backlog: queue tasks, deferred items,
GitHub issues, and unapplied proposals in one page, with totals, charts,
filters, and manual priority/category/notes overrides.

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
| `--open` | off | Open the dashboard in the default browser |
| `--verbose` | off | Log every HTTP request |

The tool may live in a linked worktree; it resolves the primary checkout (the
one that owns `.local/queue/`) automatically.

## Sources

| Source | Where it reads | Open items |
|---|---|---|
| Queue | `.local/queue/tasks.json` (status != `done`) | pending + claimed tasks |
| Deferred | `docs/deferred/open.md` | one item per `### DEF-…` heading |
| Issues | `gh issue list --state open` (cached 60 s) | open GitHub issues |
| Proposals | `.local/queue/{new-tasks,proposed,intake,proposals}` | records whose id is not in the queue |

Proposal records are deduped by id against the queue and against each other;
proposal `add` operations keep the latest proposal per id. Unapplied proposals
older than 7 days carry a "may be superseded" hint — dismiss the stale ones.

## Priority

Every item gets an automatic priority; a manual override always wins.

- **Queue tasks:** claimed → P0; pending, all dependencies done, lane 1 → P1;
  pending, ready, lane 2 → P2; pending with unmet dependencies → P3.
- **Deferred items:** operator action or lane documentation lock → P1; open →
  P2; accepted, deferred, deviation, scheduled, or by design → P3.
- **GitHub issues:** a `P0`–`P3` label if present, otherwise P2.
- **New tasks:** P2. **Unapplied proposals:** P3.

Levels: **P0** Critical · **P1** High · **P2** Medium · **P3** Low.

## Managing items

Each row shows the item's ID under the title with a **Copy** button (the
expanded detail repeats it). The copied value is the queue task ID for queue
items (for example `perf-calibration-phase`, usable with `queue-control.ps1`),
the `DEF-…` ID for deferred items, `#<n>` for issues, and the proposal ID for
proposals.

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

Search and show dismissed scope the KPIs, charts, and table together.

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
