# Queue progress events

`scripts/queue-runner.ps1` starts each task as a fresh `claude -p` process and
can only read that process's stdout when it exits, so a task that runs for an
hour shows nothing until it finishes. Progress is therefore published through
the task record: the architect appends an event after each step, and the
runner's 15-second poll prints every new event with a timestamp.

## Contract

A task record may carry an optional `progress` array. A record without the
field, or with `null`, is valid; the runner treats it as empty and creates the
array on the next claim. The queue's `version` does not change.

Every entry is one object:

```json
{
  "at": "2026-12-06T05:18:27.5814899Z",
  "event": "coder-start",
  "detail": "spawned odbc-coder at stage fixture_committed"
}
```

- `at` is UTC ISO-8601 (`Get-Date -AsUTC -Format o`). The runner stamps the
  printed line with local time.
- `event` is one of the slugs below.
- `detail` is one human-readable line without newlines.

| Event | Written by | When |
|---|---|---|
| `claimed` | runner | the runnable task is claimed for an attempt |
| `tester-start` | architect | right after spawning `odbc-tester` |
| `coder-start` | architect | right after spawning `odbc-coder` |
| `reviewer-start` | architect | right after spawning `odbc-reviewer` |
| `review-fix-start` | architect | right after respawning a coder or reviewer to resolve findings |
| `pr-submitted` | runner | the PR number is known (created or already open) |
| `checks-passed` | runner | every PR check completed successfully |
| `checks-failed` | runner | a check did not pass; `detail` names the failing checks |
| `merged` | runner | the squash merge succeeded |

The architect appends an entry after every stage transition and subagent
spawn, and saves the queue in place with the same temp-file-plus-move pattern
as `Save-Queue`, refreshing `claimed_at` in the same write so the stage
watchdog sees the checkpoint. It writes only this task's record and never
reorders or drops another task's entries.

## Architect snippet

```powershell
$path = 'target\queue\tasks.json'
$queue = Get-Content -Raw -LiteralPath $path | ConvertFrom-Json
$task = $queue.tasks | Where-Object { $_.id -eq '<task-id>' } | Select-Object -First 1
$now = Get-Date -AsUTC -Format o
$entry = [pscustomobject]@{
    at     = $now
    event  = 'coder-start'
    detail = 'spawned odbc-coder at stage fixture_committed'
}
if ($task.PSObject.Properties['progress'] -and $task.progress) {
    $task.progress = @($task.progress) + $entry
} else {
    $task | Add-Member -NotePropertyName progress -NotePropertyValue @($entry) -Force
}
$task.claimed_at = $now
$queue.updated_at = $now
$json = $queue | ConvertTo-Json -Depth 20
$temp = "$path.tmp"
[System.IO.File]::WriteAllText($temp, $json, [System.Text.UTF8Encoding]::new($false))
[System.IO.File]::Move($temp, $path, $true)
```

## Runner behavior

- On claim, the runner appends `claimed` (creating the array if it is absent).
- While `claude -p` runs, `Invoke-Claude` re-reads the queue every 15 seconds
  for the stage watchdog. It also prints each `progress` entry beyond the
  count it saw at start as `[HH:mm:ss] <event> - <detail>` and appends the line
  to the attempt log. A missing or empty array prints nothing.
- Delivery appends and prints `pr-submitted`, `checks-passed` or
  `checks-failed` (with the failing check names), and `merged`.
- `-Status` keeps printing status, stage, attempts, and PR only; it does not
  print history.

## Why the task record and not a separate progress file

One source of truth, no extra file to create or clean, and the runner already
reads the record every 15 seconds for the stage watchdog. `Save-Queue`'s
temp-file-plus-move keeps each read valid while the architect writes.

## Agent files

`.claude/agents/task-architect.md` and `.claude/agents/queue-planner.md` are
harness-guarded, so the runner brief in `scripts/queue-runner.ps1` carries the
instruction to the architect and this file is the contract. The pending agent
file updates are recorded in `docs/deferred.md`.
