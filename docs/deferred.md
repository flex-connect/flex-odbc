# Deferred work

Open items are in `docs/deferred/open.md`. Full history is in
`docs/deferred/archive/YYYY-MM.md`, grouped by item date. This file is the
index and the recording instructions; existing references to `docs/deferred.md`
remain valid.

## How to record an item

Any role (tester, coder, reviewer, architect) may add an item; the architect
curates the log and is the only one who files GitHub issues, in a batch the
user approves. Add a new open item to `docs/deferred/open.md` and its full
entry to the archive month file for the item's date. Use this format — a
single `###` heading per item, newest first:

~~~markdown
### DEF-<YYYY-MM-DD>-<slug> — <short title> — <open|resolved>
- Function: <ODBC function name | tooling | docs | security | ci | cross-cutting>
- Task: <queue task id>[, <queue task id>...]
- PR: #<pull request number>
- Found by: <role>, while <phase / scenario / function>
- Observed: <capture or host behavior, with file/scenario references>
- Expected: <ODBC reference section, or the decision that governs it>
- Needed: <what must be decided or done, and by when / by whom>
~~~

The ID is stable and never reused. When an item is resolved, change its status
to `resolved (...)` in the archive month file and remove it from
`docs/deferred/open.md`; keep the ID. The archive month file is named by the
item's date (`YYYY-MM`), not the resolution date.

`- Task:` links an open item to the queue task(s) that cover it. Add it when a
task is queued for the item (the dashboard's deterministic reconciliation also
matches a DEF id named in a task's goal/notes/title and conservative id-token
candidates, but the field is the durable link). Close the item in the same PR
that completes its linked task: change the archive state to `resolved (...)` and
remove it from `open.md`. `- PR:` names a pull request that tracks the item;
`scripts/check-backlog.ps1` fails when that PR is merged and the item is still
open. `scripts/check-backlog.ps1` also fails when an open item's `- Task:` names
only done tasks, and warns when a done task mentions an open item that no open
`- Task:` link covers.

Spec-vs-capture conflicts are recorded the same way. The ODBC reference decides
behavior and SQLSTATEs; a capture is the oracle only where the reference is
silent or explicitly driver-defined. A contradicting capture stays in the
baseline as a documented deviation and may be an explicit `PENDING_REPLAY`
entry, never the host expectation. Record the deviation and proceed; escalate
only when the reference is genuinely ambiguous. Never change a capture or
driver behavior to resolve an item silently.

## Grooming

`docs/deferred/backlog-audit.md` is the cumulative backlog audit ledger: one
verdict row per open item and per grooming finding (`G<n>`), with Priority
(`high`/`medium`/`low`), Effort (`S`/`M`/`L`), a one-line rationale, evidence,
and an action or trigger. Run the audit on demand with
`.\scripts\backlog-audit.ps1` (or the dashboard's **Groom** button); it runs
the deterministic scan (`tools/backlog-dashboard/backlog_scan.py`), then the
`backlog-audit` skill, and commits only the deferred log, archive, index,
roadmap, and deliverable. `scripts/check-backlog-audit.ps1` enforces the
ledger invariants in the gate and CI. The archive remains the canonical
history; the audit never edits code and adds queue tasks only through
`scripts/queue-control.ps1 -AddTask`.

## Index

| Month | Archive |
|---|---|
| 2026-12 | `docs/deferred/archive/2026-12.md` |
