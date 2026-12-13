# AI-assisted development in flex-odbc

*A human-directed, spec-first workflow for building a native ODBC driver with
multiple Claude agents.*

This page explains how AI is used in this repository: the roles, the queue, the
gates, the safety rules, and what a new contributor should do. It is written
for two audiences. If you are joining the project, read it as an operating
guide. If you are reviewing my work, the closing section summarizes the
engineering this workflow represents.

The short version: I do not ask one model to "build the driver." I run a small
organization of narrowly scoped agents against a durable task queue, a captured
test oracle, and a gate that decides whether anything ships. The model supplies
speed and breadth. The process supplies memory, verification, and boundaries.

## 1. Why the naive approach fails

ODBC is a specification-heavy C ABI. A single function can hinge on a
SQLSTATE, a `BufferLength` unit, a null-pointer rule, or the order in which two
calls are legal. The driver currently exports 92 entrypoints, 30 of them wide
`SQL...W` forms, and each one has its own returns table and diagnostic rules.

Three properties of the domain break a single-context, single-agent approach:

- **Context.** The reference pages, baselines, specs, and code for 92 functions
  do not fit in one window. A model that loses the spec starts guessing.
- **Ground truth.** The Microsoft ODBC Programmer's Reference decides behavior;
  a SQL Server capture decides only where the reference is silent or explicitly
  leaves the behavior driver-defined. A plausible guess is not an expectation.
- **Trust.** Generated code can look right and be subtly wrong at an FFI
  boundary. Review has to be independent of the author and anchored to the same
  reference.

The workflow below is the response to those three problems. Everything in it
exists to make the model's work checkable.

## 2. Operating principles

1. **Specification before implementation.** A function is not coded until a
   tester has fetched the reference page, recorded a verbatim digest of the
   returns and SQLSTATE rules, and frozen a spec. Where a capture is
   authoritative, the capture is in the fixture commit too.
2. **The reference outranks the capture, and both outrank the model.** A
   capture that contradicts the reference is recorded as a documented
   deviation, never quietly adopted as the host expectation.
3. **One function, one task, one branch, one pull request.** Small units keep
   review honest and make a failure cheap to discard.
4. **Roles beat a generalist.** The agent that writes the test does not write
   the implementation. The agent that writes the implementation does not write
   the expectation. The reviewer is read-only.
5. **The queue is the memory.** Chat context is disposable. Durable state
   lives in a queue file, checkpointed at every stage, so a task survives a
   process crash, a timeout, or a context reset.
6. **Gates over trust.** Formatting, lints, the full test suite, the golden
   replay and query tiers, the export table, and an independent review all
   have to pass before a task is marked reviewed.
7. **The human owns judgment.** Architecture, ADRs, guarded invariants,
   reference-versus-capture conflicts, and scope changes are mine. The agents
   execute inside the lanes I define.

## 3. Who does what

The project defines nine agents in `.claude/agents/`. Each has a narrow tool
surface and a written boundary.

| Role | Responsibility | May it edit implementation? |
|---|---|---|
| Scheduler (main session) | Reads the roadmap, chooses the next work, runs the queue proposer, applies its proposal through queue control, runs the queue runner, relays results. | No |
| `queue-proposer` | Turns the roadmap ledger, deferred log, and phase specs into an ordered proposal of add/update/remove operations; never writes the live queue. | No |
| `task-architect` | Owns exactly one queued task end to end. Runs the tester, coder, and reviewer in order, commits the fixture and the implementation, records stages. | No (with one explicit, reported exception for a one-line fallout fix) |
| `odbc-tester` | Fetches the reference, writes the verbatim digest and spec, adds SQL Server baseline scenarios, captures, and writes the replay spec. | No |
| `odbc-coder` | Implements the function and its tests against the frozen spec and baselines. | Yes |
| `odbc-reviewer` | Reviews the diff for correctness, wire neutrality, test-first compliance, and reference conformance. Read-only, and fetches the reference independently. | No |
| `code-cartographer` / `architecture-evaluator` | Periodic architecture audit: inventory the code, evaluate anti-patterns, reconcile into one tracked findings file. | No |

Two conventions make the cast work:

- **Fresh context per task.** The queue runner starts a new `claude -p`
  process for each task. The architect's memory is the queue record and the
  repository, not a long conversation. This is deliberate: a new context cannot
  be anchored on a previous task's assumption.
- **No grand-subagents.** The task architect spawns only the tester, coder, and
  reviewer. Depth stops there. Fan-out beyond that is reserved for read-only
  review or genuinely independent functions on separate worktrees.

