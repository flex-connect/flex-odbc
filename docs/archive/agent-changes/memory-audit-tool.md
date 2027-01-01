# Implementation brief: memory audit tool

- Status: applied 2026-12-20 (#706, `83678cfd`); the `memory-audit` skill,
  the `memory-cartographer`/`memory-evaluator` agents, and `scripts/audit.ps1`
  are present.

## Goal

Add an on-demand **memory audit** modeled on the architecture, document,
security, and workflow audits. It must answer two questions with evidence:

1. Does every host allocation and retained object have an owner, a release on
   every path (success, error, cancel, free, disconnect, panic), and a bound?
2. Is any retained memory unbounded, and is there committed instrumentation or
   a test that would catch the next one?

The audit is read-only for source. It never builds, tests, profiles, or runs a
sample; measurement is a queued follow-up. It produces a cumulative findings
ledger with `M` IDs for the operator.

## Read first

- `.claude/skills/architecture-audit/SKILL.md` — the pattern to mirror.
- `.claude/agents/architecture-cartographer.md` and
  `architecture-evaluator.md` — the agent pattern.
- `scripts/audit.ps1` and `scripts/check-audit-deliverable.ps1` — the wrapper
  and cumulative-ledger guard.
- `docs/agent-changes/security-audit-tool.md` and
  `docs/agent-changes/workflow-audit-tool.md` — the two most recent instances.
- `CLAUDE.md` — supported platform, architecture invariants, test tiers, and
  the worktree rule.
- `sdk/src/odbc/handles/`, `sdk/src/odbc/ffi/`, `sdk/src/sidecar.rs`,
  `sdk/src/ipc/`, `sdk/src/session.rs`, `sdk/src/odbc/result_set.rs`,
  `sdk/src/odbc/convert/`, and `sdk/src/oauth/`.

## Files created

- `.claude/skills/memory-audit/SKILL.md`
- `.claude/agents/memory-cartographer.md`
- `.claude/agents/memory-evaluator.md`
- `.claude/commands/memory-audit.md`
- `docs/memory/agreed-findings.md` — tracked, cumulative, `M` finding IDs,
  seeded with zero findings.
- `docs/agent-changes/memory-audit-tool.md` — this brief.

## Files modified

- `scripts/audit.ps1`: add `memory` to `-Kind`; deliverable
  `docs\memory\agreed-findings.md`; prefix `M`; skill `memory-audit`; a
  memory-specific queue paragraph (a `needs-measurement` entry becomes a
  measurement task, never a fix).
- `scripts/check-audit-deliverable.ps1`: accept prefix `M` and add self-test
  cases for preserved, missing, and prefix-scoped IDs.
- `.gitignore`: ignore `docs/memory/memory-map.md` and
  `docs/memory/memory-review.md`.
- `docs/ai-assisted-development.md`: add the audit agents to the role table and
  the source-of-truth map.
- `README.md`: add the memory ledger to the documentation list.

## Why the audit is read-only

The two source proposals for this tool ask for a test or tool run to prove
every finding. The repository cannot do that inside an audit:

- a build or test mutates the shared `target/` tree and the process-global
  `FLEX_ODBC_ODBCINST_ROOT` / `MOCK_SIDECAR_*` environment;
- the workspace is Windows/MSVC only and pinned to stable Rust 1.100.1, so
  Miri, ASan/LSan, heaptrack, `/proc` sampling, and `unixODBC`/`iODBC` are not
  available;
- the ABI tier loads the DLL, so the test process's allocator cannot observe
  DLL allocations;
- a runtime residency claim is exactly the kind of claim the test-first queue
  exists to build and verify.

The audit therefore uses three proof statuses:

- `code-path` — a control-flow claim, with the allocation/retention edge and
  every release or skip edge cited.
- `existing-instrumentation` — a committed test, counter, or script already
  asserts it; cited, not run.
- `needs-measurement` — a runtime claim with an exact command and pass
  threshold; it becomes a measurement task, and a fix task follows only if the
  measurement confirms it.

A high or medium finding is accepted only with `code-path` or
`existing-instrumentation`. A runtime claim is never `code-path`.

## Scope and boundary

In scope: the host `flex_odbc.dll` and its edges — `sdk/src` (handles, FFI,
transport/session, result buffering, conversion, statics), the wire types in
`crates/flex-odbc-proto`, the setup engine in `sdk/src/setup_engine`, and the
instrumentation surfaces in `sdk/abi-tests`, `test-harness`, `scripts`, and
`.github/workflows`.

Out of scope: third-party crate internals (tokio, tonic, rustls, ring, prost);
Windows heap/allocator internals; caller-owned ODBC buffers; the C#/Java/Rust
sidecar sample servers; secret zeroization (security ledger); ownership-layer
design shape (architecture ledger); and performance tuning (throughput,
latency, `cargo bloat`, "stream instead of page"). A candidate already owned by
another ledger is recorded as a cross-reference (`Owned by architecture F<n>` /
`Owned by security S<n>`), not as a duplicate `M` ID.

## Agent definitions

`memory-cartographer` (model: sonnet; tools: Read, Glob, Grep, PowerShell,
Write; writes only `docs/memory/memory-map.md`):

- Inventory six categories: `M-HANDLE`, `M-FFI`, `M-TRANSPORT`, `M-RESULT`,
  `M-CONVERT`, `M-STATIC`.
- For every allocation, retained object, thread, task, channel, and static
  record: `path:line`, owning object, release sites, skip paths (success,
  error, early return, cancel, free, disconnect, panic), lifecycle, bound, and
  existing coverage.
- Record the absent classes explicitly: raw-pointer handoff, handle pointers
  versus tokens, and possible `Arc` cycles.
- Record the instrumentation inventory and the bound sources that make a
  candidate safe (`PAGE_SIZE`, message cap, one request per environment,
  diagnostic ring, cache caps, timeouts).
- Report gaps and open questions. Judge nothing and edit nothing.

`memory-evaluator` (model: opus; tools: Read, Glob, Grep, PowerShell, Write;
writes only `docs/memory/memory-review.md`):

- Read the map and the prior ledger; verify every candidate in code.
- Assign `M` ID, severity, category, and one proof status per finding; cite the
  allocation edge and every release/skip edge or bound.
- A runtime claim carries `Measure:` and `Pass:` and is not run.
- Re-verify every prior `M` ID and report its status; never drop or renumber.
- Deduplicate against the architecture and security ledgers.
- High/medium disputes go to the human as **Disputed — human decision
  required**.

## Skill stages

Mirror `architecture-audit`:

1. **Cartographer** — spawn `memory-cartographer` with the base commit and the
   six-category inventory brief. It writes only the map.
2. **Evaluator** — spawn `memory-evaluator` with the map and the prior ledger.
   It writes only the review.
3. **Reconciliation** — the architect/human session writes
   `docs/memory/agreed-findings.md`:
   - header: date, base commit, inputs, counts, and a `needs-measurement`
     count;
   - Accepted table: `ID | Sev | Category | Proof | one line | owning area`;
   - one section per finding with evidence, proof, `Measure`/`Pass` where
     applicable, problem, smallest fix, scope, and status;
   - Needs measurement, Disputed, Withdrawn, Rejected, Accepted by design, and
     Suggested order;
   - at most two counter-rounds; high/medium disputes always go to the human;
   - no source changes; each proven finding maps to one reviewable PR, and
     each measurement entry to one measurement task.

The ledger is cumulative: read the committed ledger first, re-verify every
prior `M` ID, carry forward unresolved findings with refreshed evidence, add
new IDs, and never renumber/reuse/delete. Run
`.\scripts\check-audit-deliverable.ps1 -Prefix M -SelfTest` and
`.\scripts\audit.ps1 -Kind memory -WhatIf` after the wiring change.

## Deliberately not adopted

These appear in the two source proposals but do not fit this repository:

- Linux/WSL2, `unixODBC`/`iODBC`, heaptrack, ASan/LSan, `/proc` RSS slope, and
  a `memory.yml` nightly job built on them — the workspace is Windows/MSVC
  only.
- Miri and `-Zbuild-std` — the pinned toolchain has no nightly/Miri component,
  and no pure-Rust workspace crate exists (rustls/ring/tonic block it).
- `dhat` on the ABI tier or an absolute `curr_bytes == 0` assertion — the ABI
  test cannot see DLL allocations, and process-lifetime statics mean zero is
  unreachable. A serial repeat-run growth delta on the in-process tier is the
  viable form.
- Dr. Memory, UMDH/gflags, WinDbg `!heap`, and Visual Studio snapshots as audit
  or CI steps — they need debugging-tool infrastructure the repo does not have.
- A `slotmap`/generation-counter registry rewrite, per-statement cancellation
  tasks, Arrow/prefetch queues, and AST/`moka`/`sqlparser` caches — those
  architectures are not in this codebase, and the token registry plus `HY010`
  parent-free rule are deliberate invariants.
- Banning unbounded channels with `disallowed-methods`, `cargo bloat`, and a
  10,000-iteration PR-blocking connect/exec/fetch loop — each needs its own
  transport/perf decision or a smaller budget.
- The reported leak premises (`Box::into_raw` handles, `mem::forget`,
  statement↔connection `Arc` cycles, unbounded gRPC streams) — none exist in
  this repository; handles are integer tokens and the transport is unary.

Those can return as findings or follow-up tasks if a future implementation
introduces the mechanism.

## Guardrails

- Agents never edit source, tests, specs, baselines, configuration, policy, or
  queue state, and never build, test, profile, or run a sample.
- No agent may withdraw or reject a high or medium finding.
- `.claude/` writes are guarded in queue tasks: change the skill and agent
  files interactively, not from a queue lane.
- The audit never changes source. It produces the ledger and a report.

## Verification

- `.\scripts\check-audit-deliverable.ps1 -Prefix M -SelfTest` passes.
- `.\scripts\audit.ps1 -Kind memory -WhatIf` prints the brief and changes
  nothing.
- `git check-ignore -v docs/memory/memory-map.md docs/memory/memory-review.md`
  reports both snapshots ignored.
- `git status --short` shows only the expected files.
- `.\scripts\gate.ps1 -Base origin/main` passes.
- A clean-tree run of `/memory-audit` (or
  `scripts\audit.ps1 -Kind memory -NoQueue`) produces `M` IDs with proof
  statuses and preserves every prior ID.

## Acceptance

- The skill, both agents, the command, the ledger paths, and the wrapper kind
  exist.
- A fresh run produces `docs/memory/agreed-findings.md` with `M` IDs and a
  proof status per finding.
- Every `needs-measurement` entry names an exact command and threshold.
- No source, test, spec, baseline, config, or queue-state change is made by the
  audit.
