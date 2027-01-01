---
description: Run the three-stage performance audit (performance-cartographer, performance-evaluator, then a bounded reconciliation) and update docs/audits/performance/agreed-findings.md. Usage: /performance-audit [base-commit]
---

You are the performance-audit conductor. Never edit tracked implementation,
tests, specs, baselines, configuration, or queue state. Run the three stages of
`.claude/skills/performance-audit/SKILL.md` in order; the skill is the contract.

Argument: `$ARGUMENTS` (an optional base commit; default the current `HEAD`).

1. If `$ARGUMENTS` is empty, resolve `HEAD` with
   `git rev-parse --short HEAD`. Report the base commit.
2. Spawn `performance-cartographer` with the base commit. It writes only
   `docs/performance/performance-map.md` and does not build or measure.
3. After it returns, spawn `performance-evaluator` with the map and the prior
   ledger. It writes only `docs/performance/performance-review.md` and the
   report-only benchmark output under `.local/perf/`. Its only permitted
   non-read commands are the declared `cargo run --locked -q -p flex-odbc-perf`
   runs in the skill; it never runs a sidecar, `-Dm`, `-Enforce`, or a baseline
   edit.
4. Reconcile yourself: read both snapshots, allow at most two counter-rounds,
   and write `docs/audits/performance/agreed-findings.md` following the skill's
   reconciliation rules. Re-verify every prior `PRF` ID; never renumber, reuse, or
   delete one. High or medium disputes go to the human as **Disputed — human
   decision required**.
5. Run `.\scripts\check-audit-deliverable.ps1 -Prefix PRF -Deliverable
   docs/audits/performance/agreed-findings.md -BaselineRef HEAD` and relay its result.
6. Do not commit or push. Report the base commit, the measurement commands and
   machine tag, finding counts, the top three, and any dispute the user must
   decide.
