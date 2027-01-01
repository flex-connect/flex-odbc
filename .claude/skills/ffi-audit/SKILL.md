---
name: ffi-audit
description: Run the three-stage FFI, ABI, and panic-safety audit; update docs/audits/ffi/agreed-findings.md.
---

# FFI, ABI, and panic-safety audit

The FFI audit answers one question with evidence: can any `extern "system"`
export, Win32 callback, raw-pointer conversion, handle cast, or cross-DLL
lifetime edge unwind, dereference invalid memory, corrupt the ABI, or leave a
stale object alive? It covers the host `flex_odbc.dll`, the setup DLL, the
installer custom action, the ABI tests, and the platform/launcher edges.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. It never builds, tests, or runs a sample. It produces two
git-ignored snapshots and one tracked cumulative ledger.

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into the one tracked deliverable.

## Stage 1 — cartographer

Spawn the `ffi-cartographer` agent with a brief like:

> Refresh `docs/ffi/ffi-map.md` against the current tree at `<commit>`. Cover
> every exported symbol and its guard, every `unsafe` block and raw-pointer
> conversion, every handle cast and registry lookup, every `extern "system"`
> callback and window procedure, every ABI type width and calling convention,
> and every module-pin, thread-join, class-registration, and DLL-unload edge.
> Record the code `file:line` for each. Report gaps and open questions.

It writes only `docs/ffi/ffi-map.md`, judges nothing, and does not build, test,
or commit.

## Stage 2 — evaluator

After stage 1 returns, spawn the `ffi-evaluator` agent. Before it opens the
map, it does the cold-read pass its definition requires; the adjudicated
candidates belong in the review.

> Read `docs/ffi/ffi-map.md`, verify every candidate in code, and write
> `docs/ffi/ffi-review.md`. Assign `FFI` IDs, severity, category, and one
> evidence status per finding. Cite exact `file:line`. Also re-verify every
> prior finding in `docs/audits/ffi/agreed-findings.md` and report its current status
> in a "Prior findings" section; never drop or renumber an ID.

It writes only `docs/ffi/ffi-review.md`. Do not let it restate the map or
propose a multi-PR rewrite.

## Evidence standard

Every accepted finding carries:

- the exact `file:line` of the export, callback, `unsafe` block, cast, or
  lifetime edge;
- the trigger (which input, call order, panic, or unload reaches it);
- the consequence (UB, abort, leak, stale handle, ABI mismatch, or crash);
- one evidence status:
  - `code-path` — proven by reading control flow;
  - `existing-instrumentation` — a committed test, self-test, or export-table
    check already asserts the property; cite it by name and `file:line`;
  - `unverified` — the claim could not be confirmed from code; it goes under
    "unverified", not under findings.

A runtime claim that needs a build or a debugger is `unverified` here and
becomes a measurement task only if the user asks for one.

## Severity

- **High** — a reachable unwind across a non-unwind ABI, a use-after-free or
  dangling pointer on a normal path, or an ABI mismatch that corrupts a caller.
- **Medium** — a panic or lifetime gap reachable only through a contract
  violation, a missing guard on a rare path, or a stale object after unload.
- **Low** — a hardening gap, a missing `SAFETY` comment, a formal-UB aliasing
  issue with no current miscompile, or a documentation/export-table drift.

## Categories

`A-PANIC` (panic containment at every export and callback),
`A-PTR` (raw pointer, slice, string, and length validation),
`A-HANDLE` (handle validity, stale tokens, use-after-free, free ordering),
`A-ABI` (type widths, calling conventions, `#[repr(C)]`, export table, `.def`),
`A-LIFE` (module pin, thread join, class registration, `GWLP_USERDATA`, DLL
unload).

## Stage 3 — reconciliation

`ffi-map.md` and `ffi-review.md` are git-ignored snapshots. The tracked
deliverable is `docs/audits/ffi/agreed-findings.md`; write it yourself (this is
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
5. Write `docs/audits/ffi/agreed-findings.md` with:
   - header: date, `main` commit, inputs, and counts (`N carried open, N closed
     this run, N new, N disputed`);
   - **Accepted** table: `ID | Sev | Category | Evidence | one line | owning
     area`;
   - one section per accepted finding: evidence (`file:line`), trigger,
     consequence, problem, smallest proposed fix, scope (one reviewable PR),
     and status (`open`, `fixed` with the commit or PR, or `deferred`);
   - **Disputed — human decision required**: both sides' evidence and the exact
     question for the human;
   - **Withdrawn (low, with evidence)**: the finding, the retiring evidence, and
     who proposed the withdrawal;
   - **Rejected (non-actionable)** with the reason;
   - **Accepted by design (not findings)** for deliberate choices;
   - **Suggested order**, ranked by crash and UB impact.
6. Commit `docs/audits/ffi/agreed-findings.md` on the current audit branch, with a
   message naming the round and the finding range; do not push. When run
   through `scripts/audit.ps1`, leave the change uncommitted: the wrapper runs
   the guard first and commits it only when the guard passes.
7. Change no source code, tests, specs, baselines, configuration, or queue
   state. Each accepted finding maps to one reviewable PR through the normal
   roles.

## Cumulative deliverable (repeated and scheduled runs)

`docs/audits/ffi/agreed-findings.md` is an append-only ledger. It already holds the
2026-12-16 Grok intake as `FFI008`–`FFI013`, `FFI018`–`FFI039`, `CON011`. A repeated or scheduled run must merge,
not replace.

Before writing it:

1. Read the committed deliverable and collect every finding ID (`FFI001`,
   `FFI002`, ...) with its status and evidence.
2. Re-verify every open finding against the current tree, using the evaluator's
   **Prior findings** section as the first pass and spot-checking its evidence.
   Mark it `fixed` only with evidence (the commit, PR, or `file:line` that fixes
   it). If it still reproduces, carry it forward with refreshed `file:line`
   evidence. If it no longer reproduces and no fix is visible, mark it
   `not-reproduced` and keep the ID; never drop it.
3. Add this run's new findings with the next unused `FFI` number.
4. Regenerate the cumulative tables from the full ledger. The header counts
   `N carried open, N closed this run, N new, N disputed`.
5. Never renumber, reuse, or delete an ID. A prior finding's section stays in
   the file with its status updated.

If the existing deliverable cannot be parsed, stop and report; do not overwrite
it. After the write, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/audits/ffi/agreed-findings.md -Prefix FFI -BaselineRef HEAD`;
it exits 1 listing every prior ID that disappeared. A repeated or scheduled
run uses `.\scripts\audit.ps1 -Kind ffi`, which snapshots the deliverable, runs
the audit, and restores the snapshot when the guard fails. When the guard
passes, the wrapper commits the deliverable on the current branch; it never
pushes.

## Queue handoff

Accepted bounded code findings are queued by default when the audit runs
through `scripts/audit.ps1`; `-NoQueue` prints the commands instead. Each task
is one area, one PR, with a non-empty `touches`. Never queue a disputed
finding, an ABI/ADR change, or a finding that touches `.claude/`. Record those
in the deliverable and in `docs/tracking/items/<YYYY-MM>/<id>.md` where the normal convention
applies.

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
