---
id: WFL037-refill-operator-strategy-channel
kind: issue
state: resolved
status_text: resolved (2026-12-29, PR #1096)
title: queue-monitor refill has no operator strategy channel
date: 2026-12-29
track: workflow
priority: medium
effort: S
rationale: the refill pass always runs the same proposer brief, so an operator cannot steer what a drained lane is topped up with without editing the queue or restarting the monitor.
evidence: `scripts/queue-monitor.ps1`, `scripts/queue-proposer.ps1`, `scripts/queue-runner/queue-store.ps1`, `docs/queue-lanes.md`
action: read `.local/queue/refill-strategy.md` beside the queue on every refill pass, pass it to `queue-proposer.ps1 -StrategyPath`, insert it into the proposer prompt as an advisory section, and log its hash in the pass line.
source: operator note (2026-12-29)
updated: 2026-12-30
---

- Evidence: `scripts/queue-monitor.ps1` `Invoke-FeederPass` runs
  `queue-proposer.ps1 -Lane <n> -Count <count>` with a fixed brief; the only
  refill controls are start-time parameters.
- Problem: an operator cannot change what a drained lane is topped up with
  while the monitor is running, short of editing `tasks.json` or restarting
  the monitor with different parameters.
- Smallest proposed fix: read an operator strategy file beside the queue on
  every refill pass, pass it to the proposer as `-StrategyPath`, insert it into
  the prompt as an advisory section, and log its hash in the pass line.
- Scope: `scripts/queue-monitor.ps1`, `scripts/queue-proposer.ps1`,
  `scripts/queue-runner/queue-store.ps1`, `docs/queue-lanes.md`.
- Resolved (2026-12-29, PR #1096): the monitor re-reads `.local/queue/refill-strategy.md`
  on every refill pass and passes it to `queue-proposer.ps1 -StrategyPath`,
  which trims it, caps it at 4000 characters, and inserts an `Operator refill
  strategy` section into the prompt; the lane, count, adds-only, schema, and
  safety rules still bind. The pass line names `strategy <hash>` (first 8 hex
  characters of the SHA-256 of the full trimmed text) when a top-up is
  attempted or a dry run would attempt one, and the proposer's `proposal
  written` line names the same hash or `strategy none`. A missing or blank file
  changes nothing.
- Revised (2026-12-30, branch `fix/queue-monitor-interval`): the monitor no
  longer reads `.local/queue/refill-strategy.md`. The strategy is the
  `-RefillStrategy <text>` prompt argument, resolved once at startup and passed
  to `queue-proposer.ps1 -StrategyText` on every top-up; an edit takes effect
  after the monitor restarts. `queue-proposer.ps1` accepts `-StrategyText` only;
  `-StrategyPath` and the strategy file reader are removed.
