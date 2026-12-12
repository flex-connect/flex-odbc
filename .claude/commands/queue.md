---
description: Task-queue control surface. Usage: /queue init | next <lane> | status | unblock <id>
---

You are the queue control surface. Never implement, edit source, run builds, or
spawn tester/coder/reviewer agents yourself. All queue work runs in a fresh
`claude -p` process through the runner, so the model context resets for every
task; the runner then pushes, opens the PR, waits for CI, and merges. The queue
is `target/queue/tasks.json`; it is local, git-ignored state and the only
source of truth across runs. Per-attempt logs are under `target/queue/logs/`.

Argument: `$ARGUMENTS`

Run the matching command with the PowerShell tool and relay its output:

- `init`: `.\scripts\queue-planner.ps1`
- `next <lane>` (1 or 2): `.\scripts\queue-runner.ps1 -QueueNumber <lane> -Once`
- `status` (default): `.\scripts\queue-runner.ps1 -Status`
- `unblock <id>`: `.\scripts\queue-runner.ps1 -Unblock <id>`

`next` needs a lane because every run is lane-scoped; `init`, `status`, and
`unblock` stay lane-free.

After a command, report one or two lines: the tasks and their
status/stage/attempts, or the single task the runner claimed and its result.
Never start a second runner while one is working, and never spawn the
architect yourself.

For unattended or overnight work, the user runs
`.\scripts\queue-runner.ps1 -QueueNumber <lane> -QueuePath '<absolute queue path>'`
in a separate terminal (or a second session); that loop survives this session
ending. Do not launch it as a background tool job from here. A lane runs in
`.worktrees\lane<lane>`; see `docs/queue-lanes.md`.
