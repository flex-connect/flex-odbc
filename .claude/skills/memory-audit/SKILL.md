---
name: memory-audit
description: Run the three-stage memory audit (memory-cartographer, then memory-evaluator, then a bounded reconciliation of at most two counter-rounds) and save docs/memory/agreed-findings.md. Use when asked to audit handle/FFI ownership, transport tasks, result buffering, conversions, or static caches for leaks, unbounded growth, or memory high-water; to verify every allocation has a release path and a bound; or to re-run the two-agent memory review.
---

# Memory audit

The memory audit answers two questions with evidence:

1. Does every host allocation and retained object have an owner, a release on
   every path (success, error, cancel, free, disconnect, panic), and a bound?
2. Is any retained memory unbounded, and is there committed instrumentation or
   a test that would catch the next one?

It is not a performance audit. Throughput, latency, allocation
micro-optimization, `cargo bloat`, and "stream instead of page" belong to the
perf work, not this ledger.

The audit is read-only for source. It never builds, tests, profiles, or runs a
sample. That is deliberate: an audit is non-deterministic, a build or test
mutates the shared `target/` and the process-global `FLEX_ODBC_ODBCINST_ROOT` /
`MOCK_SIDECAR_*` environment, and a measurable claim belongs in the test-first
queue. A runtime claim is recorded as a measurement task, never as a proven
leak.

Scope is the host `flex_odbc.dll` and its edges: `sdk/src` (handles, FFI,
transport/session, result buffering, conversion, statics), the wire types in
`crates/flex-odbc-proto`, the setup engine in `sdk/src/setup_engine`, and the
instrumentation surfaces in `sdk/abi-tests`, `test-harness`, `scripts`, and
`.github/workflows`. Out of scope: third-party crate internals (tokio, tonic,
rustls, ring, prost), Windows heap/allocator internals, caller-owned ODBC
buffers (the application owns `SQLGetData`/`SQLBindCol` targets), the C#/Java/
Rust sidecar sample servers, secret zeroization (the security ledger owns it),
ownership-layer design shape (the architecture ledger owns it), and every
Linux-only tool (heaptrack, ASan/LSan, `/proc` sampling) that cannot build this
Windows/MSVC workspace.

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into the one tracked deliverable.

## Stage 1 — cartographer

Spawn the `memory-cartographer` agent with a brief like:

> Refresh `docs/memory/memory-map.md` against the current tree at `<commit>`.
> Cover all six categories and the instrumentation inventory. For every
> allocation, retained object, thread, task, channel, and static, record the
> owning object, the release site(s), the error/early-return/panic paths that
> skip release, the lifecycle, and the bound. Record the classes that are
> absent explicitly (for example, handles are tokens, not `Box::into_raw`).
> Report gaps and open questions.

It writes only `docs/memory/memory-map.md`, judges nothing, and does not build,
test, profile, or commit.

## Stage 2 — evaluator

After stage 1 returns, spawn the `memory-evaluator` agent. Before it opens the
map, it does the cold-read pass its definition requires; the adjudicated
candidates belong in the review.

> Read `docs/memory/memory-map.md`, verify every candidate in code, and write
> `docs/memory/memory-review.md`. Assign `M` IDs, severity, category, and one
> proof status per finding. Cite exact file:line for the allocation edge and
> every release/skip edge or bound. Also re-verify every prior finding in
> `docs/memory/agreed-findings.md` and report its current status in a "Prior
> findings" section; never drop or renumber an ID.

It writes only `docs/memory/memory-review.md`. Do not let it restate the map or
propose a multi-PR rewrite.

## Evidence standard

Every accepted finding carries exactly one proof status:

- **`code-path`** — proven by reading control flow: the allocation/retention
  edge, every release edge, and every error/early-return/panic path that skips
  one are cited. A `code-path` finding states a mechanism, never a measured
  byte count or growth rate.
- **`existing-instrumentation`** — a committed test, self-test, counter, or
  script already asserts the property. Cite it by name and `file:line`; do not
  run it.
- **`needs-measurement`** — the claim is about runtime behavior (residency,
  growth, peak bytes, queue depth, or a race). The finding names the exact
  command to run and the pass threshold. It becomes a measurement task; no fix
  is queued until the measurement runs.

A runtime claim is never `code-path`. A high or medium finding is accepted only
with `code-path` or `existing-instrumentation`; otherwise it is accepted only
as a `needs-measurement` entry and ordered first. Anything the evaluator could
not verify from committed code goes under "unverified" in the review, not under
findings. A rule that makes a candidate safe (for example, `PAGE_SIZE = 100`,
one data request per environment, a bounded diagnostic ring) is recorded under
**Bounded by design (not findings)**, not as a finding.

When a candidate is already owned by another ledger, record it as a
cross-reference — `Owned by architecture F<n>` or `Owned by security S<n>` — and
do not mint a duplicate `M` ID. The memory audit adds a memory-specific claim
only when it supplies a release-path or bound proof the other ledger does not.

## Severity

- **High** — a proven missing release on a normal lifecycle path (every
  connect/query/free cycle leaves memory), a proven unbounded retention with no
  bound, or a proven retention that scales with result size beyond the page.
- **Medium** — a release missing only on an error, cancel, or rare path; a
  bounded but material avoidable retention on a hot path; a cache whose bound
  is byte-unbounded or too large; a missing instrumentation guard that hides a
  whole class of leaks.
