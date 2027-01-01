---
description: Task-queue control surface. Usage: /queue init | next <lane> | status | monitor | unblock <id> | ready <id>
---

You are the queue control surface. Never implement, edit source, run builds, or
spawn tester/coder/reviewer agents yourself. All queue work runs in a fresh
`claude -p` process through the runner, so the model context resets for every
task; the runner then pushes, opens the PR, waits for CI, and merges. The queue
is `.local/queue/tasks.json`; it is local, git-ignored state and the only
source of truth across runs. Planning is proposal-only:
`scripts/queue-proposer.ps1` reads the queue without a lock and writes a
proposal; `scripts/queue-control.ps1` applies it and owns every other mutation
and checkpoint. The runner only runs lanes and reports. Per-attempt logs are
under `.local/queue/logs/`.

Argument: `$ARGUMENTS`

Run the matching command with the PowerShell tool and relay its output:

- `init`: `.\scripts\queue-proposer.ps1`, then apply the printed proposal with
  `.\scripts\queue-control.ps1 -ApplyProposal <proposal>`
- `next <lane>` (1 or 2): `.\scripts\queue-runner.ps1 -QueueNumber <lane> -Once`
- `status` (default): `.\scripts\queue-runner.ps1 -Status`
- `monitor`: `.\scripts\queue-monitor.ps1 -Once` — one pass over both lanes:
  repair settled blocked tasks and top up drained lanes
- `unblock <id>`: `.\scripts\queue-control.ps1 -Unblock <id>`
- `ready <id>`: `.\scripts\queue-control.ps1 -MarkReady <id>` — after an
  operator fixed the branch outside the queue, resume delivery from the marker
  (the runner watches the GitHub checks and merges)

`next` needs a lane because every run is lane-scoped; `init`, `status`, and
`unblock` stay lane-free. The proposer reads the live queue without a lock and
never writes it; queue-control applies the proposal under the lock.

After a command, report one or two lines: the tasks and their
status/stage/attempts, or the single task the runner claimed and its result.
Never start a second runner while one is working, and never spawn the
architect yourself.

For unattended or overnight work, the user runs
`.\scripts\queue-runner.ps1 -QueueNumber <lane> -QueuePath '<absolute queue path>'`
in a separate terminal (or a second session); that loop survives this session
ending. Do not launch it as a background tool job from here. A lane runs in
`.worktrees\lane<lane>`; see `docs/developer/queue-lanes.md`.
