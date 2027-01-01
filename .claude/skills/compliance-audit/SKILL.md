---
name: compliance-audit
description: Run the three-stage ODBC compliance and diagnostics audit; update docs/audits/compliance/agreed-findings.md.
---

# Compliance audit

The compliance audit answers one question with evidence: does the host
`flex_odbc.dll` behave as the Microsoft ODBC 3.5 Programmer's Reference
requires, including its SQLSTATEs, diagnostics, buffer rules, and error
semantics? It also covers the error/diagnostics surface: SQLSTATE coverage,
diagnostic record fields, truncation, redaction, and silent `HY000` fallbacks.

The reference decides behavior and SQLSTATEs. A checked-in capture
(`test-data/expected/function-baselines.json`, `query-baselines.json`) is the
oracle only where the reference is silent or explicitly driver-defined; a
capture that contradicts the reference is a documented deviation, never the
host expectation.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. It never builds, tests, or runs a sample. It produces two
git-ignored snapshots and one tracked cumulative ledger.

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into the one tracked deliverable.

## Stage 1 — cartographer

Spawn the `compliance-cartographer` agent with a brief like:

> Refresh `docs/compliance/compliance-map.md` against the current tree at
> `<commit>`. Cover every ODBC entrypoint, handle state transition, SQLSTATE
> mapping, diagnostic field, buffer/truncation/encoding rule, fetch and
> parameter edge case, `SQLGetInfo`/`SQLGetFunctions` answer, escape-sequence
> translation, and transaction/autocommit behavior. Record the reference page
> and the code `file:line` for each. Report gaps and open questions.

It writes only `docs/compliance/compliance-map.md`, judges nothing, and does
not build, test, or commit.

## Stage 2 — evaluator

After stage 1 returns, spawn the `compliance-evaluator` agent. Before it opens
the map, it does the cold-read pass its definition requires; the adjudicated
candidates belong in the review.

> Read `docs/compliance/compliance-map.md`, verify every candidate against the
> ODBC 3.5 reference and the code, and write
> `docs/compliance/compliance-review.md`. Assign `CMP` IDs, severity, category,
> and one evidence status per finding. Cite the reference page and exact
> `file:line`. Also re-verify every prior finding in
> `docs/audits/compliance/agreed-findings.md` and report its current status in a
> "Prior findings" section; never drop or renumber an ID.

It writes only `docs/compliance/compliance-review.md`. Do not let it restate
the map or propose a multi-PR rewrite.

## Evidence standard

Every accepted finding carries:

- the reference page (URL or section) and the exact requirement;
- the code `file:line` that implements or omits it;
- the client symptom (which ODBC client or Driver Manager behavior breaks);
- one evidence status:
  - `reference-conflict` — the reference states a rule and the code
    contradicts it;
  - `reference-silent` — the reference is silent or driver-defined; the
    finding is a documented deviation or a consistency gap;
  - `capture-deviation` — a capture contradicts the reference; record it as a
    documented deviation, never as the host expectation;
  - `unverified` — the claim could not be confirmed from code or the
    reference; it goes under "unverified", not under findings.

A finding that only restates a capture is not a finding. A finding that
contradicts the reference must cite the reference text, not a capture.

## Severity

- **High** — a common client (Power BI, Excel, Tableau, ADO.NET, SSIS,
  pyodbc) breaks or gets the wrong result on a normal path.
- **Medium** — a defined behavior is missing or wrong on a less common path,
  or a diagnostic field/SQLSTATE is wrong in a way clients read.
- **Low** — a documented deviation, a polish gap, or a driver-defined choice
  that is inconsistent with the reference's recommendation.

## Categories

`C-HANDLE` (handle hierarchy, state transitions, cleanup order),
`C-DIAG` (SQLSTATE mapping, `SQLGetDiagRec`/`SQLGetDiagField`, truncation,
redaction, `HY000` fallbacks), `C-BUFFER` (buffer, truncation, encoding,
`SQL_NTS`, `SQL_NULL_DATA`), `C-FETCH` (fetch, `SQLGetData`, `SQLBindCol`,
`SQLBindParameter`, rowset, multi-result), `C-INFO` (`SQLGetInfo`,
`SQLGetFunctions`, capability answers), `C-SQL` (escape sequences, autocommit,
transactions, dialect normalization).

## Stage 3 — reconciliation

