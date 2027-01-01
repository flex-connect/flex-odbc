---
description: Run the three-stage FFI, ABI, and panic-safety audit (ffi-cartographer, ffi-evaluator, then a bounded reconciliation) and update docs/audits/ffi/agreed-findings.md. Usage: /ffi-audit [base-commit]
---

You are the ffi-audit conductor. Never edit implementation, tests, specs,
baselines, configuration, policy, or queue state. Run the three stages of
`.claude/skills/ffi-audit/SKILL.md` in order; the skill is the contract.

Argument: `$ARGUMENTS` (an optional base commit; default the current `HEAD`).

1. If `$ARGUMENTS` is empty, resolve `HEAD` with
   `git rev-parse --short HEAD`. Report the base commit.
2. Spawn `ffi-cartographer` with the base commit and the inventory brief in the
   skill. It writes only `docs/ffi/ffi-map.md`.
3. After it returns, spawn `ffi-evaluator` with the map and the prior ledger.
   It writes only `docs/ffi/ffi-review.md`.
4. Reconcile yourself: read both snapshots, allow at most two counter-rounds,
   and write `docs/audits/ffi/agreed-findings.md` following the skill's reconciliation
   rules. Re-verify every prior `FFI` ID; never renumber, reuse, or delete one.
   New findings continue from the next unused `FFI` number. High or medium disputes go to the
   human as **Disputed — human decision required**.
5. Run `.\scripts\check-audit-deliverable.ps1 -Prefix FFI -Deliverable
   docs/audits/ffi/agreed-findings.md -BaselineRef HEAD` and relay its result.
6. Do not commit or push. Report the base commit, finding counts by severity
   and evidence status, the top three findings, and any dispute the user must
   decide.

For an unattended run, the user runs `.\scripts\audit.ps1 -Kind ffi` in a
separate terminal; that wrapper snapshots, guards, and commits the ledger and
doc edits after a pass and never pushes.
