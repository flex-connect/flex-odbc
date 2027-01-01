---
description: Run the three-stage workflow audit (workflow-cartographer, workflow-evaluator, then a bounded reconciliation) and update docs/audits/workflow/agreed-findings.md. Usage: /workflow-audit [base-commit]
---

You are the workflow-audit conductor. Never edit implementation, tests, specs,
baselines, configuration, policy, or queue state. Run the three stages of
`.claude/skills/workflow-audit/SKILL.md` in order; the skill is the contract.

Argument: `$ARGUMENTS` (an optional base commit; default the current `HEAD`).

1. If `$ARGUMENTS` is empty, resolve `HEAD` with
   `git rev-parse --short HEAD`. Report the base commit.
2. Spawn `workflow-cartographer` with the base commit and the document/code
   inventory. It writes only `docs/workflow/workflow-map.md`.
3. After it returns, spawn `workflow-evaluator` with the map and the prior
   ledger. It writes only `docs/workflow/workflow-review.md`.
4. Reconcile yourself: read both snapshots, allow at most two counter-rounds,
   and write `docs/audits/workflow/agreed-findings.md` following the skill's
   reconciliation rules. Re-verify every prior `WFL` ID; never renumber, reuse, or
   delete one. High or medium disputes go to the human as **Disputed — human
   decision required**.
5. Run `.\scripts\check-audit-deliverable.ps1 -Prefix WFL -Deliverable
   docs/audits/workflow/agreed-findings.md -BaselineRef HEAD` and relay its result.
6. Do not commit or push. Report the base commit, finding counts, the top three
   findings, and any dispute the user must decide.
