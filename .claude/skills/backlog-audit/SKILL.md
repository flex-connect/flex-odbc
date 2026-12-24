---
name: backlog-audit
description: Run the three-stage backlog audit (backlog-cartographer, then backlog-evaluator, then a bounded reconciliation of at most two counter-rounds) and update docs/deferred/backlog-audit.md with a verdict, Priority, Effort, and evidence for every open deferred item and grooming finding. Use when asked to groom the backlog, audit deferred items against the current code/design/git history, refresh priorities and effort, or re-run the backlog review.
---

# Backlog audit

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into the one tracked deliverable.

The deterministic scan (`tools/backlog-dashboard/backlog_scan.py`) runs before
stage 1 and writes `.local/queue/backlog-scan.json`. Read it first: it lists
every open DEF, its linked tasks, and mechanical findings (stale links, missing
archive entries, duplicate ids, stale Detail anchors, roadmap drift). The scan
is evidence, not a verdict.

## Stage 1 — cartographer

Spawn the `backlog-cartographer` agent with a brief like:

> Refresh `docs/deferred/backlog-map.md` against the current tree at
> `<commit>`. Read the scan report, `docs/deferred/open.md`, the archive,
> `docs/roadmap.md`, the queue, and the code each item touches. Cover every
> open DEF and every mechanical scan finding. Report gaps and open questions.

It writes only `docs/deferred/backlog-map.md`, judges no verdict, and does not
commit or build.

## Stage 2 — evaluator

After stage 1 returns, spawn the `backlog-evaluator` agent. Before it opens the
map, it does the cold-read pass its definition requires; the adjudicated
candidates belong in the review.

> Read `docs/deferred/backlog-map.md` and the scan report, verify every open
> DEF against the current code, design, and git history, and write
> `docs/deferred/backlog-review.md`. For each item give a verdict, Priority,
> Effort, a one-line rationale, and evidence (file:line, commit, PR, or archive
> reference). Also re-verify every prior verdict in
> `docs/deferred/backlog-audit.md` and report its current status in a "Prior
> verdicts" section; never drop or renumber an id.

It writes only `docs/deferred/backlog-review.md`. Do not let it restate the map
or propose rewrites the roadmap has deferred.

## Stage 3 — reconciliation

`backlog-map.md` and `backlog-review.md` are git-ignored snapshots. The tracked
deliverable is `docs/deferred/backlog-audit.md`; write it yourself (this is
architect work, not an agent output).

1. Send the evaluator's verdicts back to the cartographer for a counter-round:
   accept, reject, or dispute each verdict, Priority, and Effort with evidence,
   citing file:line or a commit.
2. Allow at most two counter-rounds, and the second only for items still
   disputed after the first. The second round introduces no new findings and is
   a hard stop. The evaluator gets one reply per dispute to defend the verdict
   or propose a withdrawal.
3. A high or medium Priority, or a `closed` verdict, is never withdrawn or
   rejected by an agent. If the evaluator proposes withdrawing one, or it is
   still disputed after the final counter-round, keep it as **Disputed — human
   decision required** with both sides' evidence and the exact question for the
   human. Record it in the deliverable and call it out in the architect's
   report as a decision the user must make. Never block the task or its queue
   lane over a dispute: the task finishes normally with that section committed,
   and the user decides afterward.
4. A low-Priority verdict may be withdrawn only with new evidence, and the
   withdrawal is listed so a human can see it.
5. Write `docs/deferred/backlog-audit.md` with:
   - header: date, base commit, inputs (scan report, open.md, archive,
     roadmap, queue), and counts (`N open, N closed, N actionable,
     N conditional, N accepted, N blocked, N needs-human, N disputed, N G`);
   - **Current verdicts** table, one row per open DEF and per grooming finding:

     | ID | Kind | Status | Priority | Effort | Rationale | Evidence | Action / Trigger | Task |
     |---|---|---|---|---|---|---|---|---|

     - `ID`: the DEF id, or `G<n>` for a grooming finding that is not a DEF
       item (stale roadmap row, duplicate archive entry, missing archive
       entry, stale Detail anchor, queue hygiene, and so on).
     - `Kind`: `DEF` or `G`.
     - `Status`: `open`, `closed`, `actionable`, `conditional`, `accepted`,
       `blocked`, `needs-human`, or `disputed`.
     - `Priority`: `high`, `medium`, or `low`; `Effort`: `S`, `M`, or `L`.
       Required for every non-closed row, with a one-line `Rationale`. These
       are coarse buckets; the owner may override them. A contested Priority
       or Effort is a human decision (`needs-human` or `disputed`).
     - `Evidence`: required for every row; cite file:line, a commit, a PR, or
       the archive entry.
     - `Action / Trigger`: required for `conditional`, `accepted`, `blocked`,
       `needs-human`, and `disputed`; for `actionable`, name the task in
       `Task`.
     - `Task`: for `actionable`, the queue task id; it must exist in the queue
       and match the open item's `- Task:` field.
     - Use `—` for an empty cell. Do not put `|` inside a cell.
   - **Grooming findings**: one short section per `G` row with the evidence
     and the smallest proposed action.
   - **Disputed — human decision required**: one entry per disputed item with
     both sides' evidence and the exact question for the human.
   - **Closed this run**: the DEF ids closed, with the archive update and the
     commit/PR that resolved them.
