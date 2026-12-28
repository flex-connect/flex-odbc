---
name: backlog-audit
description: Run the three-stage backlog audit; update the tracking items in docs/tracking/items/.
---

# Backlog audit

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into verdicts on the canonical items.

The deterministic scan (`tools/backlog-dashboard/backlog_scan.py`) runs before
stage 1 and writes `.local/queue/backlog-scan.json`. Read it first: it lists
every open DEF, its linked tasks, and mechanical findings (stale links, missing
archive entries, duplicate ids, stale Detail anchors, roadmap drift). The scan
is evidence, not a verdict.

The canonical store is `docs/tracking/items/<YYYY-MM>/<id>.md`; the model and field
reference are in `docs/tracking/README.md`. `docs/deferred/open.md` and
`docs/deferred/archive/YYYY-MM.md` are generated views — never edit them by
hand.

## Stage 1 — cartographer

Spawn the `backlog-cartographer` agent with a brief like:

> Refresh `docs/deferred/backlog-map.md` against the current tree at
> `<commit>`. Read the scan report, `docs/tracking/items/`,
> `docs/deferred/open.md`, the archive, `docs/roadmap.md`, the queue, and the
> code each item touches. Cover every non-terminal item and every mechanical
> scan finding. Report gaps and open questions.

It writes only `docs/deferred/backlog-map.md`, judges no verdict, and does not
commit or build.

## Stage 2 — evaluator

After stage 1 returns, spawn the `backlog-evaluator` agent. Before it opens the
map, it does the cold-read pass its definition requires; the adjudicated
candidates belong in the review.

> Read `docs/deferred/backlog-map.md` and the scan report, verify every
> non-terminal item against the current code, design, and git history, and
> write `docs/deferred/backlog-review.md`. For each item give a state,
> Priority, Effort, a one-line rationale, and evidence (file:line, commit, PR,
> or archive reference). Also re-verify every prior verdict in
> `docs/tracking/items/` and report its current state in a "Prior verdicts"
> section; never drop or renumber an id.

It writes only `docs/deferred/backlog-review.md`. Do not let it restate the map
or propose rewrites the roadmap has deferred.

## Stage 3 — reconciliation

`backlog-map.md` and `backlog-review.md` are git-ignored snapshots. The tracked
deliverable is the item store `docs/tracking/items/`; write the verdicts
yourself (this is architect work, not an agent output).

1. Send the evaluator's verdicts back to the cartographer for a counter-round:
   accept, reject, or dispute each verdict, Priority, and Effort with evidence,
   citing file:line or a commit.
2. Allow at most two counter-rounds, and the second only for items still
   disputed after the first. The second round introduces no new findings and is
   a hard stop. The evaluator gets one reply per dispute to defend the verdict
   or propose a withdrawal.
3. A high or medium Priority, or a `resolved`/`wontfix` verdict, is never
   withdrawn or rejected by an agent. If the evaluator proposes withdrawing
   one, or it is still disputed after the final counter-round, set the item's
   state to `disputed` with both sides' evidence and the exact question for the
   human in `action`. Call it out in the architect's report as a decision the
   user must make. Never block the task or its queue lane over a dispute: the
   task finishes normally with the item committed, and the user decides
   afterward.
4. A low-Priority verdict may be withdrawn only with new evidence, and the
   withdrawal is listed so a human can see it.
5. Write the verdicts onto the items in `docs/tracking/items/`:
   - `state`: `open`, `pending`, `doing`, `deferred`, `blocked`, `disputed`,
     `accepted`, `resolved`, or `wontfix`.
   - `priority`: `high`, `medium`, or `low`; `effort`: `S`, `M`, or `L`.
     Required for every non-terminal item, with a one-line `rationale`. These
     are coarse buckets; the owner may override them. A contested Priority or
     Effort is a human decision (`disputed`).
   - `evidence`: required for every item; cite file:line, a commit, a PR, or
     the archive entry.
   - `action`: required for every non-terminal item; for `deferred`,
     `accepted`, `blocked`, and `disputed` it is the trigger or the question;
     for an actionable `open` item it names the task.
   - `summary`: the one-line condensed `- Needed:` text for
     `docs/deferred/open.md` when the body's `- Needed:` is longer.
   - `updated`: the audit date.
   - Keep the body's `- Task:` and `- PR:` bullets; they are the durable links.
   - New grooming findings (stale roadmap row, duplicate archive entry, missing
     archive entry, stale Detail anchor, queue hygiene, and so on) become new
     `G<n>` items with `kind: grooming`, the next unused id, and a body with
     `- Evidence:` and `- Smallest action:`.
   - Do not put `|` inside a frontmatter value.
