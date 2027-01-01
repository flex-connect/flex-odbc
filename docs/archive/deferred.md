> **Archived 2026-12-31.** This file is a historical snapshot and is no longer
> updated; `docs/deferred.md` redirects here. The full history is
> `docs/archive/deferred/archive/2026-12.md`. The canonical store is
> `docs/tracking/items/`; see `docs/tracking/README.md`.

# Deferred work

The canonical store is `docs/tracking/items/<YYYY-MM>/<id>.md`; the model and field
reference are in `docs/tracking/README.md`. `docs/deferred/open.md` (open
items) and `docs/deferred/archive/YYYY-MM.md` (full history, grouped by item
date) are generated views — never edit them by hand. This file is the index
and the recording instructions; existing references to `docs/deferred.md`
remain valid.

## How to record an item

Any role (tester, coder, reviewer, architect) may add an item; the architect
curates the store and is the only one who files GitHub issues, in a batch the
user approves. Add `docs/tracking/items/<YYYY-MM>/<id>.md` (the `date` month)
with frontmatter and the full entry body, then run
`.\scripts\update-tracking.ps1` to regenerate the views.
Use this format — the body keeps the full record:

~~~markdown
---
id: DEF-<YYYY-MM-DD>-<slug>
kind: def
state: open
status_text: open
title: <short title>
date: <YYYY-MM-DD>
track: <odbc | docs | tooling | security | ci | performance | cross-cutting | wire>
priority: <high | medium | low>
effort: <S | M | L>
rationale: <one line>
evidence: <file:line, ...>
action: <what to do, or the trigger>
summary: <one-line condensed Needed for open.md>
source: <inlet>
updated: <YYYY-MM-DD>
---

- Function: <ODBC function name | tooling | docs | security | ci | cross-cutting>
- Found by: <role>, while <phase / scenario / function>
- Observed: <capture or host behavior, with file/scenario references>
- Expected: <ODBC reference section, or the decision that governs it>
- Needed: <what must be decided or done, and by when / by whom>
~~~

The ID is stable and never reused. When an item is resolved, set `state` to
`resolved` or `wontfix`, update `status_text` (for example
`resolved (2026-12-27, task <id>)`), add a `- Resolved (...)` bullet to the
body, and regenerate the views. The archive month file is named by the item's
date (`YYYY-MM`), not the resolution date.

`- Task:` in the body links an item to the queue task(s) that cover it. Close
the item in the same PR that completes its linked task. `- PR:` names a pull
request that tracks the item; `scripts/check-tracking.ps1` fails when that PR
is merged and the item is still non-terminal. It also fails when a
non-terminal item's `- Task:` names only done tasks, and warns when a done task
mentions a non-terminal item that no open `- Task:` link covers.

Spec-vs-capture conflicts are recorded the same way. The ODBC reference decides
behavior and SQLSTATEs; a capture is the oracle only where the reference is
silent or explicitly driver-defined. A contradicting capture stays in the
baseline as a documented deviation and may be an explicit `PENDING_REPLAY`
entry, never the host expectation. Record the deviation and proceed; escalate
only when the reference is genuinely ambiguous. Never change a capture or
driver behavior to resolve an item silently.

## Grooming

Verdicts live on the items: `priority`, `effort`, `rationale`, `evidence`, and
`action` in the item frontmatter. Run the audit on demand with
`.\scripts\backlog-audit.ps1` (or the dashboard's **Groom** button); it runs
the deterministic scan (`tools/backlog-dashboard/backlog_scan.py`), then the
`backlog-audit` skill, and commits only the item store, the generated views,
`docs/deferred.md`, and `docs/roadmap.md`. `scripts/check-tracking.ps1`
enforces the store and view invariants in the gate and CI. The item store
remains the canonical history; the audit never edits code and adds queue tasks
only through `scripts/queue-control.ps1 -AddTask`.

## Index

| Month | Archive |
|---|---|
| 2026-12 | `docs/deferred/archive/2026-12.md` |