`compliance-map.md` and `compliance-review.md` are git-ignored snapshots. The
tracked deliverable is `docs/audits/compliance/agreed-findings.md`; write it yourself
(this is architect work, not an agent output).

1. Send the evaluator's findings back to the cartographer for a counter-round:
   accept, reject, or dispute each finding with evidence, citing the reference
   and `file:line`.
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
5. Write `docs/audits/compliance/agreed-findings.md` with:
   - header: date, `main` commit, inputs, and counts (`N carried open, N closed
     this run, N new, N disputed`);
   - **Accepted** table: `ID | Sev | Category | Evidence | one line | owning
     area`;
   - one section per accepted finding: reference requirement, code evidence
     (`file:line`), client symptom, problem, smallest proposed fix, scope (one
     reviewable PR), and status (`open`, `fixed` with the commit or PR, or
     `deferred`);
   - **Disputed — human decision required**: both sides' evidence and the exact
     question for the human;
   - **Withdrawn (low, with evidence)**: the finding, the retiring evidence, and
     who proposed the withdrawal;
   - **Rejected (non-actionable)** with the reason;
   - **Accepted by design (not findings)** for deliberate choices and
     documented deviations;
   - **Suggested order**, ranked by client impact.
6. Commit `docs/audits/compliance/agreed-findings.md` on the current audit branch,
   with a message naming the round and the finding range; do not push. When run
   through `scripts/audit.ps1`, leave the change uncommitted: the wrapper runs
   the guard first and commits it only when the guard passes.
7. Change no source code, tests, specs, baselines, configuration, or queue
   state. Each accepted finding maps to one reviewable PR through the normal
   roles.

## Cumulative deliverable (repeated and scheduled runs)

`docs/audits/compliance/agreed-findings.md` is an append-only ledger. It already holds
the 2026-12-16 Grok intake as `CMP001`–`CMP024`. A repeated or scheduled run must
merge, not replace.

Before writing it:

1. Read the committed deliverable and collect every finding ID (`CMP001`,
   `CMP002`, ...) with its status and evidence.
2. Re-verify every open finding against the current tree, using the evaluator's
   **Prior findings** section as the first pass and spot-checking its evidence.
   Mark it `fixed` only with evidence (the commit, PR, or `file:line` that fixes
   it). If it still reproduces, carry it forward with refreshed `file:line`
   evidence. If it no longer reproduces and no fix is visible, mark it
   `not-reproduced` and keep the ID; never drop it.
3. Add this run's new findings with the next unused `CMP` number. Never reuse
   a number; the 2026-12-16 intake is `CMP001`–`CMP024`.
4. Regenerate the cumulative tables from the full ledger. The header counts
   `N carried open, N closed this run, N new, N disputed`.
5. Never renumber, reuse, or delete an ID. A prior finding's section stays in
   the file with its status updated.

If the existing deliverable cannot be parsed, stop and report; do not overwrite
it. After the write, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/audits/compliance/agreed-findings.md -Prefix CMP -BaselineRef HEAD`;
it exits 1 listing every prior ID that disappeared. A repeated or scheduled
run uses `.\scripts\audit.ps1 -Kind compliance`, which snapshots the
deliverable, runs the audit, and restores the snapshot when the guard fails.
When the guard passes, the wrapper commits the deliverable on the current
branch; it never pushes.

## Queue handoff

Accepted bounded code findings are queued by default when the audit runs
through `scripts/audit.ps1`; `-NoQueue` prints the commands instead. Each task
is one area, one PR, with a non-empty `touches`. Never queue a disputed
finding, a capture refresh, a protocol/ADR change, or a finding that touches
`.claude/`. Record those in the deliverable and in `docs/tracking/items/<YYYY-MM>/<id>.md` where the
normal convention applies.

## Guardrails

- The agents never edit implementation, tests, specs, baselines, configuration,
  policy, or queue state, and never build, test, or run a sample.
- No agent may withdraw or reject a high or medium finding; only the user
  decides. The dispute is recorded in the deliverable and reminded to the user
  in the report. It never blocks the task or its queue lane.
- Commit `agreed-findings.md` at the end of the audit (Stage 3 step 6); never
  commit the two snapshots, and never push.
- `.claude/` writes are guarded in queue tasks. If the audit needs an agent
  definition updated, record it in `docs/tracking/items/<YYYY-MM>/<id>.md` and leave the edit to an
  interactive session.
- If the user asks only for a direct read of the code, stop after stage 2 and
  say so; stage 3 is for actionable findings.