6. Apply the edits the verdicts require, within the write surface only:
   - `resolved` / `wontfix`: set `state`, update `status_text` (for example
     `resolved (<date>, <task>)`), add a `- Resolved (<date>, <task>): <what
     changed>` bullet with evidence to the body, and regenerate the views.
   - actionable `open`: add the task with `scripts/queue-control.ps1 -AddTask`
     (add-only, under `.local/audit-queue/`), then add or update the item's
     `- Task: <id>` bullet to match.
   - `G` findings: fix the roadmap row, archive entry, or Detail anchor when
     the fix is mechanical and inside the write surface; otherwise record the
     action.
   - Run `.\scripts\update-tracking.ps1` to regenerate `docs/tracking/items.csv`,
     `docs/deferred/open.md`, and `docs/deferred/archive/*.md`.
7. Commit the item edits and the regenerated views on the current audit branch,
   with a message naming the round and the counts; do not push. When run
   through `scripts/backlog-audit.ps1`, leave the change uncommitted: the
   wrapper runs the guard first and commits only the allowlisted paths when the
   guard passes.
8. Change no source code. Each accepted code finding maps to one reviewable PR
   through the normal roles, not to a rewrite in this task.

## Cumulative store (repeated and scheduled runs)

`docs/tracking/items/` is cumulative, keyed by DEF id and `G<n>`. A repeated or
scheduled run must merge, not replace.

Before writing:

1. Read the committed items and collect every DEF id and `G<n>` with its state,
   Priority, Effort, and evidence.
2. Re-verify every prior verdict against the current tree, using the
   evaluator's **Prior verdicts** section as the first pass and spot-checking
   its evidence. Mark an item `resolved` only with evidence (the body has a
   `- Resolved (` bullet and the item is absent from `docs/deferred/open.md`).
   If it still reproduces, carry it forward with refreshed evidence. If it no
   longer reproduces and no fix is visible, keep the id and record the check
   you ran.
3. Add this run's new grooming findings with the next unused `G` ids.
4. Never renumber, reuse, or delete an id. A prior item stays in the store with
   its state updated.

If an existing item cannot be parsed, stop and report; do not overwrite it.
After the write, run `.\scripts\check-tracking.ps1 -RequireAllOpen`; it exits 1
listing every broken invariant. A repeated or scheduled run uses
`.\scripts\backlog-audit.ps1`, which snapshots the write surface, runs the
audit, and restores the snapshot when the guard fails. When the guard passes,
the wrapper commits the allowlisted paths on the audit branch; it never pushes.

## Guardrails

- The agents never edit implementation, tests, specs, baselines, scripts,
  `.claude/`, or `.github/`.
- The write surface is `docs/tracking/items/*/*.md`, `docs/tracking/items.csv`,
  `docs/deferred/open.md`, `docs/deferred/archive/*.md`, `docs/deferred.md`,
  and `docs/roadmap.md`. Any other change fails the wrapper.
- The queue is add-only: `scripts/queue-control.ps1 -AddTask` under
  `.local/audit-queue/`. Never modify or remove an existing task. Never queue a
  disputed finding.
- No agent may withdraw or reject a high or medium Priority, or a
  `resolved`/`wontfix` verdict; only the user decides. The dispute is recorded
  on the item and reminded to the user in the report. It never blocks the task
  or its queue lane.
- Commit the item edits and the regenerated views at the end of the audit
  (Stage 3 step 7); never commit the two snapshots, and never push.
- If the user asks only for a direct comparison of the two documents, stop
  after stage 2 and say so; stage 3 is for actionable verdicts.
