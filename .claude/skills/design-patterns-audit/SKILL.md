---
name: design-patterns-audit
description: Run the three-stage module-level design-patterns audit; update docs/audits/design-patterns/agreed-findings.md.
---

# Design-patterns audit

The design-patterns audit answers one question with evidence: is the
module-level design cohesive, loosely coupled, and idiomatic for this
repository? It zooms in on modules, structs, traits, enums, impl blocks, and
functions — not broad system architecture (the architecture audit owns that)
and not runtime bugs (the compliance, memory, performance, and concurrency
audits own those).

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. It never builds, tests, or runs a sample. It produces two
git-ignored snapshots and one tracked cumulative ledger.

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into the one tracked deliverable.

## Stage 1 — cartographer

Spawn the `design-patterns-cartographer` agent with a brief like:

> Refresh `docs/design-patterns/design-patterns-map.md` against the current tree
> at `<commit>`. Inventory module boundaries, dependency edges and cycles,
> file and function sizes, visibility (`pub` vs `pub(crate)`), state-machine
> ownership, stringly-typed dispatch, error-type consistency, and duplication
> across the host, server SDKs, mock, samples, setup, and tools. Record exact
> `file:line` and the metric for each. Report gaps and open questions.

It writes only `docs/design-patterns/design-patterns-map.md`, judges nothing, and
does not build, test, or commit.

## Stage 2 — evaluator

After stage 1 returns, spawn the `design-patterns-evaluator` agent. Before it
opens the map, it does the cold-read pass its definition requires; the
adjudicated candidates belong in the review.

> Read `docs/design-patterns/design-patterns-map.md`, verify every candidate in
> code, and write `docs/design-patterns/design-patterns-review.md`. Assign `DP`
> IDs, severity, category, and one evidence status per finding. Cite exact
> `file:line` and the metric. Also re-verify every prior finding in
> `docs/audits/design-patterns/agreed-findings.md` and report its current
> status in a "Prior findings" section; never drop or renumber an ID.

It writes only `docs/design-patterns/design-patterns-review.md`. Do not let it
restate the map or propose a multi-PR rewrite.

## Evidence standard

Every accepted finding carries:

- the exact `file:line` and the measured fact (line count, cycle edge,
  visibility declaration, dispatch site, error type);
- the pattern or anti-pattern and why it matters for change cost or
  correctness;
- one evidence status:
  - `code-path` — proven by reading the code and the metric;
  - `existing-instrumentation` — a committed script, lint, or test already
    measures or asserts the property; cite it by name and `file:line`;
  - `unverified` — the claim could not be confirmed from code; it goes under
    "unverified", not under findings.

Do not demand generic OO patterns the repository's conventions do not require.
A deliberate choice recorded in an ADR or rule is **Accepted by design**, not a
finding.

## Severity

- **High** — a structural problem that makes common changes slow or
  error-prone, or that already hides bugs.
- **Medium** — a clear smell with a contained blast radius.
- **Low** — polish, naming drift, or a small duplication.

## Categories

`DP-COHESION` (god modules, long functions, single responsibility),
`DP-COUPLING` (module cycles, layering, leaky abstractions, over-broad
visibility), `DP-STATE` (state-machine cohesion, phases outside the state
enum, checkout/restore), `DP-DISPATCH` (stringly-typed dispatch, primitive
obsession, magic codes), `DP-ERROR` (error-type consistency, panic-as-control-
flow, silent fallbacks), `DP-DOMAIN` (domain logic in the FFI layer,
duplication across tiers and samples).

## Stage 3 — reconciliation

`design-patterns-map.md` and `design-patterns-review.md` are git-ignored
snapshots. The tracked deliverable is
`docs/audits/design-patterns/agreed-findings.md`; write it yourself (this
is architect work, not an agent output).

1. Send the evaluator's findings back to the cartographer for a counter-round:
   accept, reject, or dispute each finding with evidence, citing `file:line`
   and the metric.
2. Allow at most two counter-rounds, and the second only for findings still
   disputed after the first. The second round introduces no new findings and is
   a hard stop. The evaluator gets one reply per dispute to defend the finding
   or propose a withdrawal.
3. A high or medium finding is never withdrawn or rejected by an agent. If the
   evaluator proposes withdrawing one, or it is still disputed after the final
   counter-round, keep it as **Disputed — human decision required** with both
   sides' evidence and the exact question for the human. Never block the task
   or its queue lane over a dispute.
