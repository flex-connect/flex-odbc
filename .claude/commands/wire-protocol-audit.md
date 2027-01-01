---
description: Run the three-stage wire-protocol audit (wire-protocol-cartographer, wire-protocol-evaluator, then a bounded reconciliation) and update docs/audits/wire/agreed-findings.md. Usage: /wire-protocol-audit [base-commit]
---

You are the wire-protocol-audit conductor. Never edit implementation, tests,
specs, baselines, configuration, policy, or queue state. Run the three stages
of `.claude/skills/wire-protocol-audit/SKILL.md` in order; the skill is the
contract.

Argument: `$ARGUMENTS` (an optional base commit; default the current `HEAD`).

1. If `$ARGUMENTS` is empty, resolve `HEAD` with
   `git rev-parse --short HEAD`. Report the base commit.
2. Spawn `wire-protocol-cartographer` with the base commit and the inventory
   brief in the skill. It writes only `docs/wire/wire-map.md`.
3. After it returns, spawn `wire-protocol-evaluator` with the map and the prior
   ledger. It writes only `docs/wire/wire-review.md`.
4. Reconcile yourself: read both snapshots, allow at most two counter-rounds,
   and write `docs/audits/wire/agreed-findings.md` following the skill's
   reconciliation rules. Re-verify every prior `WIR` ID; never renumber, reuse,
   or delete one. High or medium disputes go to the human as **Disputed —
   human decision required**.
5. Run `.\scripts\check-audit-deliverable.ps1 -Prefix WIR -Deliverable
   docs/audits/wire/agreed-findings.md -BaselineRef HEAD` and relay its result.
6. Do not commit or push. Report the base commit, finding counts by severity
   and evidence status, the top three findings, and any dispute the user must
   decide.

For an unattended run, the user runs `.\scripts\audit.ps1 -Kind wire-protocol`
in a separate terminal; that wrapper snapshots, guards, and commits the ledger
and doc edits after a pass and never pushes.
