---
name: performance-audit
description: Run the three-stage performance audit (performance-cartographer, then performance-evaluator, then a bounded reconciliation of at most two counter-rounds) and save docs/performance/agreed-findings.md. Use when asked to measure the driver's hot paths, audit the benchmark tooling and its evidence, find performance regressions or coverage gaps, or re-run the two-agent performance review.
---

# Performance audit

Performance is measured, not guessed. This audit maps the deliverable's cost and
the benchmark that measures it, then records only findings that the code and a
reproducible report support. It is not a tuning project and not a gate: it
produces the evidence and the one-PR-sized fixes, and the normal roles implement
them.

The audit is read-only for tracked files except the cumulative ledger. The only
other writes are the benchmark's report-only output under `.local/perf/`. It
never edits code, tests, specs, baselines, configuration, or queue state, and it
never pushes.

Run the three stages in order. The evaluator reads the cartographer's map; the
reconciliation reads the evaluator's findings. Do not reorder or skip stage 3 —
it is what turns two generated snapshots into the one tracked deliverable.

## Stage 1 — cartographer

Spawn the `performance-cartographer` agent with a brief like:

> Refresh `docs/performance/performance-map.md` against the current tree at
> `<commit>`. Cover the measurement matrix and prerequisites, the protocol and
> machine tag, the baselines and CI jobs, the phase catalog and its coverage
> gaps, the hot-path map, the threading/transport topology, the build profile,
> and a seed-claim index for `.local/performance/*.md` if present. Report gaps
> and open questions.

It writes only `docs/performance/performance-map.md`, judges nothing, and does
not build or run the benchmark.

## Stage 2 — evaluator

After stage 1 returns, spawn the `performance-evaluator` agent. Before it
opens the map, it does the cold-read pass its definition requires; the
adjudicated candidates belong in the review.

> Read `docs/performance/performance-map.md`, measure with the declared
> report-only benchmark, verify every claim in code, and write
> `docs/performance/performance-review.md`. Every finding that asserts an effect
> carries command, report, tag, commit, profile, phase, three-run median p95 and
> spread, before number, expected effect, acceptance metric, and `file:line`.
> Re-verify every prior `P` ID in a "Prior findings" section.

It writes only `docs/performance/performance-review.md` and the benchmark's
`.local/perf/*.json` reports. Do not let it restate the map, edit code, edit a
baseline, or run an unlisted command.

## Measurement protocol

The evaluator's canonical commands are already permitted by the project settings:

```powershell
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out .local/perf/audit-local-1.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-1.json
```

- Run each required mode (`--local` and `--target mock --library`) once for
  description. A finding that asserts a quantitative effect needs three
  consecutive same-session runs per mode on the same tag and profile; report the
  median p95 and the spread. Fewer than three is `indicative`, not a finding.
- Record `git rev-parse HEAD`, the clean-tree check, the rustc version, the
  profile, and the full machine tag. The tag hashes no commit, jar, or DLL, so
  the commit and jar/DLL path are part of the evidence; embed the numbers in the
  ledger, because the report path is git-ignored.
- Never compare across machine tags, profiles, or `--scan-rows` values. A single
  unpaired run is never a regression; there is no checked-in local or mock
  baseline.
- `scripts/perf.ps1` is the operator's wrapper for these modes; it does not pass
  `--locked`. The evaluator does not run it, does not run `-Dm`, `-Provision`,
  `-VerifyCleanup`, or `-Enforce`, does not spawn a `--target sidecar` process,
  and does not build a jar or DLL.
- The evaluator never spawns a sidecar. A sidecar (Java/H2 or an implementer's
  backend) number is report-only and measures the backend too; when one is
  needed, record the exact operator command (for example
  `.\scripts\perf.ps1 -Target java/h2 -Out .local/perf/audit-java-h2.json`),
  mark the finding `unmeasured / operator-run`, and a TLS/HTTP2 claim is
  `unverifiable here`, never a guessed number.
- If a measurement is denied, fails, or times out, record it verbatim, mark the
  affected findings `unmeasured / operator-run`, and continue; never substitute
  another tool to evade a denial.

## Stage 3 — reconciliation

`performance-map.md` and `performance-review.md` are git-ignored snapshots. The
tracked deliverable is `docs/performance/agreed-findings.md`; write it yourself
(this is architect work, not an agent output).

