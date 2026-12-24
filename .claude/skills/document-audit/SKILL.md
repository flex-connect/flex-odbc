---
name: document-audit
description: Run the three-stage documentation audit (document-cartographer, then document-evaluator, then a bounded reconciliation of at most two counter-rounds), refresh stale docs, and record accepted code issues in docs/architecture/doc-code-audit.md. Use when asked to audit docs against code, find documentation drift, verify README/BUILD/DEVELOPMENT/ADR/rules claims, or re-run the doc-code review.
---

# Document audit

The code and its documents drift in two directions. A **doc-behind** finding
means the code moved and the document is stale: update the document. A
**code-deviation** finding means a normative document (an accepted ADR
decision, `CLAUDE.md`, a `.claude/rules` file, a user-facing contract) says X
and the code does Y: log it as an issue; do not rewrite the document to match
the code. The audit never changes source code, tests, specs, baselines, or
configuration.

Run the three stages in order. The evaluator reads the cartographer's claim
inventory; the reconciliation reads the evaluator's findings. Stage 3 is what
turns two generated snapshots into the tracked deliverable and the doc fixes.

## Stage 1 — document cartographer

Spawn the `document-cartographer` agent with a brief like:

> Refresh `docs/architecture/doc-map.md` against the current tree at
> `<commit>`. Inventory every current-facing document and extract its normative
> claims with doc file:line. Cover every area in your scope. Report gaps and
> open questions.

It writes only `docs/architecture/doc-map.md` (git-ignored), verifies nothing
against code, and does not commit or build.

## Stage 2 — document evaluator

After stage 1 returns, spawn the `document-evaluator` agent. Before it opens
the map, it does the cold-read pass its definition requires; the adjudicated
candidates belong in the review.

> Read `docs/architecture/doc-map.md`, verify every claim in code, and write
> `docs/architecture/doc-review.md`. Classify each finding as doc-behind,
> code-deviation, ambiguous, historical, accurate, or unverified. Cite exact
> file:line. For doc-behind, give the exact doc edit; for code-deviation, give
> the smallest code fix and owning area. Also re-verify every prior finding
> recorded in `docs/architecture/doc-code-audit.md` and report its current
> status in a "Prior findings" section; never drop or renumber an ID.

It writes only `docs/architecture/doc-review.md` (git-ignored). Do not let it
restate the map or propose deferred rewrites.

## Stage 3 — reconciliation and deliverable

`doc-map.md` and `doc-review.md` are git-ignored snapshots. The tracked
deliverable is `docs/architecture/doc-code-audit.md`; it already holds the
2026-12-09/10 D1–D23 audit. Preserve that history and append a new dated round.

1. Send the evaluator's findings back to the cartographer for a counter-round:
   accept, reject, or dispute each with evidence, citing file:line.
2. Allow at most two counter-rounds, the second only for findings still
   disputed after the first. The second round introduces no new findings and
   is a hard stop. The evaluator gets one reply per dispute to defend the
   finding or propose a withdrawal.
3. A high or medium finding is never withdrawn or rejected by an agent. If the
   evaluator proposes withdrawing one, or it is still disputed after the final
   counter-round, keep it as **Disputed — human decision required** with both
   sides' evidence and the exact question for the human. Never queue a
   disputed finding.
4. A low finding may be withdrawn only with new evidence; list the withdrawal
   and who proposed it.
5. Apply the accepted **doc-behind** fixes yourself (this is architect work,
   not an agent output). Edit the document; do not touch code, tests, specs,
   baselines, or config. If the document is under `.claude/` or outside the
   task's `touches`, record the finding and proposed edit in `docs/deferred.md`
   instead — queue tasks cannot write `.claude/`.
6. Write or refresh `docs/architecture/doc-code-audit.md` with:
   - header: date, `main` commit, inputs, and counts (`N carried open, N
     closed this run, N new, N disputed, N historical`, split by doc-behind
     and code issue);
   - **Doc updates applied** table: `ID | Doc file:line | Stale claim | Code
     evidence | Fix applied`;
   - **Code issues (accepted)** table: `ID | Sev | Category | one line |
     owning area`; one section per finding: document claim and file:line, code
     evidence file:line, problem, smallest proposed fix, scope (one reviewable
     PR), status (open/fixed/deferred);
   - **Disputed — human decision required**: one entry per high/medium finding
     the agents could not settle, with both sides' evidence and the exact
     question for the human;
   - **Withdrawn (low, with evidence)**: the finding, the evidence that
     retired it, and who proposed the withdrawal;
   - **Rejected / historical** with the reason;
   - **Not audited** with the reason (dated snapshots, frozen test specs,
     generated baselines);
   - **Suggested order**, ranked by user impact.
7. Commit the deliverable and every doc fix on the current audit branch, with
   a message naming the round and the finding range; do not push. When run
   through `scripts/audit.ps1`, leave the changes uncommitted: the wrapper runs
   the guard first and commits them only when the guard passes.
8. Change no source code. Each accepted code finding maps to one reviewable PR
   through the normal roles, or to a queued task (below).

## Cumulative deliverable (repeated and scheduled runs)