6. Apply the ledger edits the verdicts require, within the write surface only:
   - `closed`: change the archive heading state to `resolved (<date>, <task>)`,
     add a `- Resolved (<date>, <task>): <what changed>` bullet with evidence,
     and remove the entry from `docs/deferred/open.md`.
   - `actionable`: add the task with `scripts/queue-control.ps1 -AddTask`
     (add-only, under `.local/audit-queue/`), then add or update the open
     item's `- Task: <id>` field to match.
   - `G` findings: fix the roadmap row, archive entry, or Detail anchor when
     the fix is mechanical and inside the write surface; otherwise record the
     action.
7. Commit `docs/deferred/backlog-audit.md` and the ledger edits on the current
   audit branch, with a message naming the round and the counts; do not push.
   When run through `scripts/backlog-audit.ps1`, leave the change uncommitted:
   the wrapper runs the guard first and commits only the allowlisted paths when
   the guard passes.
8. Change no source code. Each accepted code finding maps to one reviewable PR
   through the normal roles, not to a rewrite in this task.

## Cumulative deliverable (repeated and scheduled runs)

`docs/deferred/backlog-audit.md` is a cumulative ledger keyed by DEF id and
`G<n>`. A repeated or scheduled run must merge, not replace.

Before writing it:

1. Read the committed deliverable and collect every DEF id and `G<n>` with its
   status, Priority, Effort, and evidence.
2. Re-verify every prior verdict against the current tree, using the
   evaluator's **Prior verdicts** section as the first pass and spot-checking
   its evidence. Mark a DEF `closed` only with evidence (the archive entry is
   `resolved` with a `- Resolved (` bullet and the item is absent from
   `open.md`). If it still reproduces, carry it forward with refreshed
   evidence. If it no longer reproduces and no fix is visible, keep the id and
   record the check you ran.
3. Add this run's new grooming findings with the next unused `G` ids.
4. Regenerate the header counts from the full ledger.
5. Never renumber, reuse, or delete an id. A prior row stays in the file with
   its status updated.

If the existing deliverable cannot be parsed, stop and report; do not overwrite
it. After the write, run
`.\scripts\check-backlog-audit.ps1 -RequireAllOpen`; it exits 1 listing every
broken invariant. A repeated or scheduled run uses
`.\scripts\backlog-audit.ps1`, which snapshots the write surface, runs the
audit, and restores the snapshot when the guard fails. When the guard passes,
the wrapper commits the allowlisted paths on the audit branch; it never pushes.

## Guardrails

- The agents never edit implementation, tests, specs, baselines, scripts,
  `.claude/`, or `.github/`.
- The write surface is `docs/deferred/backlog-audit.md`,
  `docs/deferred/open.md`, `docs/deferred/archive/*.md`, `docs/deferred.md`,
  and `docs/roadmap.md`. Any other change fails the wrapper.
- The queue is add-only: `scripts/queue-control.ps1 -AddTask` under
  `.local/audit-queue/`. Never modify or remove an existing task. Never queue a
  disputed finding.
- No agent may withdraw or reject a high or medium Priority, or a `closed`
  verdict; only the user decides. The dispute is recorded in the deliverable
  and reminded to the user in the report. It never blocks the task or its queue
  lane.
- Commit `backlog-audit.md` and the ledger edits at the end of the audit
  (Stage 3 step 7); never commit the two snapshots, and never push.
- If the user asks only for a direct comparison of the two documents, stop
  after stage 2 and say so; stage 3 is for actionable verdicts.
