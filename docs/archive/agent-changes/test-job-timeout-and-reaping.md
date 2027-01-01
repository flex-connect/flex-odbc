# Test job timeout and architect reaping

- Status: applied 2026-12-20 (#732, `292d40c3`).
- Scope: `scripts/harness-invocation.ps1`, `scripts/test.ps1`,
  `scripts/queue-runner.ps1`, `DEVELOPMENT.md`,
  `docs/ai-assisted-development.md`, `docs/queue-lanes.md`. Tooling and docs
  only: no `sdk/`, `proto/`, mock, or sample change, and no change to the
  launcher's production timeouts (1 s client connect, 100 ms readiness probe,
  2 s TLS settle, 10 s launch timeout), which are already bounded.
- Why: on 2026-12-16 a hung `cargo test -q -p flex-odbc` kept its lib-test
  binary alive after the architect that spawned it was killed. The binary held
  `target/debug/build/flex-odbc/<hash>/out/flex_odbc-<hash>.exe`, so the next
  gate failed `LNK1104` on two runs. The runner's stage-timeout
  `$proc.Kill($true)` walks live parent links only, so a tool shell whose
  `claude` parent had already exited survived; the lane sandbox denies process
  termination, so the architect could only block.

## Contract

### 1. Per-job test timeout

- `Invoke-Process` in `scripts/harness-invocation.ps1` gains
  `-TimeoutSeconds` (default `0`, meaning unbounded, so every existing caller
  keeps today's behavior) and `-JobName` (default: the log file's base name).
- On expiry it calls `$process.Kill($true)` (the whole tree), waits for exit,
  appends one line to the log file naming the job and the bound, for example
  `[timeout] test-flex-odbc: killed after 900s (process tree)`, and returns
  `124` so the gate fails instead of wedging.
- `Invoke-ParallelJobs` gives every job a bound. `scripts/test.ps1` sets
  package jobs to 900 s and harness tiers to 1200 s; both are more than ten
  times the warm tier (the 2026-12-16 parallel run finished in about two
  minutes), below the CI `Unit tests` job cap (30 minutes), and below the
  40-minute stage timeout. A new `-JobTimeoutSeconds` switch overrides the
  defaults (`0` disables the bound).
- The parallel loop waits in bounded slices (`Wait-Job -Any -Timeout`) and
  never blocks forever: a job past its bound plus a 30 s grace is stopped, its
  name is printed, and it is recorded as a failure (`124`). The in-job
  `Invoke-Process` bound kills the child; the loop bound is the backstop for a
  wedged helper, and the failure line names the job:
  `  <name>  <seconds>s  TIMEOUT (<bound>s)`.

### 2. Architect descendant reaping

- `Invoke-Claude` in `scripts/queue-runner.ps1` puts each `claude -p` process
  in a Windows Job Object created with
  `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` and closes the handle on timeout and on
  normal exit, so every descendant dies even when a tool shell's parent has
  already exited. A failed assignment (an outer job that forbids nesting) is
  logged and does not fail the run; the sweep below is the fallback.
- Before spawning an architect, the lane loop runs a preflight sweep. It stops
  processes whose image name matches `flex_odbc-*` or `flex-odbc-*` and whose
  image path is under `<lane worktree>\target\`, logging each PID and path. It
  never touches a process outside the lane, and no match is a no-op.
- A running lane runner must be restarted to pick up either change.

### 3. Docs

- `DEVELOPMENT.md` documents the per-job test timeout and the fail-fast line.
- `docs/ai-assisted-development.md` documents the Job Object reaping and the
  preflight sweep beside the stage/task timeout bullets.
- `docs/queue-lanes.md` documents the preflight sweep and the restart
  requirement in the orphaned-claim section.

## Acceptance self-tests

1. `.\scripts\test.ps1 -SelfTestJobTimeout` (also run from the normal gate
   build phase) starts a child that writes its PID and sleeps past a 2 s bound,
   and asserts: exit code `124`, the log names the job and the timeout, and the
   child PID is gone.
2. `.\scripts\queue-runner.ps1 -SelfTestProcessReap` asserts: (a) a grandchild
   survives its parent's exit and dies when the job handle closes; (b) the
   sweep stops a `flex_odbc-*` process under a temp lane `target\` and leaves
   an identically named process outside it running; (c) a sweep with no match
   is a no-op.
3. `.\scripts\gate.ps1` is green on the branch.