`docs/architecture/doc-code-audit.md` is an append-only ledger of findings, not
a per-run snapshot. A repeated or scheduled run must never overwrite an
unresolved finding.

Before writing it:

1. Read the committed deliverable and collect every finding ID (`D1`, `D2`,
   ...) with its status and evidence.
2. Re-verify every open finding against the current tree, using the
   evaluator's **Prior findings** section as the first pass and spot-checking
   its evidence. Mark it `fixed` only with evidence (the commit, PR, or
   file:line that fixes it). If it still reproduces, carry it forward with
   refreshed file:line evidence. If it no longer reproduces and no fix is
   visible, mark it `not-reproduced` and keep the ID; never drop it.
3. If a finding was queued, check `.local/queue/tasks.json` and the task's PR:
   a `done` or merged task marks the finding `fixed`; a pending or blocked task
   keeps it open with the task id.
4. Add this run's new findings with the next unused IDs.
5. Regenerate the cumulative tables from the full ledger: prior open findings,
   prior fixed findings, and new findings. The header counts `N carried open,
   N closed this run, N new, N disputed`.
6. Never renumber, reuse, or delete an ID. A prior finding's section stays in
   the file with its status updated.

If the existing deliverable cannot be parsed, stop and report; do not overwrite
it. After the write, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/architecture/doc-code-audit.md -Prefix D -BaselineRef HEAD`;
it exits 1 listing every prior ID that disappeared. A repeated or scheduled
run uses `.\scripts\audit.ps1 -Kind document`, which snapshots the deliverable,
runs the audit, and restores the snapshot when the guard fails. When the guard
passes, the wrapper commits the deliverable and the doc edits on the current
branch; it never pushes.

## Queue handoff

Accepted **code** findings are added to the local task queue by default when
the audit runs through `scripts/audit.ps1`; pass `-NoQueue` to print the
commands instead. In an interactive session, do it when the user asks. The
queue is git-ignored `.local/queue/tasks.json`, and a CI run cannot write the
user's queue.

For each accepted code finding:

1. Write one JSON task record under `.local/audit-queue/<id>.json` with a
   unique `id` (for example `audit-<date>-<n>`), `title`, `phase`, `goal`
   (3 lines max: the defect, the owning area, the evidence), `branch`
   (`fix/<slug>` for a defect, `feat/<slug>` for missing behavior), `queue`
   (1 or 2 by file overlap), `touches` (the owning area's repo-relative paths),
   `depends_on: []`, `status: "pending"`, and `stage: "fixture"`.
   Use `stage: "pr_open"` only when the finding already has an open PR.
2. Append it with
   `.\scripts\queue-control.ps1 -AddTask .\.local\audit-queue\<id>.json`.
   `-AddTask` refuses an existing id, a non-pending status, and a branch that
   is not `feat/` or `fix/`.
3. If the queue file does not exist, `-AddTask` creates the default skeleton
   under the queue lock; that is the only supported first create.

Never queue a disputed finding. Doc-behind fixes stay in the audit PR and are
not queued. A code finding that is not a bounded, testable change (a design
question, a cross-cutting rewrite, or an ODBC behavior change) belongs in
`docs/deferred.md` or a GitHub issue, not the queue.

## Triggering

Both audits are local, agent-capable Claude Code skills; there is no CI job.

- Interactive: type `/document-audit` (or `/architecture-audit`), or ask for
  the audit in prose.
- Guarded local run: `.\scripts\audit.ps1 -Kind document` (or `-Kind
  architecture`). It snapshots the deliverable, runs the skill, and restores
  the snapshot if `scripts/check-audit-deliverable.ps1` finds a lost prior
  finding. It adds accepted code findings to the queue by default; `-NoQueue`
  prints the commands instead. When the guard passes it commits the tracked
  deliverable and the doc edits on the current branch; it never pushes. This
  is the form to schedule.
- Non-interactive local without the guard: `claude -p "Use the document-audit
  skill. ..."` with the same permission settings the queue runner uses.
- CI: not wired. A scheduled workflow would need an agent credential
  (`ANTHROPIC_API_KEY` or the Claude Code GitHub App), write permission to
  open a PR, and must be advisory — the audit is non-deterministic and must
  not be a required check. It can upload the deliverable and task JSON as
  artifacts, but it cannot add tasks to a developer's local queue. The
  deterministic docs gate (`scripts/check-docs-export-surface.ps1`, run by
  `scripts/test.ps1`) stays the blocking check.

## Guardrails

- The agents never edit implementation, tests, specs, baselines, or config.
- The architect applies only documentation fixes; never source code.
- Never "fix" a code deviation by rewriting the document to match the code
  unless the document is explicitly superseded. That hides a defect.
- Do not hand-edit `function-baselines.json`, `query-baselines.json`, or
  `test-data/expected/*.csv`.
- Commit the tracked deliverable and the doc fixes at the end of the audit
  (Stage 3 step 7); never commit the two snapshots, and never push.
- If the user asks only for a direct comparison of the two documents, stop
  after stage 2 and say so; stage 3 is for actionable findings.
