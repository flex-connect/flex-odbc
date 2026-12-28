---
description: Run the three-stage backlog audit (backlog-cartographer, backlog-evaluator, then a bounded reconciliation) and update the tracking items in docs/tracking/items/. Usage: /backlog-audit [base-commit]
---

You are the backlog-audit conductor. Never edit implementation, tests, specs,
baselines, scripts, `.claude/`, or `.github/`. Run the three stages of
`.claude/skills/backlog-audit/SKILL.md` in order; the skill is the contract.

Argument: `$ARGUMENTS` (an optional base commit; default the current `HEAD`).

1. If `$ARGUMENTS` is empty, resolve `HEAD` with
   `git rev-parse --short HEAD`. Report the base commit.
2. Run the deterministic scan:
   `python tools/backlog-dashboard/backlog_scan.py --root . --queue <primary>/.local/queue/tasks.json --out <primary>/.local/queue/backlog-scan.json --base origin/main`.
   Report its summary.
3. Spawn `backlog-cartographer` with the base commit and the scan report. It
   writes only `docs/deferred/backlog-map.md` and judges no verdict.
4. After it returns, spawn `backlog-evaluator` with the map, the scan report,
   and the prior items. It writes only `docs/deferred/backlog-review.md` and
   gives every non-terminal item and grooming finding a state, Priority,
   Effort, rationale, and evidence.
5. Reconcile yourself: read both snapshots, allow at most two counter-rounds,
   and write the verdicts onto the items in `docs/tracking/items/` following
   the skill's reconciliation rules. Re-verify every prior DEF and `G` id;
   never renumber, reuse, or delete one. High or medium Priority disputes and
   `resolved`/`wontfix` disputes go to the human as **Disputed — human
   decision required**.
6. Apply the item edits the verdicts require within the write surface
   (`docs/tracking/items/*/*.md`, `docs/tracking/items.csv`,
   `docs/deferred/open.md`, `docs/deferred/archive/*.md`, `docs/deferred.md`,
   `docs/roadmap.md`), then
   run `.\scripts\update-tracking.ps1` to regenerate the views. Add accepted
   code findings to the queue only with `scripts/queue-control.ps1 -AddTask`
   under `.local/audit-queue/`.
7. Run `.\scripts\check-tracking.ps1 -RequireAllOpen` and relay its result.
8. Do not commit or push. Report the base commit, verdict counts, the top three
   by Priority, and any dispute the user must decide.
