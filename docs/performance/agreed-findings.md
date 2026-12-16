# Performance audit — agreed findings

Cumulative ledger of performance-audit findings (`P` IDs). The audit maps the
deliverable's hot paths and the benchmark that measures them, then records only
what a reproducible report and a code cite support. It is not a tuning project
and not a gate.

The audit is read-only for tracked files except this ledger. The only other
writes are the benchmark's report-only output under `target/perf/`. It never
edits code, tests, specs, baselines, configuration, or queue state, and it never
pushes. The two stage snapshots (`docs/performance/performance-map.md` and
`docs/performance/performance-review.md`) are git-ignored.

The external tuning guides parked under `target/performance/` are untrusted
candidate hypotheses, not authority. They are never committed, they are absent
on a clean clone, and a claim from them becomes a finding only with code
evidence and a measurement (or an explicit `unmeasured / operator-run` marker).

## Run header

- Status: no rounds recorded yet. The workflow landed on 2026-12-15; the first
  run writes the run header and the `P` findings below.
- Base commit: —
- Inputs: the stage-1 map and stage-2 review, both git-ignored snapshots.
- Measurement: the canonical report-only commands in
  `.claude/skills/performance-audit/SKILL.md`; 30 iterations, 5 warm-up, the
  current machine tag and profile. The tag hashes no commit, jar, or DLL, so
  the run header records the commit and profile.
- Guard: `.\scripts\check-audit-deliverable.ps1 -Deliverable
  docs/performance/agreed-findings.md -Prefix P -BaselineRef HEAD`.

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| — | — | — | No findings recorded yet. | — |

## Finding sections

Each accepted finding records: measurement (command, report path, machine tag,
commit, runs, median p50/p95/spread), code evidence (`file:line`), the problem,
the smallest proposed fix, the expected effect and acceptance metric, one-PR
scope, and the governing ADR/contract constraint.

## Disputed — human decision required

None.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable or harmful)

None recorded yet. The first run lists the external guides' infeasible
recommendations with the code or ADR that rejects each.

## Accepted by design (not findings)

None recorded yet.

## Suggested order

None recorded yet.
