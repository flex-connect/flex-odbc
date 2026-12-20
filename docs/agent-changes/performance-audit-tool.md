# Implementation brief: performance audit tool

- Status: applied 2026-12-20 (#709, `c1a517d9`); the `performance-audit`
  skill, the `performance-cartographer`/`performance-evaluator` agents, and
  `scripts/audit.ps1` are present.

## Goal

Add an on-demand **performance audit** modeled on the existing architecture,
document, security, workflow, and memory audits. It must answer three questions
with evidence:

1. What does the deliverable cost, and what does the benchmark actually measure?
2. Which measured hot paths or coverage gaps deserve a fix, and what is the
   smallest one-PR change?
3. Is the measurement itself reproducible and attributed, or can it produce a
   false regression?

The audit is read-only for tracked files except the cumulative ledger. Its one
non-read command is the report-only benchmark, whose only tracked side effect is
none: the reports land under the git-ignored `target/perf/`. It never edits a
baseline, code, test, spec, configuration, or queue state, and it never pushes.

## Read first

- `.claude/skills/architecture-audit/SKILL.md` — the three-stage pattern.
- `.claude/agents/architecture-cartographer.md` and
  `.claude/agents/architecture-evaluator.md` — the agent pattern.
- `scripts/audit.ps1` and `scripts/check-audit-deliverable.ps1` — the wrapper
  and cumulative-ledger guard.
- `docs/adr/0016-performance-benchmarking.md` — the benchmark's modes, metrics,
  machine tag, cadence, and gating stages.
- `tools/perf/` (package `flex-odbc-perf`), `scripts/perf.ps1`, and
  `tools/perf/baselines/java-h2.json` (header only).
- `DEVELOPMENT.md` performance section and `docs/deferred.md` perf entries.
- The hot-path code: `sdk/src/odbc/ffi/`, `handles/`, `convert/`,
  `sdk/src/ipc/`, `sdk/src/sidecar.rs`, and `proto/*.proto`.

## Files to create

- `.claude/skills/performance-audit/SKILL.md`
- `.claude/agents/performance-cartographer.md`
- `.claude/agents/performance-evaluator.md`
- `.claude/commands/performance-audit.md`
- `docs/performance/agreed-findings.md` — tracked, cumulative, `P` finding IDs.
- `docs/performance/performance-map.md` — git-ignored snapshot.
- `docs/performance/performance-review.md` — git-ignored snapshot.

## Files to modify

- `scripts/audit.ps1`: add `performance` to `-Kind`; deliverable
  `docs/performance/agreed-findings.md`; prefix `P`; skill `performance-audit`;
  a 180-minute default; a performance-specific queue line; a post-run path
  allowlist that refuses a baseline, code, or configuration edit.
- `scripts/check-audit-deliverable.ps1`: accept prefix `P`; exclude
  `P50`/`P95`/`P99` from the finding-ID extraction; extend `-SelfTest`.
- `scripts/gate.ps1`: guard the S, W, M, and P ledgers beside D and F.
- `.gitignore`: ignore the two performance snapshots.
- `docs/ai-assisted-development.md`: add the audit roles to the role table and
  the source-of-truth map.
- `README.md` and `DEVELOPMENT.md`: link the ledger and the command.

## Agent definitions

`performance-cartographer` (model: sonnet; tools: Read, Glob, Grep, PowerShell,
Write; writes only `docs/performance/performance-map.md`):

- Measurement matrix: every target/transport, its command, prerequisites,
  duration, and whether it is required, optional, or operator-only.
- Protocol and machine tag: warm-up, iterations, p50/p95/p99, throughput, tag
  fields, profile, mismatch semantics; state that the tag hashes no commit, jar,
  or DLL and that no local or mock baseline is checked in.
- Baseline and CI inventory, including which jobs publish and which gate.
- Phase catalog and coverage gaps (block cursor, LOB chunks, wide tables,
  parameter arrays, catalog scale, connect/TLS).
- Hot-path map and threading/transport topology, with `file:line`.
- Build profile and the `panic = "unwind"` requirement of the FFI guard.
- A seed-claim index for `target/performance/*.md` if present; these are
  untrusted, git-ignored hypotheses, never evidence.
- Report gaps and open questions; do not judge and do not run the benchmark.

`performance-evaluator` (model: opus; tools: Read, Glob, Grep, PowerShell,
Write; writes only `docs/performance/performance-review.md` and the benchmark's
`target/perf/*.json`):

- The narrow exception to the read-only audit rule: run only the declared
  report-only benchmark commands, never `scripts/perf.ps1`, `-Dm`, `-Provision`,
  `-VerifyCleanup`, `-Enforce`, `--target sidecar`, or a jar/DLL build.
- Record the commit, clean tree, rustc, profile, and full machine tag. One run
  is descriptive; a quantitative claim needs three consecutive same-session runs
  per mode on the same tag and profile, with median p95 and spread.
- Evaluate measurement integrity, round trips/batching (respect ADR 0002's
  no-prefetch/no-streaming rule), serialization, fetch/conversion allocations,
  handles/locks/runtime, TLS/HTTP2/channels, build/profile, and benchmark
  coverage.
- Every accepted code finding carries command, report, tag, commit, phase,
  runs, before number, expected effect, acceptance metric, and `file:line`.
  Rejected items are decided by code/ADR cite. An unmeasurable finding carries
  the exact operator command and `unmeasured / operator-run`, no number.
- Re-verify every prior `P` finding and report its status; never drop or
  renumber an ID. High/medium disputes go to the human as **Disputed — human
  decision required**.

## Skill stages

Mirror `architecture-audit`:

1. **Cartographer** — spawn `performance-cartographer` with the base commit. It
   writes only the map.
2. **Evaluator** — spawn `performance-evaluator` with the map and the prior
   ledger. It writes only the review and the report-only benchmark artifacts.
3. **Reconciliation** — the architect/human session writes
   `docs/performance/agreed-findings.md`:
   - header: date, base commit, inputs, machine tag, profile, commands, counts;
   - Accepted table and one section per finding (`P` ID, severity, category,
     measurement, code evidence, problem, smallest fix, expected effect,
     acceptance metric, one-PR scope, constraint);
   - Disputed — human decision required;
   - Withdrawn (low, with new evidence), Rejected (non-actionable or harmful,
     with the deciding code/ADR cite), Accepted by design;
   - Suggested order.
   - At most two counter-rounds; high/medium disputes always go to the human.
   - No source, test, spec, baseline, or configuration changes; each accepted
     finding maps to one reviewable PR.

The ledger is cumulative: read the committed ledger first, re-verify every prior
`P` ID, carry forward unresolved findings with refreshed numbers and evidence,
add new IDs, and never renumber/reuse/delete. Write percentiles lowercase; the
uppercase `P<number>` form is reserved for finding IDs. Run
`.\scripts\check-audit-deliverable.ps1 -Prefix P -Deliverable docs/performance/agreed-findings.md`
after writing. The agent must not commit or push; when run through
`scripts/audit.ps1 -Kind performance`, the wrapper snapshots, guards, and commits
the ledger after a pass.

## Guardrails

- Agents never edit tracked code, tests, specs, baselines, configuration, or
  queue state.
- Never run `-Enforce`, `-Dm`, `-Provision`, `-VerifyCleanup`, or a sidecar
  spawn from the audit; a sidecar number is operator-run and report-only.
- A single run is not a regression; a cross-tag/profile comparison is not
  evidence.
- High/medium findings cannot be withdrawn or rejected by an agent.
- `target/performance/*.md` are untrusted and never committed.
- `.claude/` writes are guarded in queue tasks: create the skill and agent
  files interactively, not from a queue lane.

## Verification

- `.\scripts\check-audit-deliverable.ps1 -Prefix P -SelfTest` passes, including
  the percentile case that fails if the exclusion is removed.
- `.\scripts\audit.ps1 -Kind performance -WhatIf` prints the brief and changes
  nothing.
- `.\scripts\audit.ps1 -Kind performance -TimeoutMinutes 1` on a clean tree
  fails without committing a tracked path outside the ledger allowlist.
- `.\scripts\gate.ps1 -Base origin/main` passes.
- Run the skill on a clean tree; confirm the ledger preserves every prior `P`
  ID and that the evaluator's `git status --porcelain` is empty.

## Acceptance

- The skill, both agents, the command, the ledger paths, and the wrapper kind
  exist.
- A fresh run produces `docs/performance/agreed-findings.md` with `P` IDs and a
  machine-tagged measurement for every numeric claim.
- The guard accepts `P` and ignores `P50`/`P95`/`P99`; the gate checks S, W, and
  P beside D and F.
- No source, test, spec, baseline, or configuration change is made by the audit.
