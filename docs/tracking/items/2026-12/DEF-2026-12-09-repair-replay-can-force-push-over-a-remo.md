---
id: DEF-2026-12-09-repair-replay-can-force-push-over-a-remo
kind: def
state: resolved
status_text: resolved (2026-12-10, task `7-queue-runner-repair-safe-push`)
title: Repair replay can force-push over a remote-only branch commit
date: 2026-12-09
track: tooling
order: 191
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while splitting the repair push out of the agent
  (`7-queue-runner-repair-push`)
- Observed: the agent replays from the local branch tip, while the runner's
  explicit lease expects the remote tip it recorded after a fetch. When
  `origin/<branch>` was already ahead of the local branch at record time (for
  example a replay pushed by hand from another session), the cherry-pick omits
  the remote-only commit, and the lease still passes because the remote has not
  moved since; the force-push then drops that commit.
- Expected: a repair never discards a commit already on the remote branch.
  Either require the local tip to equal the recorded remote tip before repair,
  or replay from `origin/<branch>` instead of the local tip.
- Needed: a follow-up change to `scripts/queue-runner.ps1` with a self-test.
  Pre-existing — the former plain `--force-with-lease` had the same window — not
  a regression of `7-queue-runner-repair-push`. No driver or wire change.
- Resolved: `Get-RepairReplayPlan` resolves the remote tip after a fetch, records
  the reviewed subjects from it, and the brief replays `origin/main..<remote
  tip>` rather than the local tip; the leased push uses the same remote tip.
  `-SelfTestRepair` builds a throwaway repo where `origin/<branch>` is one
  commit ahead of the local branch and fails unless that remote-only subject
  survives the replay.
