---
id: WFL040-monitor-poll-and-dashboard-bind
kind: issue
state: resolved
status_text: resolved (2026-12-30, branch fix/queue-monitor-interval)
title: queue-monitor wakes every 60 seconds and re-reads refill-strategy.md on every refill pass; backlog-dashboard wrapper cannot choose its bind host
date: 2026-12-30
track: workflow
priority: medium
effort: S
rationale: a 60-second watch interval runs the repair and refill pass 60 times an hour, the refill strategy is re-read from a local file on every pass instead of being an explicit operator argument, and the backlog-dashboard wrapper always binds the server to loopback with no way to choose the address.
evidence: `scripts/queue-monitor.ps1`, `scripts/queue-proposer.ps1`, `scripts/backlog-dashboard.ps1`, `tools/backlog-dashboard/README.md`, `docs/queue-lanes.md`, `docs/tracking/items/2026-12/WFL037-refill-operator-strategy-channel.md`
action: default the watch interval to 600 seconds, replace the `.local/queue/refill-strategy.md` read with a `-RefillStrategy` prompt argument resolved once at startup and passed to `queue-proposer.ps1 -StrategyText`, and add `-BindHost` to `scripts/backlog-dashboard.ps1`.
source: operator note (2026-12-30)
updated: 2026-12-30
---

- Function: workflow
- Found by: operator note (2026-12-30)
- Observed: `scripts/queue-monitor.ps1` defaulted `-IntervalSeconds` to `60`, and
  `Invoke-FeederPass` re-read `.local/queue/refill-strategy.md` on every refill
  pass and passed it to `queue-proposer.ps1 -StrategyPath` (W37).
- Expected: the monitor wakes every 10 minutes by default, and the refill
  strategy is an explicit `-RefillStrategy <text>` prompt argument resolved once
  at startup, with no file read from `.local/queue`.
- Needed: change the default interval to `600`; add `-RefillStrategy` and
  `-StrategyText`; resolve the strategy once in `Invoke-MonitorMain`; add
  `-BindHost` to the backlog-dashboard wrapper; update docs and self-tests.
- Resolved (2026-12-30, branch `fix/queue-monitor-interval`):
  `-IntervalSeconds` defaults to `600`. `queue-monitor.ps1` takes
  `-RefillStrategy <text>`, resolves it once at startup, and passes it to
  `queue-proposer.ps1 -StrategyText` on every top-up; the
  `.local/queue/refill-strategy.md` read path is removed. `queue-proposer.ps1`
  accepts `-StrategyText` only (no strategy file is read), trims it, caps it at
  4000 characters, and logs `strategy <hash>` or `strategy none`.
  `scripts/backlog-dashboard.ps1` takes `-BindHost <addr>` (default `0.0.0.0`,
  all interfaces; `127.0.0.1` for loopback only) and passes it to
  `server.py --host`; the health probe and browser URL use the bound address
  (loopback for a wildcard bind). `docs/queue-lanes.md`,
  `tools/backlog-dashboard/README.md`, and W37 are updated.
