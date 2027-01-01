---
name: wire-protocol-audit
description: Run the three-stage wire-protocol compatibility audit; update docs/audits/wire/agreed-findings.md.
---

# Wire-protocol audit

The wire-protocol audit answers one question with evidence: can the v1
protobuf envelope and its gRPC `Sidecar.Call` contract evolve without breaking
an existing host or sidecar? It covers proto field numbers and wire types,
backward and forward compatibility, unknown fields and defaults, capability
negotiation and version pinning, parity across the Rust, C#, and Java server
SDKs and the mock, and drift between the wire rules and the proto.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. It never builds, tests, or runs a sample. It produces two
git-ignored snapshots and one tracked cumulative ledger.

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into the one tracked deliverable.

## Stage 1 — cartographer

Spawn the `wire-protocol-cartographer` agent with a brief like:

> Refresh `docs/wire/wire-map.md` against the current tree at `<commit>`.
> Inventory every proto message, field number, wire type, enum value, and
> reserved range; every capability bit and version pin; every host, server SDK,
> mock, and sample producer/consumer; and every wire rule in
> `.claude/rules/wire-*.md` and the ADRs. Record the code `file:line` for each.
> Report gaps and open questions.

It writes only `docs/wire/wire-map.md`, judges nothing, and does not build,
test, or commit.

## Stage 2 — evaluator

After stage 1 returns, spawn the `wire-protocol-evaluator` agent. Before it
opens the map, it does the cold-read pass its definition requires; the
adjudicated candidates belong in the review.

> Read `docs/wire/wire-map.md`, verify every candidate in code, and write
> `docs/wire/wire-review.md`. Assign `WIR` IDs, severity, category, and one
> evidence status per finding. Cite exact `file:line`. Also re-verify every
> prior finding in `docs/audits/wire/agreed-findings.md` and report its current status
> in a "Prior findings" section; never drop or renumber an ID.

It writes only `docs/wire/wire-review.md`. Do not let it restate the map or
propose a multi-PR rewrite.

## Evidence standard

Every accepted finding carries:

- the exact `file:line` of the proto field, capability bit, version pin, or
  producer/consumer;
- the compatibility direction (old host → new sidecar, new host → old sidecar,
  or both) and the failure mode;
- one evidence status:
  - `code-path` — proven by reading the proto, the host, and the sidecar;
  - `existing-instrumentation` — a committed compatibility check, test, or
    self-test already asserts the property; cite it by name and `file:line`;
  - `unverified` — the claim could not be confirmed from code; it goes under
    "unverified", not under findings.

A deliberate wire choice recorded in an ADR or `.claude/rules/wire-*.md` is
**Accepted by design**, not a finding. Do not propose a second transport
(ADR 0007 decision 6).

## Severity

- **High** — a change that breaks an existing host or sidecar on a normal
  connect/execute/fetch path, or a capability gate that lets an unsupported
  request through.
- **Medium** — a compatibility gap on an error, cancel, auth, or rare path, or
  a server SDK/mock parity gap that hides a host bug.
- **Low** — a documentation drift, a missing reserved range, or a naming
  inconsistency.

## Categories

`V-PROTO` (field numbers, wire types, reserved ranges, enum values),
`V-COMPAT` (backward/forward compatibility, unknown fields, defaults),
`V-CAP` (capability negotiation, version pinning, feature gates),
`V-PARITY` (Rust/C#/Java server SDK and mock parity),
`V-DOC` (wire rules and ADRs versus the proto and code).

## Stage 3 — reconciliation

`wire-map.md` and `wire-review.md` are git-ignored snapshots. The tracked
deliverable is `docs/audits/wire/agreed-findings.md`; write it yourself (this is
architect work, not an agent output).

1. Send the evaluator's findings back to the cartographer for a counter-round:
   accept, reject, or dispute each finding with evidence, citing `file:line`.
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
5. Write `docs/audits/wire/agreed-findings.md` with:
   - header: date, `main` commit, inputs, and counts (`N carried open, N closed
     this run, N new, N disputed`);
   - **Accepted** table: `ID | Sev | Category | Evidence | one line | owning
     area`;
   - one section per accepted finding: evidence (`file:line`), compatibility
     direction, failure mode, problem, smallest proposed fix, scope (one
     reviewable PR), and status (`open`, `fixed` with the commit or PR, or
     `deferred`);
   - **Disputed — human decision required**: both sides' evidence and the exact
     question for the human;
   - **Withdrawn (low, with evidence)**: the finding, the retiring evidence, and
     who proposed the withdrawal;
   - **Rejected (non-actionable)** with the reason;
   - **Accepted by design (not findings)** for deliberate choices;
   - **Suggested order**, ranked by compatibility risk.
6. Commit `docs/audits/wire/agreed-findings.md` on the current audit branch, with a
   message naming the round and the finding range; do not push. When run
   through `scripts/audit.ps1`, leave the change uncommitted: the wrapper runs
   the guard first and commits it only when the guard passes.
7. Change no source code, tests, specs, baselines, configuration, or queue
   state. Each accepted finding maps to one reviewable PR through the normal
   roles.

## Cumulative deliverable (repeated and scheduled runs)

`docs/audits/wire/agreed-findings.md` is an append-only ledger of `WIR` findings. A
repeated or scheduled run must merge, not replace.

Before writing it:

1. Read the committed deliverable and collect every finding ID (`WIR001`, ...) with
   its status and evidence.
2. Re-verify every open finding against the current tree, using the evaluator's
   **Prior findings** section as the first pass and spot-checking its evidence.
   Mark it `fixed` only with evidence (the commit, PR, or `file:line` that fixes
   it). If it still reproduces, carry it forward with refreshed `file:line`
   evidence. If it no longer reproduces and no fix is visible, mark it
   `not-reproduced` and keep the ID; never drop it.
3. Add this run's new findings with the next unused `WIR` number.
4. Regenerate the cumulative tables from the full ledger. The header counts
   `N carried open, N closed this run, N new, N disputed`.
5. Never renumber, reuse, or delete an ID. A prior finding's section stays in
   the file with its status updated.

If the existing deliverable cannot be parsed, stop and report; do not overwrite
it. After the write, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/audits/wire/agreed-findings.md -Prefix WIR -BaselineRef HEAD`;
it exits 1 listing every prior ID that disappeared. A repeated or scheduled
run uses `.\scripts\audit.ps1 -Kind wire-protocol`, which snapshots the
deliverable, runs the audit, and restores the snapshot when the guard fails.
When the guard passes, the wrapper commits the deliverable on the current
branch; it never pushes.

## Queue handoff

Accepted bounded code findings are queued by default when the audit runs
through `scripts/audit.ps1`; `-NoQueue` prints the commands instead. Each task
is one area, one PR, with a non-empty `touches`. Never queue a disputed
finding, a protocol/ADR change, a baseline refresh, or a finding that touches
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
