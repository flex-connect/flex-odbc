---
name: security-audit
description: Run the three-stage security audit; save docs/audits/security/agreed-findings.md.
---

# Security audit

The security policy and the code can drift in two directions, and a dismissed
CodeQL alert can hide a real issue. This audit answers four questions with
evidence:

1. Did we accidentally dismiss a real security issue? Re-review every dismissed
   alert against the standing policy, the dismissal comment, and the code at the
   flagged location.
2. Does the code match the human review document? Compare
   `docs/developer/security-review.md` with the implementation, its comments, and its
   tests, in both directions.
3. Is the resilience surface sound? Check TLS verification and redirects,
   OAuth device-code and loopback URL validation, launch DACL/hash/argv
   checks, server auth order and connection caps, deadline propagation,
   cancellation cleanup, and malformed or oversized wire messages.
4. Does the supply-chain coverage match the policy? Check `deny.toml`, the CI
   `dependency_scan` job, Dependabot, Scorecard, the detached `fuzz/Cargo.lock`,
   and the NuGet and Maven dependency files. The CI job is the deterministic
   gate; the audit checks coverage and policy drift, not a duplicate scan.

The audit is read-only for code and policy. It produces a cumulative findings
ledger; it never fixes, dismisses, or un-dismisses an alert, and it never
pushes.

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into the one tracked deliverable.

## Stage 1 — cartographer

Spawn the `security-cartographer` agent with a brief like:

> Refresh `docs/security/security-map.md` against the current tree at
> `<commit>`. Extract the approved rule/path classes and approval dates from
> `docs/developer/security-review.md`, map their implementation in
> `scripts/queue-runner.ps1`, list every dismissed CodeQL alert with
> `.\scripts\codeql-alerts.ps1 -State dismissed -Format Json`, read the code at
> each dismissed location, and inventory the security, resilience, and
> supply-chain surfaces. Report gaps and open questions.

It writes only `docs/security/security-map.md`, judges no design, and does not
commit, build, or run the closure of any alert.

## Stage 2 — evaluator

After stage 1 returns, spawn the `security-evaluator` agent. Before it opens
the map, it does the cold-read pass its definition requires; the adjudicated
candidates belong in the review.

> Read `docs/security/security-map.md`, verify every dismissed alert and the
> policy table in code, and write `docs/security/security-review.md`. Compare
> the policy with the implementation and self-tests in both directions, apply
> the five-point checklist, the resilience lens, and the supply-chain lens,
> and re-verify every prior finding in `docs/audits/security/agreed-findings.md`. Cite
> exact file:line.

It writes only `docs/security/security-review.md`. Do not let it restate the map
or edit code. Name every dismissed alert by number, including alert #103 when it
appears in the listing; an alert absent from the API result is reported as
absent, never silently dropped.

## Stage 3 — reconciliation

`security-map.md` and `security-review.md` are git-ignored snapshots. The
tracked deliverable is `docs/audits/security/agreed-findings.md`; write it yourself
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
   deliverable and call it out in the architect's report. Never block the task
   or its queue lane over a dispute.
4. A low finding may be withdrawn only with new evidence, and the withdrawal is
   listed so a human can see it. Never move a disputed high or medium finding
   into the rejected section.
5. Write `docs/audits/security/agreed-findings.md` with:
   - header: date, base commit, inputs, and counts (`N accepted, N rejected,
     N disputed, N withdrawn`);
   - **Accepted** table: `ID | Sev | Category | one line | owning area`;
   - one section per accepted finding: evidence (file:line), the problem, the
     smallest proposed fix, and scope (one reviewable PR);
   - **Disputed — human decision required**: both sides' evidence and the exact
     question for the human;
   - **Withdrawn (low, with evidence)**: the finding, the retiring evidence, and
     who proposed the withdrawal;
   - **Rejected (non-actionable)** with the reason;
   - **Accepted by design (not findings)** for deliberate choices;
   - **Suggested order**, ranked by security impact.
6. When run manually, commit the ledger on the current audit branch; never
   push. When run through `scripts/audit.ps1 -Kind security`, leave the change
   uncommitted: the wrapper snapshots the deliverable, guards it, and commits it
   only when the guard passes.
7. Change no source code, tests, specs, baselines, configuration, or policy.
   Each accepted finding maps to one reviewable PR through the normal roles,
   not to a rewrite in this task.

## Cumulative deliverable (repeated and scheduled runs)

`docs/audits/security/agreed-findings.md` is an append-only ledger of findings. A
repeated or scheduled run must merge, not replace. Before writing it:

1. Read the committed deliverable and collect every finding ID (`SEC001`, ...) with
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
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/audits/security/agreed-findings.md -Prefix SEC -BaselineRef HEAD`;
it exits 1 listing every prior ID that disappeared. A repeated or scheduled run
uses `.\scripts\audit.ps1 -Kind security`, which snapshots the deliverable, runs
the audit, and restores the snapshot when the guard fails. When the guard
passes, the wrapper commits the deliverable on the current branch; it never
pushes.

## Guardrails

- The agents never edit implementation, tests, specs, baselines, configuration,
  or policy.
- No agent may dismiss or un-dismiss an alert. This audit produces findings
  only; the runner remains the sole alert mutator.
- A high or medium finding cannot be withdrawn or rejected by an agent; only
  the user decides. Record it under **Disputed — human decision required** and
  call it out in the report.
- `.claude/` writes are guarded in queue tasks. If the audit needs an agent
  definition updated, record it in `docs/tracking/items/<YYYY-MM>/<id>.md` and leave the edit to an
  interactive session.
- The audit never changes source, tests, specs, baselines, configuration, or
  policy. It produces the ledger and a report.