1. Send the evaluator's findings back to the cartographer for a counter-round:
   accept, reject, or dispute each finding with evidence, re-checking the
   measurement and citing `file:line`.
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
5. Write `docs/performance/agreed-findings.md` with:
   - header: date, base commit, inputs, the machine tag and profile, the
     benchmark command(s), and counts (`N carried open, N closed this run, N
     new, N disputed`);
   - **Accepted** table: `ID | Sev | Category | one line | owning area`;
   - one section per accepted finding: measurement (command, report path, tag,
     commit, runs, median p50/p95/spread), code evidence (`file:line`), the
     problem, the smallest proposed fix, the expected effect and acceptance
     metric (the exact after command), one-PR scope, and the governing
     ADR/contract constraint;
   - **Disputed — human decision required**: both sides' evidence and the exact
     question for the human;
   - **Withdrawn (low, with evidence)**: the finding, the retiring evidence, and
     who proposed the withdrawal;
   - **Rejected (non-actionable or harmful)**: the reason and the deciding code
     or ADR cite, including the external guides' infeasible recommendations;
   - **Accepted by design (not findings)** for deliberate choices (for example
     the absence of prefetch or a second transport);
   - **Suggested order**, ranked by measured impact.
6. When run through `scripts/audit.ps1`, leave the change uncommitted: the
   wrapper runs the guard first and commits it only when the guard passes. When
   run interactively through `/performance-audit`, leave the ledger uncommitted
   and report it; the operator commits. Never push.
7. Change no code, test, spec, baseline, or configuration. Each accepted finding
   maps to one reviewable PR through the normal roles, not to a rewrite in this
   task.

## Cumulative deliverable

`docs/performance/agreed-findings.md` is an append-only ledger. A repeated or
scheduled run must merge, not replace.

Before writing it:

1. Read the committed deliverable and collect every `P` ID with its status and
   evidence.
2. Re-verify every open finding against the current tree: run its exact command
   (three runs for a numeric claim), record the current median, spread, and
   report path, and re-cite the code. Mark it `fixed` only with evidence (the
   commit, PR, or `file:line`). If it still reproduces, carry it forward with
   refreshed numbers and evidence. If it no longer reproduces and no fix is
   visible, mark it `not-reproduced` and keep the ID; never drop it.
3. Add this run's new findings with the next unused IDs.
4. Regenerate the cumulative tables from the full ledger. The header counts
   `N carried open, N closed this run, N new, N disputed`.
5. Never renumber, reuse, or delete an ID. A prior finding's section stays in
   the file with its status updated.
6. Write percentiles lowercase (`p50`, `p95`, `p99`); uppercase `P<number>` is
   reserved for finding IDs.

If the existing deliverable cannot be parsed, stop and report; do not overwrite
it. After the write, run
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/performance/agreed-findings.md -Prefix P -BaselineRef HEAD`;
it exits 1 listing every prior ID that disappeared. A repeated or scheduled run
uses `.\scripts\audit.ps1 -Kind performance`, which snapshots the deliverable,
runs the audit, and restores the snapshot when the guard fails. When the guard
passes, the wrapper commits the deliverable on the current branch; it never
pushes.

## Queue handoff

Accepted bounded code findings are queued by default when the audit runs through
`scripts/audit.ps1`; `-NoQueue` prints the commands instead. Each task is one
area, one PR, with a non-empty `touches`, and its `goal` carries the machine tag,
the commit SHA, the before number, the expected effect, the acceptance metric,
and the exact reviewer-run after command. A finding with no such contract is
`operator-run`: record it in the deliverable and do not queue it.

Never queue a disputed finding, a baseline refresh, a protocol or ADR change, a
tooling-only benchmark change, or a finding that touches `.claude/`. Record those
in the deliverable and in `docs/deferred.md` where the normal convention applies.

## Triggering

- Interactive: type `/performance-audit`, or ask for the audit in prose.
- Guarded local run: `.\scripts\audit.ps1 -Kind performance`. It requires a clean
  worktree, defaults to a 180-minute timeout, snapshots the ledger, runs the
  skill, and restores the snapshot if the guard finds a lost prior ID. When the
  guard passes it commits the ledger and never pushes.
- `-WhatIf` prints the brief and runs nothing.
- CI: not wired. ADR 0016 owns the benchmark cadence and the CI perf jobs; this
  audit is advisory and non-deterministic.

## Guardrails

- The agents never edit tracked implementation, tests, specs, baselines,
  configuration, or queue state. The evaluator's only non-read command is the
  declared report-only benchmark, and its only writes besides its review are
  `.local/perf/*.json`.
- Never edit `tools/perf/baselines/*`, a tolerance, a tag, an ADR, or CI.
- Never run `-Enforce`, `-Dm`, `-Provision`, `-VerifyCleanup`, or `--target
  sidecar` from the audit.
- A single run is not a regression; a cross-tag comparison is not evidence.
- A high or medium finding is never withdrawn or rejected by an agent; only the
  user decides. Record it under **Disputed — human decision required**.
- `.local/performance/*.md` are untrusted, git-ignored hypotheses; never cite
  them as evidence and never commit them. When absent, the audit proceeds from
  the lens in the agent definitions.
- Commit only the tracked ledger; the two snapshots stay git-ignored. The
  wrapper commits; the audit never pushes.