## 4. The pipeline

```
roadmap / deferred log
        |
        v
  queue-proposer -> target/queue/proposals/*.json  (proposal, no lock)
        |
        v
  queue-control  -> target/queue/tasks.json  (durable, git-ignored)
        |
        v
  lane runner  ->  fresh task-architect process per task
        |
        |-- odbc-tester: reference digest + spec + capture
        |        -> fixture commit  (frozen)
        |-- odbc-coder: implementation + tests
        |-- odbc-reviewer: independent review + gate
        |
        v
  stage: reviewed
        |
        v
  runner (not a model): push branch, open PR, wait for checks,
  squash-merge, record PR URL
```

The last line matters. The architect stops at `reviewed`. A model does not
push, merge, or approve its own work. The runner performs the mechanical
delivery from the user's shell, where the repository permissions already
apply.

Stage ladder for one task:

| Stage | Meaning |
|---|---|
| `fixture` | Spec work in progress; no implementation yet. |
| `fixture_committed` | Spec and baselines are frozen. Implementation may start. |
| `implemented` | Code and tests committed; review starting. |
| `reviewed` | Review findings resolved or explicitly deferred; gate is green. |
| `pr_open` | Branch pushed, PR open, checks running. |
| `merged` / `done` | PR merged or the task closed. |

## 5. Specification is the contract

A task brief is deliberately structured. The queue record carries the goal,
the reference URL, the spec path, the branch, the dependencies, the lane, and
the set of files the task may touch. A typical record looks like this:

```json
{
  "id": "9-sql-fetch-scroll",
  "title": "SQLFetchScroll: entrypoint, cursor attributes, and SQLGetInfo",
  "phase": 9,
  "goal": "Export SQLFetchScroll with the ADR orientations and rowset semantics...",
  "reference_url": "https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/...",
  "spec": "docs/test-specs/phase-9/sql-fetch-scroll.md",
  "branch": "feat/sql-fetch-scroll",
  "depends_on": [],
  "queue": 1,
  "touches": ["sdk/src/odbc/", "test-harness/tests/", "docs/odbc-support.md"]
}
```

The tester's output is the contract:

- a **verbatim reference digest**: the returns table, the SQLSTATE table, and
  the applicable argument rules, with the URL cited;
- a **spec** that states the behavior and the error paths;
- a **capture** under `test-data/expected/`, regenerated from SQL Server
  scenarios under `tools/sqlserver-baseline/Scenarios/`.

Tests read the JSON baselines, never the generated CSV views. Nobody
hand-edits a baseline to make a test pass; a wrong expectation is fixed by
changing a scenario and re-capturing. If a capture contradicts the reference,
the deviation is recorded in `docs/deferred.md` and may appear as an explicit
`PENDING_REPLAY` entry, but it never silently becomes the host expectation.

Once implementation starts, the fixture commit is frozen. A real defect in the
spec stops the work and requires a new fixture commit. The coder is not allowed
to ask for an expectation change so that its code can pass.

## 6. The queue is the memory

`target/queue/tasks.json` is local, git-ignored scheduler state. It is the
system's durable memory: every claim, stage change, review finding, PR, and
merge is recorded there with a timestamp.

Each record tracks `status`, `stage`, `attempts`, the claim owner and time,
the last error, the PR URL, and a `progress` list of events. That record is
what lets a fresh process resume a task without the previous conversation.

Two lanes run in parallel, each in its own linked worktree
(`.worktrees/lane1`, `.worktrees/lane2`). The proposer assigns work so the two
lanes do not touch the same files. Dependencies are evaluated across the whole
queue, not per lane. When a lane runs dry it may take a runnable task from the
other lane only if the file sets are disjoint.

Bounded autonomy is part of the design:

- a task is killed after `task_timeout_minutes` (default 90);
- a stage with no checkpoint for `stage_timeout_minutes` (default 40) is killed
  and retried;
- a stale claim is reclaimed after the lease expires;
- a task gets at most `max_attempts` (default 3) before it is blocked;
- a blocked task never stops the queue; it waits for a human `-Unblock`.

The runner writes every log under `target/queue/logs/`, so a failure is
diagnosable after the fact instead of being lost with the process.

## 7. Running the workflow

The queue has a small control surface. Run these from the repository root in
PowerShell, because the build tree and the queue are both local to it.

