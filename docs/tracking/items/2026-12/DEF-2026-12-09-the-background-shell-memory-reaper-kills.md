---
id: DEF-2026-12-09-the-background-shell-memory-reaper-kills
kind: def
state: resolved
status_text: resolved (2026-12-11 closeout)
title: The background-shell memory reaper kills harness-managed lane runners
date: 2026-12-09
track: tooling
order: 192
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: scheduler, while lane 2 delivered `7-grpc-only-slice3-fixtures` and
  ran slice4's gate
- Observed: Claude Code reported critically low memory and stopped the
  harness-managed lane-2 runner and the state watchers; the lane-1 runner in a
  standalone terminal survived. Physical RAM was not exhausted (about 17 GB
  free of 48 GB); commit charge was 55.2 GB of a 66.5 GB limit, with the page
  file system-managed. Killing the lane-2 runner also killed its in-flight
  `claude -p` task architect, leaving `7-grpc-only-slice4-flip` claimed at
  `implemented` until it was manually unblocked.
- Expected: lane runners stay alive across an IDE restart and do not compete
  with the coordinator's shell for the reaper's attention.
- Needed: run each lane's runner in its own standalone pwsh or Windows Terminal
  window, started outside VS Code and outside the Claude Code session, so it is
  neither a child of the IDE terminal nor a tracked background shell. Set
  `CLAUDE_CODE_DISABLE_BG_SHELL_PRESSURE_REAP=1` at Claude Code startup if the
  reaper fires again; free commit with unused VS Code windows, Edge, Docker's
  WSL VM, or idle agent sessions; serialise the two lanes' heavy gates. Deferred
  until it recurs; no driver or wire change.
- Resolved: `scripts/start-lanes.ps1` starts each lane in its own detached
  `pwsh` window through `Start-Process -WindowStyle Normal` (or a Windows
  Terminal window with `wt.exe -w new`), from a normal terminal, passing the
  absolute shared `-QueuePath`; `-SelfTest` checks the plan without starting
  a process.
  `docs/queue-lanes.md` documents the supported start method, the
  `CLAUDE_CODE_DISABLE_BG_SHELL_PRESSURE_REAP=1` fallback, and the
  `Reset-StaleClaims` recovery for a claim orphaned by a killed architect,
  and the `scripts/queue-runner.ps1` help points at it. No driver, wire, or
  queue-format change.
