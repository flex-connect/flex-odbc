---
name: architecture-audit
description: Run the three-stage architecture audit (code-cartographer, then architecture-evaluator, then one reconciliation round) and save docs/architecture/agreed-findings.md. Use when asked to refresh the code map, run the architecture evaluation, audit the codebase for anti-patterns, or re-run the two-agent review.
---

# Architecture audit

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into the one tracked deliverable.

## Stage 1 — cartographer

Spawn the `code-cartographer` agent with a brief like:

> Refresh `docs/architecture/code-map.md` against the current tree at
> `<commit>`. Cover every area in your scope. Report gaps and open questions.

It writes only `docs/architecture/code-map.md`, judges no design, and does not
commit or build.

## Stage 2 — evaluator

After stage 1 returns, spawn the `architecture-evaluator` agent:

> Read `docs/architecture/code-map.md`, verify findings in code, and write
> `docs/architecture/design-review.md`. Evaluate against the project rules
> first, then the anti-pattern list in your definition. Cite exact file:line.

It writes only `docs/architecture/design-review.md`. Do not let it restate the
map or propose deferred rewrites.

## Stage 3 — reconciliation

`code-map.md` and `design-review.md` are git-ignored snapshots. The tracked
deliverable is `docs/architecture/agreed-findings.md`; write it yourself (this
is architect work, not an agent output).

1. Send the evaluator's findings back to the cartographer for a counter-round:
   accept, reject, or dispute each finding with evidence, citing file:line.
2. Allow one counter-round for disputed items; the evaluator may withdraw a
   finding it cannot support. Do not loop past one round.
3. Write `docs/architecture/agreed-findings.md` with:
   - header: date, `main` commit, inputs, and counts (`N accepted, N rejected,
     N disputed`);
   - **Accepted** table: `ID | Sev | Category | one line | owning area`;
   - one section per accepted finding: evidence (file:line), problem, smallest
     proposed fix, scope (one reviewable PR); mark already-resolved findings
     with the branch/PR that fixed them;
   - **Rejected (non-actionable)** with the reason;
   - **Accepted by design (not findings)** for deliberate choices;
   - **Suggested order**, ranked by structural impact.
4. Change no source code. Each accepted finding maps to one reviewable PR
   through the normal roles, not to a rewrite in this task.

## Guardrails

- The agents never edit implementation, tests, specs, baselines, or config.
- Do not commit or push the two snapshots; only `agreed-findings.md` is tracked.
- `.claude/` writes are guarded in queue tasks. If the audit needs an agent
  definition updated, record it in `docs/deferred.md` and leave the edit to an
  interactive session.
- If the user asks only for a direct comparison of the two documents, stop
  after stage 2 and say so; stage 3 is for actionable findings.