4. A low finding may be withdrawn only with new evidence, and the withdrawal is
   listed so a human can see it. Never move a disputed high or medium finding
   into the rejected section.
5. Write `docs/audits/design-patterns/agreed-findings.md` with:
   - header: date, `main` commit, inputs, and counts (`N carried open, N closed
     this run, N new, N disputed`);
   - **Accepted** table: `ID | Sev | Category | Evidence | one line | owning
     area`;
   - one section per accepted finding: evidence (`file:line` and metric),
     pattern or anti-pattern, problem, smallest proposed fix, scope (one
     reviewable PR), and status (`open`, `fixed` with the commit or PR, or
     `deferred`);
   - **Disputed — human decision required**: both sides' evidence and the exact
     question for the human;
   - **Withdrawn (low, with evidence)**: the finding, the retiring evidence, and
     who proposed the withdrawal;
   - **Rejected (non-actionable)** with the reason;
   - **Accepted by design (not findings)** for deliberate choices;
   - **Suggested order**, ranked by maintainability payoff versus risk.
6. Commit `docs/audits/design-patterns/agreed-findings.md` on the current
   audit branch, with a message naming the round and the finding range; do not
   push. When run through `scripts/audit.ps1`, leave the change uncommitted:
   the wrapper runs the guard first and commits it only when the guard passes.
7. Change no source code, tests, specs, baselines, configuration, or queue
   state. Each accepted finding maps to one reviewable PR through the normal
   roles.

## Cumulative deliverable (repeated and scheduled runs)

`docs/audits/design-patterns/agreed-findings.md` is an append-only ledger
of `DP` findings. A repeated or scheduled run must merge, not replace.

Before writing it:

1. Read the committed deliverable and collect every finding ID (`DP001`, ...)
   with its status and evidence.
2. Re-verify every open finding against the current tree, using the evaluator's
   **Prior findings** section as the first pass and spot-checking its evidence.
   Mark it `fixed` only with evidence (the commit, PR, or `file:line` that fixes
   it). If it still reproduces, carry it forward with refreshed `file:line`
   evidence. If it no longer reproduces and no fix is visible, mark it
   `not-reproduced` and keep the ID; never drop it.
3. Add this run's new findings with the next unused `DP` number.
4. Regenerate the cumulative tables from the full ledger. The header counts
   `N carried open, N closed this run, N new, N disputed`.
5. Never renumber, reuse, or delete an ID. A prior finding's section stays in
   the file with its status updated.

If the existing deliverable cannot be parsed, stop and report; do not overwrite
it. After the write, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/audits/design-patterns/agreed-findings.md -Prefix DP -BaselineRef HEAD`;
it exits 1 listing every prior ID that disappeared. A repeated or scheduled
run uses `.\scripts\audit.ps1 -Kind design-patterns`, which snapshots the
deliverable, runs the audit, and restores the snapshot when the guard fails.
When the guard passes, the wrapper commits the deliverable on the current
branch; it never pushes.

## Queue handoff

Accepted bounded code findings are queued by default when the audit runs
through `scripts/audit.ps1`; `-NoQueue` prints the commands instead. Each task
is one area, one PR, with a non-empty `touches`. Never queue a disputed
finding, a cross-cutting rewrite, an ADR change, or a finding that touches
`.claude/`. Record those in the deliverable and in `docs/tracking/items/<YYYY-MM>/<id>.md` where the
normal convention applies.

## Guardrails

- The agents never edit implementation, tests, specs, baselines, configuration,
  policy, or queue state, and never build, test, or run a sample.
- No agent may withdraw or reject a high or medium finding; only the user
  decides. The dispute is recorded in the deliverable and reminded to the user
  in the report. It never blocks the task or its queue lane.
- Commit `docs/audits/design-patterns/agreed-findings.md` at the end of the audit (Stage 3
  step 6); never commit the two snapshots, and never push.
- `.claude/` writes are guarded in queue tasks. If the audit needs an agent
  definition updated, record it in `docs/tracking/items/<YYYY-MM>/<id>.md` and leave the edit to an
  interactive session.
- If the user asks only for a direct read of the code, stop after stage 2 and
  say so; stage 3 is for actionable findings.