- **Low** — a one-time or process-lifetime allocation, a small bounded copy, a
  capacity hint, or a stale lifetime comment. Only when a documented rule or a
  measured hot path backs it.

`needs-measurement` entries are ranked by the impact if the claim is true, but
they are not called leaks until measured.

## Categories

`M-HANDLE` (registry and object lifetime), `M-FFI` (entrypoint buffers and
unwinding), `M-TRANSPORT` (channel, task, session), `M-RESULT` (page, cursor,
fetch, get-data), `M-CONVERT` (encoding and conversion scratch), `M-STATIC`
(process-lifetime caches and globals).

## Stage 3 — reconciliation

`memory-map.md` and `memory-review.md` are git-ignored snapshots. The tracked
deliverable is `docs/memory/agreed-findings.md`; write it yourself (this is
architect work, not an agent output).

1. Send the evaluator's findings back to the cartographer for a counter-round:
   accept, reject, or dispute each finding with evidence, citing file:line.
2. Allow at most two counter-rounds, and the second only for findings still
   disputed after the first. The second round introduces no new findings and is
   a hard stop. The evaluator gets one reply per dispute to defend the finding
   or propose a withdrawal.
3. A high or medium finding is never withdrawn or rejected by an agent. If the
   evaluator proposes withdrawing one, or it is still disputed after the final
   counter-round, keep it as **Disputed — human decision required** with both
   sides' evidence and the exact question for the human. Never block the task
   or its queue lane over a dispute: the task finishes normally with that
   section committed, and the user decides afterward.
4. A low finding may be withdrawn only with new evidence, and the withdrawal is
   listed so a human can see it. Never move a disputed high or medium finding
   into the rejected section.
5. Write `docs/memory/agreed-findings.md` with:
   - header: date, `main` commit, inputs, and counts (`N accepted, N rejected,
     N disputed, N withdrawn`), plus `N needs-measurement`;
   - **Accepted** table: `ID | Sev | Category | Proof | one line | owning
     area`;
   - one section per accepted finding: evidence (allocation and release or
     bound edges as `file:line`), proof status, problem, smallest proposed fix,
     scope (one reviewable PR), and status (`open`, `fixed` with the commit or
     PR, or `deferred`); a `needs-measurement` entry also records `Measure:`
     (the exact command) and `Pass:` (the threshold);
   - **Needs measurement**: every measurement-only entry, ordered first;
   - **Disputed — human decision required**: both sides' evidence and the exact
     question for the human;
   - **Withdrawn (low, with evidence)**: the finding, the retiring evidence, and
     who proposed the withdrawal;
   - **Rejected (non-actionable)** with the reason;
   - **Accepted by design (not findings)** for deliberate choices and
     cross-references to architecture/security IDs;
   - **Suggested order**, ranked by leak and growth impact.
6. Commit `docs/memory/agreed-findings.md` on the current audit branch, with a
   message naming the round and the finding range; do not push. When run
   through `scripts/audit.ps1`, leave the change uncommitted: the wrapper runs
   the guard first and commits it only when the guard passes.
7. Change no source code, tests, specs, baselines, configuration, or queue
   state. Each accepted `code-path`/`existing-instrumentation` finding maps to
   one reviewable PR through the normal roles. Each `needs-measurement` entry
   maps to one measurement task that runs its exact command; a fix task follows
   only if the measurement confirms the claim.

## Cumulative deliverable (repeated and scheduled runs)

`docs/memory/agreed-findings.md` is an append-only ledger of `M` findings. A
repeated or scheduled run must merge, not replace.

Before writing it:

1. Read the committed deliverable and collect every finding ID (`M1`, ...) with
   its status, proof, and evidence.
2. Re-verify every open finding against the current tree, using the evaluator's
   **Prior findings** section as the first pass and spot-checking its evidence.
   Mark it `fixed` only with evidence (the commit, PR, or file:line that fixes
   it). If it still reproduces, carry it forward with refreshed file:line
   evidence. If it no longer reproduces and no fix is visible, mark it
   `not-reproduced` and keep the ID; never drop it.
3. Add this run's new findings with the next unused IDs.
4. Regenerate the cumulative tables from the full ledger. The header counts
   `N carried open, N closed this run, N new, N disputed, N needs-measurement`.
5. Never renumber, reuse, or delete an ID. A prior finding's section stays in
   the file with its status updated.

If the existing deliverable cannot be parsed, stop and report; do not overwrite
it. After the write, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/memory/agreed-findings.md -Prefix M -BaselineRef HEAD`;
it exits 1 listing every prior ID that disappeared. A repeated or scheduled
run uses `.\scripts\audit.ps1 -Kind memory`, which snapshots the deliverable,
runs the audit, and restores the snapshot when the guard fails. When the guard
passes, the wrapper commits the deliverable and doc edits on the current branch;
it never pushes.

## Guardrails

- The agents never edit implementation, tests, specs, baselines, configuration,
  policy, or queue state, and never build, test, profile, or run a sample.
- No agent may withdraw or reject a high or medium finding; only the user
  decides. The dispute is recorded in the deliverable and reminded to the user
  in the report. It never blocks the task or its queue lane.
- Commit `agreed-findings.md` at the end of the audit (Stage 3 step 6); never
  commit the two snapshots, and never push.
- `.claude/` writes are guarded in queue tasks. If the audit needs an agent
  definition updated, record it in `docs/deferred.md` and leave the edit to an
  interactive session.
- If the user asks only for a direct read of the code, stop after stage 2 and
  say so; stage 3 is for actionable findings.