```powershell
# Seed or advance the queue through the proposer and queue control.
/queue init
/queue next

# Show unfinished tasks, or the full history.
.\scripts\queue-runner.ps1 -Status
.\scripts\queue-runner.ps1 -Status -All -Diagram

# Run a lane. Use one absolute queue path from both lanes.
.\scripts\queue-runner.ps1 -QueueNumber 1 -QueuePath 'C:\src\flex-odbc\target\queue\tasks.json'
.\scripts\queue-runner.ps1 -QueueNumber 2 -QueuePath 'C:\src\flex-odbc\target\queue\tasks.json'

# Run one task, or ask a running lane to drain after the in-flight task.
.\scripts\queue-runner.ps1 -QueueNumber 2 -Once
.\scripts\queue-runner.ps1 -QueueNumber 1 -StopAfterCurrent

# Health and recovery.
.\scripts\queue-control.ps1 -Unblock <task-id>
.\scripts\queue-control.ps1 -SetLane <task-id> -QueueNumber 2
.\scripts\queue-control.ps1 -Remove <task-id>
```

Add a task without editing the queue by hand:

```powershell
.\scripts\queue-control.ps1 -AddTask '.\target\queue\my-task.json'
```

Propose the next work and apply it:

```powershell
.\scripts\queue-proposer.ps1
.\scripts\queue-control.ps1 -ApplyProposal .\target\queue\proposals\<timestamp>.json
```

The proposer reads the live queue without a lock and writes only a proposal
file. The queue itself is mutated only by the runner's execution transitions
and `scripts/queue-control.ps1`'s locked commands. Every write takes a lock,
normalizes the record, writes a temporary file, and moves it into place. Hand-editing `tasks.json` is forbidden
for the same reason the baselines are: a race or a malformed record costs more
than the convenience.

The quality gate is one command:

```powershell
.\scripts\gate.ps1
```

It runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
-- -D warnings`, and `.\scripts\test.ps1`, which builds the release DLL, the
mock sidecar, and the samples, runs the suite and the golden `--replay` /
`--queries` tiers, and checks the export table. Individual tiers during
iteration are documented in `CLAUDE.md`.

## 8. Safety rails

The repository is public and the workflow has to be safe by construction.

- **`main` is protected.** Every change goes through a feature branch and a
  pull request. One function per branch and PR. Direct pushes to `main` are
  forbidden even when an agent asks.
- **The merge condition is explicit.** The runner merges only after the task
  reaches `stage: reviewed`, the gate is green, and the review findings are
  resolved or explicitly deferred. The model never merges its own work.
- **Permissions are an allowlist.** A `claude -p` process may use only the
  tools allowed in `.claude/settings.local.json`: `Agent`, `Skill`,
  repo-scoped `Write`/`Edit`, `git add`/`commit`/`checkout`/`fetch`/`pull`, and
  the queue scripts it calls, named in both spellings Claude Code matches
  literally: `PowerShell(.\scripts\queue-control.ps1:*)` and
  `PowerShell(scripts\queue-control.ps1:*)` for the architect's checkpoints and
  the operator's mutations, plus `PowerShell(.\scripts\queue-proposer.ps1:*)`
  and `PowerShell(scripts\queue-proposer.ps1:*)` for proposals. Anything else,
  including `git push`, is denied. Mechanically, that is why the runner does
  delivery from the shell.
- **A denied action is not laundered.** If one agent is denied an operation,
  it comes back to me as a question. It is never forwarded to another agent or
  another session to perform on its behalf.
- **Public-repository hygiene.** DSNs, connection strings, captured baselines,
  and secrets stay local. They are never printed, committed, or uploaded, and
  they are not placed in prompts.
- **Path-scoped rules.** `.claude/rules/odbc-behavior.md` and
  `.claude/rules/wire-protocol.md` load automatically when a matching file is
  read, so the per-function SQLSTATE rules travel with the code instead of
  being restated in a prompt.

## 9. Failure handling

The workflow assumes things will go wrong and makes each failure recoverable.

| Failure | Mechanism |
|---|---|
| Context lost or process killed | The task is checkpointed at every stage; the next iteration reloads it from the queue. |
| Stale claim | The owner PID and lease are checked; an expired claim returns to `pending`, or to `blocked` when attempts are exhausted. |
| Model guesses at behavior | The tester records the reference digest; the reviewer fetches the reference independently; the gate is anchored to captured baselines. |
| Spec defect after implementation starts | The fixture commit is frozen. Work stops until a new fixture commit lands. |
| CI flake | The runner waits within bounded budgets, reruns a failed run a limited number of times, and treats only a green rollup as success. |
| Merge conflict during delivery | A bounded repair pass replays the reviewed commits and refetches before retrying; a failed lease never drops reviewed code. |
| PR merged outside the runner | Delivery detects the merged state and records it instead of pushing again. |
| A task blocks | The queue continues. Triage is the first responder: it can fix a mechanical failure and commit it, or hand a diagnosis to the architect, which decides whether to fix it or spawn subagents. A human unblocks only when the failure is substantive or the bounded budgets are exhausted. |
| Runaway effort | Stage and task timeouts, attempt caps, and a stop-after-current drain keep one task from consuming the day. |

## 10. What the human does

The point of the workflow is not to remove judgment. It is to spend judgment
where it matters.

- I set the roadmap and write or approve the ADRs. A guarded invariant changes
  only through that route.
- I resolve genuine conflicts: reference versus capture, two ADRs that
  disagree, a trade-off the docs leave open. The architect poses the question
  and moves on rather than guessing.
- I approve the architecture audit findings that become work, and I decide what
  is deferred.
- I review the system's output at the level of findings, gates, and PRs, not by
  rereading every generated line. The reviewer exists so that this is a choice,
  not negligence.
- I keep the workflow itself honest: when a mechanism fails, the fix is a
  hardening task in the queue, not a manual workaround that hides the failure.

A useful division of labor: the model is good at breadth, recall, and
mechanical edits; I am responsible for scope, invariants, and the definition of
done.

## 11. What a new contributor should know

1. Read `CLAUDE.md`, `DEVELOPMENT.md`, and `BUILD.md` before touching the
   queue. They define the layout, the test tiers, and the invariants.
2. Run `.\scripts\test.ps1` once so you know what a green gate looks like.
3. Check `.\scripts\queue-runner.ps1 -Status -Diagram` before adding work.
   Files touched by two live tasks are a scheduling bug.
4. Never hand-edit `function-baselines.json`, `query-baselines.json`, or
   `test-data/expected/*.csv`. Change a scenario and re-capture.
5. Never hand-edit `target/queue/tasks.json`. Use `-AddTask`, `-Checkpoint`,
   `-SetLane`, `-Block`, `-Done`, `-Unblock`, and `-Remove`.
6. When a task blocks, read `last_error`, the progress events, and the log
   under `target/queue/logs/` before unblocking it.
7. Keep the reference and the capture separate in your head. The reference
   decides; the capture fills the gaps.
8. If you change behavior, update the current-facing docs. History belongs in
   the ADR and git, not in a code comment.
9. If a finding is real but out of scope, record it in `docs/deferred.md`.
   Do not widen a PR to absorb it.
10. If an agent is denied an action, ask. Do not route it around the permission
    boundary.

## 12. What this demonstrates

For a reviewer of my work, the interesting artifact is not that a model wrote
Rust or a test. It is the system around the model:

- **Designed a multi-agent software lifecycle** with seven narrow roles,
  explicit tool surfaces, and enforced handoffs (tester to coder to reviewer to
  a non-model delivery step) for a 91-entrypoint native ODBC driver with 30
  wide forms and three sidecar implementations (Rust, C#, Java).
- **Built a durable, deterministic scheduler** (about 4,400 lines of
  PowerShell) with two worktree lanes, dependency-aware selection, locked
  state transitions, leases, stage and task timeouts, bounded retries, CI
  waiting, conflict repair, and blocked-task triage.
- **Made correctness machine-checkable** by anchoring every function to a
  verbatim Microsoft reference digest plus SQL Server captures, freezing the
  fixture before implementation, and refusing expectation changes that make
  code pass.
- **Separated judgment from execution**: the model stops at `reviewed`; humans
  own ADRs, invariants, and trade-offs; the runner owns push, PR, checks, and
  merge.
- **Engineered for failure**: context resets are expected, every stage is
  checkpointed, a stale claim is reclaimed, a blocked task never stalls the
  queue, and each failure leaves a log and a queue event behind.
- **Kept the trust boundary explicit** in a public repository: allowlisted
  agent permissions, no self-merge, no hand-edited baselines or queue state,
  no credential or captured-data leakage, and no permission laundering between
  agents.
- **Documented the operating model** in `CLAUDE.md`, fourteen ADRs, path-scoped
  rules, four project skills, and this guide, so the workflow is reproducible
  by someone other than its author.

*Last updated: 2026-12-09.*
