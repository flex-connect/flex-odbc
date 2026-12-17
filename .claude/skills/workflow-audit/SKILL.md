---
name: workflow-audit
description: Run the three-stage workflow audit (workflow-cartographer, then workflow-evaluator, then a bounded reconciliation of at most two counter-rounds) and save docs/workflow/agreed-findings.md. Use when asked to check the queue workflow's code against docs/ai-assisted-development.md, docs/queue-lanes.md, docs/queue-progress.md, CLAUDE.md, and the agent definitions; to map every documented invariant, role, boundary, rule, stage, status, and log mapping to code and a self-test; or to find code-only guards that are undocumented.
---

# Workflow audit

The workflow has two contracts: the human-facing documents
(`docs/ai-assisted-development.md`, `docs/queue-lanes.md`,
`docs/queue-progress.md`, `CLAUDE.md`, and the agent definitions) and the queue
code plus its self-tests (`scripts/queue-runner.ps1`,
`scripts/queue-control.ps1`, `scripts/queue-proposer.ps1`). The audit checks
both directions: every documented rule, boundary, and invariant must have an
implementation and a self-test, and every code guard or behavior must be
documented. The code and its self-tests are the authority; when they disagree
with a document, the disagreement is a finding, not a licence to rewrite either
side during the audit.

The audit is read-only for source. It never edits implementation, tests, specs,
baselines, configuration, policy, or queue state. It produces two git-ignored
snapshots and one tracked cumulative ledger, and it never commits or pushes on
its own.

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into the one tracked deliverable.

## Stage 1 — cartographer

Spawn the `workflow-cartographer` agent with a brief like:

> Refresh `docs/workflow/workflow-map.md` against the current tree at
> `<commit>`. Inventory the documented workflow and map every statement to the
> implementing function(s) and self-test(s) with exact file:line. Also
> inventory code-only guards and behaviors with no doc section, and documented
> statements with no code or test. Report gaps and open questions.

It writes only `docs/workflow/workflow-map.md`, judges nothing, and does not
edit code or commit.

## Stage 2 — evaluator

After stage 1 returns, spawn the `workflow-evaluator` agent. Before it opens
the map, it does the cold-read pass its definition requires; the adjudicated
candidates belong in the review.

> Read `docs/workflow/workflow-map.md`, verify findings in code, and write
> `docs/workflow/workflow-review.md`. Find drift in both directions, verify
> every invariant in `docs/ai-assisted-development.md` §10 and every role
> boundary in §4.1, check the triage table, budgets, refusal conditions, log
> format, and status mapping, and cite exact file:line. Also re-verify every
> prior finding recorded in `docs/workflow/agreed-findings.md` and report its
> current status in a "Prior findings" section; never drop or renumber an ID.

It writes only `docs/workflow/workflow-review.md`. Do not let it restate the
map or propose rewrites outside the repository's normal task flow.

## Stage 3 — reconciliation

`workflow-map.md` and `workflow-review.md` are git-ignored snapshots. The
tracked deliverable is `docs/workflow/agreed-findings.md`; write it yourself
(this is architect work, not an agent output).

1. Send the evaluator's findings back to the cartographer for a counter-round:
   accept, reject, or dispute each finding with evidence, citing file:line.
2. Allow at most two counter-rounds, and the second only for findings still
   disputed after the first. The second round introduces no new findings and is
   a hard stop. The evaluator gets one reply per dispute to defend the finding
   or propose a withdrawal.
3. A high or medium finding is never withdrawn or rejected by an agent. If the
   evaluator proposes withdrawing one, or it is still disputed after the final
   counter-round, keep it as **Disputed — human decision required** with both
   sides' evidence and the exact question for the human. Record it in the
   deliverable and call it out in the architect's report as a decision the user
   must make. Never block the task or its queue lane over a dispute: the task
   finishes normally with that section committed, and the user decides
   afterward.
4. A low finding may be withdrawn only with new evidence, and the withdrawal is
   listed so a human can see it. Never move a disputed high or medium finding
   into the rejected section.
5. Write `docs/workflow/agreed-findings.md` with:
   - header: date, `main` commit, inputs, and counts (`N accepted, N rejected,
     N disputed, N withdrawn`);
   - **Accepted** table: `ID | Sev | Category | one line | owning area`;
   - one section per accepted finding: evidence (file:line), problem, smallest
     proposed fix, scope (one reviewable PR); mark already-resolved findings
     with the branch/PR that fixed them;
   - **Disputed — human decision required**: one entry per high/medium finding
     the agents could not settle, with both sides' evidence and the exact
     question for the human;
   - **Withdrawn (low, with evidence)**: the finding, the evidence that retired
     it, and who proposed the withdrawal;
   - **Rejected (non-actionable)** with the reason;
   - **Accepted by design (not findings)** for deliberate choices;
   - **Suggested order**, ranked by risk to the workflow.
6. Commit `docs/workflow/agreed-findings.md` on the current audit branch, with
   a message naming the round and the finding range; do not push. When run
   through `scripts/audit.ps1`, leave the change uncommitted: the wrapper runs
   the guard first and commits it only when the guard passes.
7. Change no source code, test, spec, baseline, configuration, or queue state.
   Each accepted finding maps to one reviewable PR through the normal roles,
   not to a rewrite in this task.

## Cumulative deliverable (repeated and scheduled runs)

`docs/workflow/agreed-findings.md` is an append-only ledger of `W` findings. A
repeated or scheduled run must merge, not replace.

Before writing it:

1. Read the committed deliverable and collect every finding ID (`W1`, ...) with
   its status and evidence.
2. Re-verify every open finding against the current tree, using the evaluator's
   **Prior findings** section as the first pass and spot-checking its evidence.
   Mark it `fixed` only with evidence (the commit, PR, or file:line that fixes
   it). If it still reproduces, carry it forward with refreshed file:line
   evidence. If it no longer reproduces and no fix is visible, mark it
   `not-reproduced` and keep the ID; never drop it.
3. Add this run's new findings with the next unused IDs.
4. Regenerate the cumulative tables from the full ledger. The header counts
   `N carried open, N closed this run, N new, N disputed`.
5. Never renumber, reuse, or delete an ID. A prior finding's section stays in
   the file with its status updated.

If the existing deliverable cannot be parsed, stop and report; do not overwrite
it. After the write, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/workflow/agreed-findings.md -Prefix W -BaselineRef HEAD`;
it exits 1 listing every prior ID that disappeared. A repeated or scheduled run
uses `.\scripts\audit.ps1 -Kind workflow`, which snapshots the deliverable, runs
the audit, and restores the snapshot when the guard fails. When the guard
passes, the wrapper commits the deliverable on the current branch; it never
pushes.

## Guardrails

- The agents never edit implementation, tests, specs, baselines, configuration,
  policy, or queue state.
- No agent may withdraw or reject a high or medium finding; only the user
  decides. The dispute is recorded in the deliverable and reminded to the user
  in the report. It never blocks the task or its queue lane: the deliverable
  ships with the **Disputed** section and the user resolves it afterward.
- Commit `agreed-findings.md` at the end of the audit (Stage 3 step 6); never
  commit the two snapshots, and never push.
- `.claude/` writes are guarded in queue tasks. If the audit needs an agent
  definition updated, record it in `docs/deferred.md` and leave the edit to an
  interactive session.
- If the user asks only for a direct comparison of the documents and the code,
  stop after stage 2 and say so; stage 3 is for actionable findings.
