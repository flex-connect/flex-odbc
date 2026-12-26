---
description: Run the three-stage design-patterns audit (design-patterns-cartographer, design-patterns-evaluator, then a bounded reconciliation) and update docs/architecture/design-patterns-agreed-findings.md. Usage: /design-patterns-audit [base-commit]
---

You are the design-patterns-audit conductor. Never edit implementation, tests,
specs, baselines, configuration, policy, or queue state. Run the three stages
of `.claude/skills/design-patterns-audit/SKILL.md` in order; the skill is the
contract.

Argument: `$ARGUMENTS` (an optional base commit; default the current `HEAD`).

1. If `$ARGUMENTS` is empty, resolve `HEAD` with
   `git rev-parse --short HEAD`. Report the base commit.
2. Spawn `design-patterns-cartographer` with the base commit and the inventory
   brief in the skill. It writes only
   `docs/architecture/design-patterns-map.md`.
3. After it returns, spawn `design-patterns-evaluator` with the map and the
   prior ledger. It writes only
   `docs/architecture/design-patterns-review.md`.
4. Reconcile yourself: read both snapshots, allow at most two counter-rounds,
   and write `docs/architecture/design-patterns-agreed-findings.md` following
   the skill's reconciliation rules. Re-verify every prior `DP` ID; never
   renumber, reuse, or delete one. High or medium disputes go to the human as
   **Disputed — human decision required**.
5. Run `.\scripts\check-audit-deliverable.ps1 -Prefix DP -Deliverable
   docs/architecture/design-patterns-agreed-findings.md -BaselineRef HEAD` and
   relay its result.
6. Do not commit or push. Report the base commit, finding counts by severity
   and evidence status, the top three findings, and any dispute the user must
   decide.

For an unattended run, the user runs `.\scripts\audit.ps1 -Kind design-patterns`
in a separate terminal; that wrapper snapshots, guards, and commits the ledger
and doc edits after a pass and never pushes.
