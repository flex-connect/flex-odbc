# AI-assisted development in flex-odbc

*A human-directed, spec-first workflow for building a native ODBC driver with
multiple Claude agents.*

How AI is used here: roles, queue, gates, safety rules, and what a new
contributor should do. The short version: a small organization of narrowly
scoped agents runs against a durable task queue, a captured test oracle, and a
gate that decides whether anything ships. The model supplies speed and breadth;
the process supplies memory, verification, and boundaries.

Decision ids D1–D21 are in `docs/adr/0045-development-decisions.md`.

## 1. Why the naive approach fails

ODBC is a specification-heavy C ABI: one function can hinge on a SQLSTATE, a
`BufferLength` unit, a null-pointer rule, or call order. The driver exports 96
entrypoints, 31 of them wide `SQL...W` forms, each with its own returns table
and diagnostic rules. Three properties break a single-context, single-agent
approach:

- **Context.** The reference pages, baselines, specs, and code for 96 functions
  do not fit in one window; a model that loses the spec starts guessing.
- **Ground truth.** The Microsoft ODBC Programmer's Reference decides behavior;
  a SQL Server capture decides only where the reference is silent or explicitly
  driver-defined.
- **Trust.** Generated code can look right and be subtly wrong at an FFI
  boundary; review must be independent of the author and anchored to the same
  reference.

Everything below exists to make the model's work checkable.

## 2. Operating principles

1. **Specification before implementation.** A function is not coded until a
   tester has fetched the reference page, recorded a verbatim digest of the
   returns and SQLSTATE rules, and frozen a spec; an authoritative capture is
   in the fixture commit too.
2. **The reference outranks the capture, and both outrank the model.** A
   capture that contradicts the reference is a documented deviation, never the
   host expectation.
3. **One function, one task, one branch, one pull request.** Small units keep
   review honest and failure cheap.
4. **Roles beat a generalist.** The test author does not write the
   implementation; the implementer does not write the expectation; the reviewer
   is read-only.
5. **The queue is the memory.** Chat context is disposable; durable state lives
   in a queue file checkpointed at every stage.
6. **Gates over trust.** Formatting, lints, the full test suite, the golden
   replay and query tiers, the export table, and an independent review must
   pass before a task is marked reviewed.
7. **The human owns judgment.** Architecture, ADRs, guarded invariants,
   reference-versus-capture conflicts, and scope changes are mine; agents
   execute inside the lanes I define.

## 3. Who does what

The project defines twenty-one agents in `.claude/agents/`. Each has a narrow tool
surface and a written boundary. `task-architect` drives the whole task: it
spawns the tester, coder, and reviewer, and is started again by the runner when
`task-triage` returns `repair` for a blocked task (where it may spawn
`task-triage` or `task-coder`) or to follow up a submitted PR (where it spawns
`task-pr-watcher`). The runner starts `task-triage` directly as the first
responder for a blocked task. For an ADR task
it also runs the ADR grill, spawning up to three read-only `adr-griller`
children in parallel, one per lens.
Conflict repair is a delivery mode of `task-coder`, not a separate role. Under
the task queue, the runner performs every push, PR, and merge, so no model ever
delivers its own work; the merge and CODEOWNERS rules are in §8 Safety rails.

| Role | Responsibility | May it edit implementation? |
|---|---|---|
| Scheduler (main session) | Reads the tracking items and phases, chooses the next work, runs the queue proposer, applies its proposal through queue control, runs the queue runner, relays results. | No |
| `queue-proposer` | Turns the tracking items, phase specs, and existing queue tasks into an ordered proposal of add/update/remove operations, grouping related items by root cause or shared component; never writes the live queue. | No |
| `task-architect` | Owns exactly one queued task end to end. Runs the tester, coder, and reviewer in order, commits the fixture and the implementation, records stages. It is the task's truth authority: it receives the runner's full context, may apply a minimal targeted repair itself (especially in a delivery repair; limited to `scripts/`, `docs/`, and configuration, while `sdk/`, `proto/`, the mock, and `samples/` go to `task-coder`), and may pass that context to its subagents. When the runner starts it in recovery or PR-follow-up mode, it spawns `task-triage`, `task-coder` (delivery repair), or `task-pr-watcher` and returns a verdict; it never pushes or merges. | Yes, minimally; substantive implementation goes to `task-coder` |
| `task-tester` | Fetches the reference, writes the verbatim digest and spec, adds SQL Server baseline scenarios, captures, and writes the replay spec. | No |
| `task-coder` | Implements the function and its tests against the frozen spec and baselines. | Yes |
| `task-reviewer` | Reviews the diff for correctness, wire neutrality, test-first compliance, and reference conformance. Read-only, and fetches the reference independently. | No |
| `second-family-reviewer` (architect-dispatched) | Cold-reads an FFI diff from a different model family before reading the spec, the guide, or `task-reviewer`'s findings; reports adversarial findings with `file:line` and a one-line fix. Read-only; spawned only when the diff touches `sdk/src/odbc/ffi/`. | No |
| `task-triage` (runner-dispatched first responder; architect recovery) | Diagnoses a blocked task with the runner's task record, timeline, git state, and failed-CI excerpt. For a delivery-stage block it may fix a mechanical/tooling failure itself and commit it (the runner validates the commit, tree, paths, and runs the gate), or return `repair` with a diagnosis for the architect. It is a leaf: never for driver, mock, or sample code. | Yes, delivery-stage mechanical/tooling fixes only |
| `queue-repair` (monitor-dispatched) | Repairs a settled blocked task in a scratch worktree from the task branch: diagnoses the block, fixes the cause, runs the gate, commits, and returns `fixed`/`escalate`/`skip`. The monitor validates the commit, tree, and paths, fast-forwards the task branch, and unblocks. It is a leaf: never pushes, mutates the queue, or writes `.claude/`. | Yes, the task branch fix only |
| `task-coder` (delivery repair) | Replays the reviewed commits onto `origin/main` while preserving every reviewed subject. When the task also has a known deterministic failure and a bounded CI excerpt, it adds one fix commit on top of the replay; the runner validates and gates it, then force-pushes. | Yes, replay plus one known-failure fix |
| `task-pr-watcher` (architect-dispatched) | Polls a submitted PR read-only — check states, mergeability, conflicts — and reports a strict JSON state to the architect. It never edits, pushes, or merges. | No |
| `adr-griller` (architect-dispatched) | One independent read-only reviewer in an ADR grill, assigned one lens (`reference`, `code-impact`, or `adversarial`). Returns numbered challenges with evidence, then concedes or defends in one counter-round. It never edits, commits, pushes, or merges. | No |
| `architecture-cartographer` / `architecture-evaluator` | Periodic architecture audit: inventory the code, evaluate anti-patterns, reconcile into one tracked findings file. | No |
| `security-cartographer` / `security-evaluator` | Periodic security audit: re-review every dismissed CodeQL alert against the policy and the code, check `docs/developer/security-review.md` against the implementation and tests in both directions, and reconcile into `docs/audits/security/agreed-findings.md`. Read-only for source and policy. | No |
| `workflow-cartographer` / `workflow-evaluator` | Periodic workflow audit: map every documented role, boundary, invariant, rule, stage, status, and log mapping to code and a self-test, find drift in both directions between this guide and the queue code, and reconcile into the cumulative ledger `docs/audits/workflow/agreed-findings.md`. Read-only for source, tests, specs, baselines, configuration, and queue state. | No |
| `memory-cartographer` / `memory-evaluator` | Periodic memory audit: map every handle, FFI, transport, result-buffer, conversion, and static allocation to its owner, release paths, and bound; evaluate leaks, unbounded growth, and high-water with one proof status per finding; reconcile into the cumulative ledger `docs/audits/memory/agreed-findings.md`. Read-only for source; measurement is queued, never run. | No |
| `performance-cartographer` / `performance-evaluator` | Periodic performance audit: map the hot paths and the benchmark protocol, measure report-only with `flex-odbc-perf`, and record only numbers a reproducible machine-tagged run supports. The evaluator is the narrow exception to the read-only audit rule: its only non-read commands are the declared benchmark runs, which write `.local/perf/*.json`; it never edits code or a baseline. | No |
| `backlog-cartographer` / `backlog-evaluator` | Periodic backlog audit (grooming): map every non-terminal tracking item and mechanical scan finding against the code, design, and git history, judge a verdict with Priority, Effort, rationale, and evidence, and write it onto the item in `docs/tracking/items/`. Read-only for source, tests, specs, baselines, scripts, `.claude/`, and `.github/`; the queue is add-only through `scripts/queue-control.ps1 -AddTask`. | No |
| `compliance-cartographer` / `compliance-evaluator` | Periodic ODBC compliance and diagnostics audit: map every entrypoint, handle transition, SQLSTATE, diagnostic field, buffer rule, fetch/parameter edge case, info answer, and escape/transaction behavior against the ODBC 3.5 reference; reconcile into `docs/audits/compliance/agreed-findings.md` (`CMP` IDs, continuing from the next unused number after the `CMP001`–`CMP024` intake). Read-only for source, tests, specs, baselines, configuration, and queue state. | No |
| `ffi-cartographer` / `ffi-evaluator` | Periodic FFI, ABI, and panic-safety audit: map every export, callback, `unsafe` block, handle cast, ABI type, and lifetime edge; reconcile into `docs/audits/ffi/agreed-findings.md` (`FFI` IDs; the 2026-12-16 intake is `FFI008`–`FFI013`, `FFI018`–`FFI039`, `CON011`). Read-only for source, tests, specs, baselines, configuration, and queue state. | No |
| `design-patterns-cartographer` / `design-patterns-evaluator` | Periodic module-level design audit: map cohesion, coupling and cycles, visibility, state ownership, dispatch, error types, and domain placement; reconcile into `docs/audits/design-patterns/agreed-findings.md` (`DP` IDs). Read-only for source, tests, specs, baselines, configuration, and queue state. | No |
| `concurrency-cartographer` / `concurrency-evaluator` | Periodic concurrency audit: map locks, atomics, channels, tasks, threads, and `Send`/`Sync` boundaries; evaluate deadlocks, races, ordering, and async lifetime; reconcile into `docs/audits/concurrency/agreed-findings.md` (`CON` IDs). Read-only for source, tests, specs, baselines, configuration, and queue state. | No |
| `test-quality-cartographer` / `test-quality-evaluator` | Periodic test-quality audit: map test tiers, assertions, fixtures, and CI jobs; evaluate tautological tests, flakiness, coverage gaps, fixture drift, tier placement, and isolation; reconcile into `docs/audits/testing/agreed-findings.md` (`TST` IDs). Read-only for source, tests, specs, baselines, configuration, and queue state. | No |
| `wire-protocol-cartographer` / `wire-protocol-evaluator` | Periodic wire-protocol audit: map proto fields, capabilities, version pins, and producer/consumer parity; evaluate compatibility, capability gates, SDK parity, and wire-rule drift; reconcile into `docs/audits/wire/agreed-findings.md` (`WIR` IDs). Read-only for source, tests, specs, baselines, configuration, and queue state. | No |

Two conventions make the cast work:

- **Fresh context per task.** The queue runner starts a new `claude -p`
  process for each task. The architect's memory is the queue record and the
  repository, not a long conversation. This is deliberate: a new context cannot
  be anchored on a previous task's assumption.
- **No grand-subagents.** The task architect spawns only the tester, coder,
  reviewer, second-family reviewer (FFI diffs only), triage, PR watcher, and
  (for an ADR task) the ADR grillers. Depth stops there: `task-triage`,
  `task-pr-watcher`, `adr-griller`, and `second-family-reviewer` are leaves.
  Fan-out beyond that is reserved for read-only review or genuinely
  independent functions on separate worktrees.

### 3.1 Model presets

A review is only as good as the hypotheses it generates, and that depends more
on the brief and the coverage than on sampling settings; the split below
therefore changes reasoning effort and, where available, model family per role
— not temperature or top-p.

The operator creates four OpenRouter presets — `deepseek-quick`,
`deepseek-standard`, `deepseek-max`, and `minimax-m4-review` — and maps them to
the harness model aliases in the user-scope `settings.json`:

| Alias | User setting | Preset | Roles |
|---|---|---|---|
| `haiku` | `ANTHROPIC_DEFAULT_HAIKU_MODEL` | `deepseek-quick` | the seven `*-cartographer` agents, `task-pr-watcher`, `task-coder`, `task-tester` |
| `sonnet` | `ANTHROPIC_DEFAULT_SONNET_MODEL` | `deepseek-standard` | `queue-proposer`, `queue-repair`, `task-architect`, `task-reviewer`, `task-triage` |
| `opus` | `ANTHROPIC_DEFAULT_OPUS_MODEL` | `deepseek-max` | `adr-griller`, the seven `*-evaluator` agents, reconciliation |
| `fable` | `ANTHROPIC_DEFAULT_FABLE_MODEL` | `minimax-m4-review` | `second-family-reviewer` (FFI diffs only) |

Each agent's `model:` frontmatter names the alias, not the preset id, so the
mapping stays in the operator's user settings and the repository carries no
personal preset name. `CLAUDE_CODE_SUBAGENT_MODEL` is the fallback for an agent
with no `model:` line; every agent in `.claude/agents/` sets one.

Reconciliation is not an agent: it is stage 3 of each `*-audit` skill, run by
the main session (the scheduler), which is on the `opus` alias. It reads the
cartographer's map and the evaluator's findings, runs at most two
counter-rounds between them, and writes `agreed-findings.md` (or the item
verdicts in `docs/tracking/items/` for the backlog audit).

Rules:

- Reasoning effort and output cap are the levers. Leave temperature at the
  provider default for reasoning models, and leave top_p, top_k, and
  frequency/presence penalties alone.
- The cold-read proposer should come from a different model family than the
  adjudicator when one is available; the same family produces correlated
  misses. Settings on one model do not buy that diversity.
- Measure a preset change against the six-review ledgers before adopting it:
  rerun one source review under the new preset and score accepted versus
  refuted findings against the adjudicated ledger.

Status: the operator created the four presets and mapped them to the `haiku`,
`sonnet`, `opus`, and `fable` aliases; the agents are wired to them. The task
roles are tiered as in the table: `task-coder`, `task-tester`, and
`task-pr-watcher` on `haiku`; `task-triage`, `task-architect`, and
`task-reviewer` on `sonnet`; `second-family-reviewer` is wired on `fable` for
FFI diffs only. `.claude/agents/second-family-reviewer.md` exists, `task-architect`
spawns it on `sdk/src/odbc/ffi/` diffs, and `block-reviewer-writes.mjs` denies
its writes. Revert a role by changing its `model:` line in
`.claude/agents/<role>.md`; compare review-finding counts and gate failures
across tasks before keeping a downgrade. The dated rollout history and the
six-ledger benchmark are in
`docs/archive/agent-changes/model-preset-rollout.md` and
`docs/archive/agent-changes/six-ledger-benchmark.md`.

### Risky-diff trigger (FFI only)

The trigger is mechanical: the architect checks the diff's touched paths
against the FFI prefix; it is not the reviewer's judgment. A diff that touches
no path under `sdk/src/odbc/ffi/` is non-risky and must not spawn
`second-family-reviewer`.

| Path prefix | Why |
|---|---|
| `sdk/src/odbc/ffi/` | FFI boundary and C ABI |

The archived draft `docs/archive/agent-changes/second-family-reviewer.md`
proposed a broader 46-prefix risky-path list; on 2027-01-01 the operator
narrowed the trigger to FFI changes only. The script list and the table use the
same exact prefix.

The check runs as `scripts/check-risky-diff.ps1` on the commit range or an
explicit path list (exit 1 when an FFI path changed, 0 otherwise; prints each
matching path and `spawn second-family-reviewer` or `do not spawn
second-family-reviewer`). The sample matrix is in
`docs/archive/agent-changes/second-family-reviewer.md`. The
`.claude/agents/task-architect.md` wiring calls the script at the
`implemented` stage.

```powershell
.\scripts\check-risky-diff.ps1 -Base <base> -Head <head>
.\scripts\check-risky-diff.ps1 -Paths 'sdk/src/odbc/ffi/statement/mod.rs', 'docs/README.md'
.\scripts\check-risky-diff.ps1 -SelfTest
```

### Six-ledger benchmark

The 2026-12-19 six-ledger benchmark result is archived in
`docs/archive/agent-changes/six-ledger-benchmark.md`.

## 4. The pipeline

```
tracking items / phase specs
        |
        v
  queue-proposer -> .local/queue/proposals/*.json  (proposal, no lock)
        |
        v
  queue-control  -> .local/queue/tasks.json  (durable, git-ignored)
        |
        v
  lane runner  ->  fresh task-architect process per task
        |
        |-- task-tester: reference digest + spec + capture
        |        -> fixture commit  (frozen)
        |-- task-coder: implementation + tests
        |-- task-reviewer: independent review + gate
        |-- second-family-reviewer: FFI diffs only (cold read)
        |
        v
  stage: reviewed
        |
        v
  runner (not a model): push branch, open PR
        |
        v
  runner -> task-architect follow-up -> task-pr-watcher
        (merge / pending / repair / blocked)
        |
        v
  runner: wait for checks, squash-merge, record PR URL
```

The last two steps matter. The architect finishes implementation at
`reviewed`, and the runner delivers. After the PR is opened, the runner hands
the PR number back to the architect, which spawns `task-pr-watcher` and
returns a verdict. The runner re-verifies every check and performs the merge.
Under the task queue, a model never pushes, merges, or approves its own work.
Merge and CODEOWNERS rules: see §8 Safety rails.

![Agent pipeline: human → queue → runner → model agents → CI](../assets/agent-pipeline.svg)

Solid arrows are dispatch and forward progress; dotted arrows are
communication and feedback. The runner connects to the model-agent group as a
whole, never to a peer box: one line in carries the task and, after submission,
the PR number; one line back carries the architect's verdict. Inside the
group, the architect spawns every peer, and the tester ↔ coder and
coder ↔ reviewer exchanges are drawn directly because they are the tightest
loops. The runner submits the PR and then starts the architect again with the
PR number; the architect watches through `task-pr-watcher` and returns a
verdict, and the runner executes the merge. Under the task queue, no model
pushes or merges; merge and CODEOWNERS rules: see §8 Safety rails.

The runner is the only **automated** actor that pushes, opens or merges a PR,
or mutates `tasks.json`; the human operator is the other authority and may do
any of these deliberately. Agents act only inside the lane worktree
and only within the brief the runner gives them. The runner brief is the
operational contract: where it overrides an agent file's role text (for example,
allowing the architect to apply a minimal repair), the brief wins.

**Sample follow-up split.** The coder lands the host, mock, and tests in the
function PR; the Rust sample stays in the function PR. The runner queues
per-sample follow-up tasks `sample-csharp-<fn>` and `sample-java-<fn>` that
depend on the function task, so the C# and Java samples follow without widening
the function PR.

### 4.1 Boundaries and permissions

| Actor | May write | May run | Push / PR / merge | Queue mutation | Explicitly denied |
|---|---|---|---|---|---|
| Human operator | Anything, including `.claude/**`, settings, and policy | Anything | Yes | All `queue-control` commands | Nothing except changing a documented invariant without an ADR |
| Runner | No code edits | `git`, `gh`, the gate, the test tiers | **Yes — the only actor under the task queue** | **Yes — the only actor** | Editing task code or bypassing the gate |
| `task-architect` | Task branch code, tests, and docs; mailbox messages | Tests, `gate.ps1`, `task-tester`/`task-coder`/`task-reviewer`/`task-triage`/`task-pr-watcher`, `second-family-reviewer` (FFI diffs only), and (for an ADR task) `adr-griller` | No | `queue-control -Checkpoint` only, per the brief | Push, PR, merge, specs/baselines, `.claude/**`; direct repair outside `scripts/`, `docs/`, and configuration (`sdk/`, `proto/`, the mock, and `samples/` go to `task-coder`) |
| `task-triage` | Task branch code and tests, then commit | Narrow tests; no full gate (the runner gates) | No | No | Push, PR, merge, `queue-control`, `.claude/**`, specs/baselines/protocol, `docs/developer/security-review.md` (CodeQL dismissal policy), `scripts/` outside the task's declared `touches`, and driver, mock, or sample code (mechanical/tooling diagnosis only) |
| `queue-repair` | Task branch code and tests in the monitor's scratch worktree, then commit | Tests and `gate.ps1` | No (the monitor updates the branch and unblocks) | No | Push, PR, merge, `queue-control`, `.claude/**`, specs/baselines/protocol, `.github/workflows/`, and killing processes |
| `task-coder` (delivery repair) | Merge resolution; at most one fix commit on top | Resolve merge, `cargo fmt`, targeted `cargo check` | No (the runner pushes) | No | Amending a reviewed commit, substantive fixes, specs/baselines, `.claude/**` |
| `task-pr-watcher` | Nothing (read-only) | No shell; the architect runs `scripts/pr-state.ps1` and passes the JSON | No | No | Any write, push, PR, or merge |
| `adr-griller` | Nothing (read-only) | Reference fetch, read-only checks | No | No | Any write, commit, push, PR, or merge |
| `task-tester` | Spec, fixture, scenarios, capture; mailbox messages | Capture and baseline tools | No | No | Implementation code, hand-edited expectations |
| `task-coder` | Implementation and its tests; mailbox messages | Tests and the gate | No | No | Expectations, baselines, specs, push/PR/merge |
| `task-reviewer` | Nothing (read-only); findings persist through `scripts/queue-runner/persist-reviewer-mailbox.ps1` | Reference fetch, read-only checks; the `block-reviewer-writes.mjs` hook (applied per `docs/archive/agent-changes/reviewer-readonly-hooks.md`) denies shell writes | No | No | Any write, including mailbox files |
| `second-family-reviewer` | Nothing (read-only) | Read-only checks; the `block-reviewer-writes.mjs` hook denies its writes | No | No | Any write |
| `queue-proposer` | One proposal file under `.local/queue/proposals/` | Tracking/spec reads | No | No live queue writes | Implementation, applying its own proposal |

The queue is mutated only through `scripts/queue-control.ps1` or the runner's
locked execution transitions. A denial from the permission system is a
question for the operator, never something to route around through another
agent or a shell script.

**Early PR submit.** When the architect checkpoints `implemented`, the runner
pushes the branch and opens (or finds) the PR immediately, while the reviewer is
still reviewing the local commit range. CI and review run in parallel. The PR
is not the review surface and is not merged early: the reviewer reads the local
range (for example `fixture..implementation`), reports to the architect, and
the runner updates the same PR after any review fix. Merge still waits for
`reviewed` plus a green check rollup. A `reviewed` checkpoint is refused until
the task has reached `implemented`, so the early PR cannot be skipped.

Stage ladder for one task:

| Stage | Meaning |
|---|---|
| `new` | Nothing done yet; spec work in progress. |
| `fixture_committed` | Spec and baselines are frozen. Implementation may start. |
| `implemented` | Code and tests committed; review starting. The runner may open the PR early so CI runs during review. |
| `reviewed` | Review findings resolved or explicitly deferred; gate is green; delivery may start. |
| `pr_open` | Delivery stage: the branch is being delivered; the PR may already have been opened early. |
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
  "touches": ["sdk/src/odbc/", "test-harness/tests/", "docs/developer/odbc-support.md"]
}
```

The tester's output is the contract:

- a **verbatim reference digest**: the returns table, the SQLSTATE table, and
  the applicable argument rules, with the URL cited;
- a **spec** that states the behavior and the error paths;
- a **capture** under `test-data/expected/`, regenerated from SQL Server
  scenarios under `tools/sqlserver-baseline/Scenarios/`. Replayed SQL is
  ANSI/ODBC standard, not the SQL Server dialect: a server spelling with an
  ANSI/ODBC form is converted before capture, and a construct with no such form
  is not captured — its host pass-through is a unit test plus a mock-sidecar
  wire test.

Tests read the JSON baselines, never the generated CSV views. Nobody
hand-edits a baseline to make a test pass; a wrong expectation is fixed by
changing a scenario and re-capturing. If a capture contradicts the reference,
the deviation is recorded in `docs/tracking/items/<YYYY-MM>/<id>.md` and may appear as an explicit
`PENDING_REPLAY` entry, but it never silently becomes the host expectation.

Once implementation starts, the fixture is frozen unless a real defect
surfaces. The coder may raise a spec/test question with the architect; the
architect resumes the tester, who may revise the spec/test code and scenarios,
and the architect commits a new fixture and re-checkpoints `fixture-committed`.
The coder then continues against the revised fixture. What is forbidden is a
silent expectation change to force a pass: baseline edits go through the tester
and a visible fixture commit, never the coder.

### 5.1 Iteration and disagreement

The workflow is deliberately not a waterfall. The coder may question the
tester's spec/test code and the reviewer's findings by writing a mailbox
message; the architect passes the message path, not the full text:

- at most **3 rounds** of coder↔tester spec/test revision;
- at most **3 rounds** of coder↔reviewer finding resolution.

After 3 rounds the architect decides. If the decision still needs a human, the
architect checkpoints `architect-blocked` with a one-line question and stops;
the runner turns that into an operator block, so triage does not retry it and
only `-Unblock` returns it to the queue. A mechanical correction the architect
can make — a wire field-number collision with `main`, a stale field or name in
the frozen spec or ADR — is not an escalation: the architect resumes the tester
for a spec revision, or commits a documentation-only correction itself with the
reason recorded and, when the commit touches a frozen path after the fixture
commit, a `Fixture-Revision:` trailer. `architect-blocked` is reserved for a
genuine owner decision (an ADR sign-off, an unresolved trade-off, a
spec/reference conflict).

**Per-task mailbox.** The runner creates `.local/queue/tasks/<id>/msgs/` at
claim and removes it at done; manual `-Done` and `-Remove` run the same per-task mailbox cleanup. Retries and resumes keep messages, but a reused
task id starts fresh: a claim whose task record lacks `mailbox_initialized`
clears leftover messages. Mailbox ids disambiguate trailing-dot ids
(`task.` vs `task`) and reserved Windows device names (case-insensitive `CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`, including names with an extension such as `CON.txt`); all-dots ids are rejected. Log ids are normalized to a safe name with no trailing dot and not a reserved Windows device name. Briefs give
the absolute path. Subagents write immutable `NNNN-<from>-<type>.md` files
with `from`, `to`, `type` (`spec-defect`, `revision`, `finding`, `fix`,
`decision`), `refs` (file:line and commit), and the separate optional fields
`attempt` (attempt number), `round` (iteration round), and `in_reply_to`
(file name of the message being answered). Findings carry `severity`, which must be one of `low`, `medium`, `high`, or `critical` (lowercase only; any other or missing severity is rejected), and `size`, defined tightly:
- `trivial`: one or two lines with no behavior change (typo, name, comment, doc wording).
- `small`: a localized change in one file or function, with no public API or wire change.
- `normal`: everything else: multiple files, or a behavior, public API, or wire change.

The architect passes only message paths and decisions. The architect decides who fixes each finding and records `fixed by architect in <sha>` or `sent to coder` in the mailbox. The reviewer stays read-only and never applies fixes:
it puts full `mailbox` finding blocks in an earlier assistant message and
ends with a short summary (`status: clean|findings`, `count`, `security`,
`outcome`). A SubagentStop hook persists the blocks with
`scripts/queue-runner/persist-reviewer-mailbox.ps1`; the architect reads
`review-persist-<agent-type>.json` before `reviewer-done` (missing, pending,
or failed is not clean). The architect fixes a finding itself only when
severity is Low, the change is one or two lines, and it changes no behavior;
it touches no frozen fixture path, unsafe, FFI, or wire code; otherwise the
coder fixes it. Frozen-file changes still need the tester route and a
`Fixture-Revision:` trailer; the 3-round limit stays.

### 5.2 Decision records (ADRs)

An ADR is `docs/adr/NNNN-<slug>.md` with the next free number. Its header
carries `Status`, `Date`, `Deciders`, `Related`, `Amends` (or `Supersedes`),
`Wire impact`, and a `Grill:` line. The owner is the only one who moves
`Status` from `Proposed` to `Accepted`. The full rule is
`.claude/rules/adr-process.md`.

A high-impact ADR — wire protocol, public SDK or ABI surface, a guarded
invariant, security, a cross-cutting refactor, a dependency or transport, or
an amendment to an accepted decision — is grilled before it is accepted. The
architect runs `.claude/skills/adr-grill/SKILL.md`: draft the ADR, spawn three
read-only `adr-griller` agents in parallel with distinct lenses (`reference`,
`code-impact`, `adversarial`), answer every challenge, run one counter-round,
resolve each challenge as `resolved`, `partial`, or `open`, amend the ADR, and
write `docs/adr/grill-notes/NNNN-<slug>-grill-notes.md` (or a group file
`NNNN-MMMM-grill-notes.md` in `docs/adr/grill-notes/`) following the format of
`docs/adr/grill-notes/0015-0017-grill-notes.md`. A small ADR records
`Grill: not required — <reason>` and runs no reviewers.

The grill is advice, not approval: an `open` challenge states the owner
question and is reported to the owner. `scripts/check-adr-grill.ps1` enforces
the artifact — a new ADR must carry a `Grill:` line, a required grill must
have notes whose `## Method` names at least two lenses and whose challenge
table gives every row a valid resolution, and an `open` row must state the
question. The gate and the `Docs checks` CI job run it; pre-flow ADRs are
grandfathered.

## 6. The queue is the memory

`.local/queue/tasks.json` is local, git-ignored scheduler state. It is the
system's durable memory: every claim, stage change, review finding, PR, and
merge is recorded there with a timestamp.

Each record tracks `status`, `stage`, `attempts`, the claim owner and time,
the last error, the PR URL, and a `progress` list of events. That record is
what lets a fresh process resume a task without the previous conversation.

Task ids are slugs: letters, digits, `.`, `_`, and `-`. A `/` or other path
separator is rejected because attempt and triage log filenames are derived
from the id.

A `checks-failed` event carries a normalized `fingerprint`, the branch `tip`,
and a `kind`; the task mirrors `failure_signature`, `failure_tip`, and
`failure_kind`. Two trailing deterministic failures with the same fingerprint
on an unchanged tip are **not** retried: the runner records
`delivery-blocked-identical`, blocks the task, and spends no further attempt.
That is the difference between a real retry and re-running the same failing
tree.

Two lanes run in parallel, each in its own linked worktree
(`.worktrees/lane1`, `.worktrees/lane2`). The proposer assigns work so the two
lanes do not touch the same files. Dependencies are evaluated across the whole
queue, not per lane. When a lane runs dry it may take a runnable task from the
other lane only if the file sets are disjoint.

Bounded autonomy is part of the design:

- a task is killed after `task_timeout_minutes` (default 150);
- a stage with no checkpoint for `stage_timeout_minutes` (default 60) is killed
  and retried;
- each architect runs in a Windows Job Object created with
  `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; closing the handle on timeout or normal
  exit kills every descendant, including a tool shell whose `claude` parent has
  already exited. A failed assignment (an outer job that forbids nesting) is a
  logged warning, not a failed run;
- before spawning an architect, the lane runs a preflight sweep that stops
  stale `flex_odbc-*`/`flex-odbc-*` processes whose image path is under its own
  `target\`, logging each PID and path. It never touches a process outside the
  lane, and no match is a no-op; it is the fallback for an unassignable job;
- a stale claim is reclaimed after the lease expires;
- a task gets at most `max_attempts` (default 3) before it is blocked;
- a blocked task never stops the queue: triage is the first responder, and a
  human `-Unblock` is only for substantive or budget-exhausted blocks.

The runner writes every log under `.local/queue/logs/`, so a failure is
diagnosable after the fact instead of being lost with the process. Lane console
and attempt logs use a log4j-style line, `<HH:mm:ss> <actor (padded)>: <status>
- <message>` (for example `14:02:32 architect: start - ...`); the actor column
is padded and the status (`start`, `done`, `fix`, `pr`, `merged`, `total`, ...)
sits immediately before the message. `runner: total` closes each attempt. The
event slugs in the task record are unchanged; the runner maps them to the
actor/status labels. See `docs/developer/queue-progress.md` for the full mapping.

## 7. Running the workflow

The queue has a small control surface. Run these from the repository root in
PowerShell, because the build tree and the queue are both local to it.

`scripts/queue-runner.ps1` is the entry point; its functions live in nine
dot-sourced submodules under `scripts/queue-runner/` (`queue-store.ps1`,
`task-state.ps1`, `claude-invoke.ps1`, `lane-loop.ps1`, `delivery.ps1`,
`triage.ps1`, `briefs.ps1`, `progress.ps1`, `selftest.ps1`). The entry point
keeps the help, param block, state setup, dot-sources, `Invoke-QueueRunnerMain`,
and the final guard; `-SelfTestSplit` verifies the split.

```powershell
# Seed or advance the queue through the proposer and queue control.
/queue init
/queue next <lane>

# Show unfinished tasks, or the full history.
.\scripts\queue-runner.ps1 -Status
.\scripts\queue-runner.ps1 -Status -All -Diagram

# Run a lane. Use one absolute queue path from both lanes.
.\scripts\queue-runner.ps1 -QueueNumber 1 -QueuePath 'C:\src\flex-odbc\.local\queue\tasks.json'
.\scripts\queue-runner.ps1 -QueueNumber 2 -QueuePath 'C:\src\flex-odbc\.local\queue\tasks.json'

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
.\scripts\queue-control.ps1 -AddTask '.\.local\queue\my-task.json'
```

Propose the next work and apply it:

```powershell
.\scripts\queue-proposer.ps1
.\scripts\queue-control.ps1 -ApplyProposal .\.local\queue\proposals\<timestamp>.json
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
-- -D warnings`, the same fmt and clippy checks for
`installer\custom-action\Cargo.toml`, and `.\scripts\test.ps1`, which builds the
release DLL, the mock sidecar, and the samples, runs the suite and the golden
`--replay` / `--queries` tiers, and checks the export table. Individual tiers
during iteration are documented in `CLAUDE.md`.

## 8. Safety rails

The repository is public and the workflow has to be safe by construction.

- **`main` is protected.** Every change goes through a feature branch and a
  pull request. One function per branch and PR; an intake batch may bundle at
  most 5 functions in one PR, with one commit pair and one reviewer pass per
  function. `.github/CODEOWNERS` names the protected surfaces (`.claude/`,
  `CLAUDE.md`, `.github/workflows/`, `scripts/queue-*.ps1`,
  `scripts/queue-runner/`, `proto/`, `sdk/src/odbc/ffi/`, `deny.toml`,
  `Cargo.toml`); the **Require review from Code Owners** branch-protection
  rule on `main` is operator-applied (enabled by the operator in the GitHub
  repository settings, not by a file in the repo). Direct pushes to `main`
  are forbidden even when an agent asks.
- **The merge condition is explicit.** The runner merges only after the task
  reaches `stage: reviewed`, the gate is green, and the review findings are
  resolved or explicitly deferred. Outside the queue, the agent that opened the
  PR opens it and watches its checks; it does not merge. When the user explicitly
  asks an agent to merge an out-of-band PR, use `gh pr merge --squash
  --delete-branch`; never `--merge` or `--rebase`. A human merges PRs that
  touch CODEOWNERS paths; the runner still auto-merges everything else (queued
  tasks not touching CODEOWNERS paths).
- **Permissions are an allowlist.** A `claude -p` process may use only the
  tools allowed in `.claude/settings.local.json`: `Agent`, `Skill`,
  repo-scoped `Write`/`Edit`, `git add`/`commit`/`checkout`/`fetch`/`pull`, and
  the named queue scripts, plus read-only `gh pr view`/`list`/`checks`/`diff`
  for the PR watcher. Anything else, including `git push`, mutating `gh pr`
  commands, `git reset`, branch rewrites, worktrees, and queue mutations from
  `task-triage` or the coder's delivery repair, is denied. The runner, in the
  user shell, is the only process that pushes, opens or merges a PR, or mutates
  the queue.
- **The runner is the gate authority.** A triage `fix` or a combined
  replay-plus-fix is not trusted on the child's word: the runner validates the
  commit, tree, paths, ancestry, and worktree, then runs the path-scoped gate on
  the exact tip before delivery. A green gate must be reproducible by the runner.
- **The fixture and the reviewed tree are frozen.** `scripts/check-fixture-freeze.ps1`
  fails closed when a frozen path changes after the recorded fixture commit
  without a `Fixture-Revision:` trailer (commits reachable from `origin/main`
  and upstream-only merge commits are not the task's revisions; a conflict
  resolution still needs the trailer), and the CI rule requires a scenario
  change or a `# query:` line for a changed `test-data/expected/*.json`. The
  runner records the fixture commit and the reviewer-start tip and status, and
  blocks delivery with `fixture-freeze-blocked` or `reviewer-tree-violation`
  when either changes.
- **Sensitive paths are operator-only.** `.claude/**` is harness-guarded and
  never a lane task; see §9.4 Sensitive deliverables.
- **A denied action is not laundered.** If one agent is denied an operation,
  it comes back to me as a question. It is never forwarded to another agent or
  another session to perform on its behalf.
- **Public-repository hygiene.** Sanitized baselines in
  `test-data/expected/*.json` and scenario sources in
  `tools/sqlserver-baseline/Scenarios/` are committed. Raw captures, DSNs,
  connection strings, `.env`, and `SQL.LOG` files stay local; they are never
  printed, committed, or uploaded, and they are not placed in prompts.
- **Path-scoped rules.** The path-scoped `.claude/rules/odbc-*.md`,
  `.claude/rules/config.md`, `.claude/rules/wire-protocol.md`,
  `.claude/rules/wire-capabilities.md`, and `.claude/rules/wire-results.md`
  files load automatically when a matching file is read, so the per-function
  SQLSTATE rules travel with the code instead of being restated in a prompt.
  `test-harness/**` loads `.claude/rules/test-harness.md`, which names the
  rule file to read on demand.

## 9. Failure handling

The workflow assumes things will go wrong and makes each failure recoverable.

| Failure | Mechanism |
|---|---|
| Context lost or process killed | The task is checkpointed at every stage; the next iteration reloads it from the queue. |
| Stale claim | The owner PID and lease are checked; an expired claim returns to `pending`, or to `blocked` when attempts are exhausted. |
| Model guesses at behavior | The tester records the reference digest; the reviewer fetches the reference independently; the gate is anchored to captured baselines. |
| Spec defect after implementation starts | The coder raises it; the architect resumes the tester, who revises the spec/test code and capture, and the architect commits a new fixture before work continues. |
| Coder, tester, or reviewer disagree | Up to 3 rounds through the architect; then the architect decides, and checkpoints `architect-blocked` if human input is needed. |
| CI flake | The runner dismisses a CodeQL-only failure and reruns that run once; otherwise it waits within bounded budgets, and treats only a green rollup as success. |
| Merge conflict during delivery | A bounded repair pass replays the reviewed commits and refetches before retrying; a failed lease never drops reviewed code. When a known deterministic failure also exists, the same pass adds one fix commit, and the runner gates and pushes once. |
| Identical failure on an unchanged tip | The runner records a fingerprint; two trailing deterministic failures with the same fingerprint on the same tip block the task before claiming it (`delivery-blocked-identical`) and spend no further attempt. |
| PR merged outside the runner | Delivery detects the merged state and records it instead of pushing again. |
| A task blocks | The queue continues. The runner starts `task-triage` (first responder) with the full context; it either fixes a mechanical failure itself or returns `repair` for the runner to route to the architect, then returns a verdict the runner applies. A human unblocks only when the failure is substantive or the bounded budgets are exhausted. |
| A checks or conflict failure after the PR opens | The runner starts `task-architect` in PR-follow-up mode after submission; the architect spawns `task-pr-watcher` and returns `merge`, `pending`, `repair`, or `blocked`. A `repair` runs the mechanical check wait first (CodeQL-only dismissal and stale-base refresh); a surviving failure routes through the same architect repair transition as a triage `repair` (one per distinct fingerprint, hard cap 3) instead of blocking. The runner still re-verifies every check before merging. |
| A child claims a gate it did not run | The runner is the gate authority: it runs the path-scoped gate on the exact committed tip for a triage fix or combined replay (docs 5 minutes, Java sample 12 minutes, otherwise the full D3 gate with 20). |
| A task delivers under `.claude/` | Operator-only; see §9.4 Sensitive deliverables. |
| A credential appears in an error or CI log | `Remove-CredentialText` scrubs keys, tokens, passwords, JWTs, and URL userinfo from errors, progress details, and briefs; the `[claude-code:unrecognized_model]` banner is never recorded as a failure. |
| A task id contains `/` | Intake rejects it as a non-slug, and the runner sanitizes log filenames as a backstop, so a malformed id cannot kill a lane. |
| Runaway effort | Stage and task timeouts, attempt caps, and a stop-after-current drain keep one task from consuming the day. |

### 9.1 Blocked-task recovery

The runner starts `task-triage`; it is the first responder and may fix a
mechanical failure itself with the task record, progress timeline, attempt-log
tail, git state, current tip, and a bounded excerpt of the failed CI log. The
triage child returns one action:

| Action | What happens | Bound |
|---|---|---|
| `fix` | The triage child commits a repair on the task branch (or amends the tip commit message only, for example to add a missing `Fixture-Revision:` trailer); the runner validates the commit (descends from the pre-triage tip or is a pure message amend of the tip, is the branch tip, worktree on the branch, clean tree, no forbidden paths), re-records the amended SHAs, and runs the path-scoped gate; the task moves to `reviewed` and delivery. | Delivery-stage blocks only |
| `retry` | Reset to `pending`, attempts zero, replay the delivery. | 2 per task; refused on an identical failure at an unchanged tip |
| `repair` | Route to the architect repair brief (`pending` at stage `implemented`, one trailing `architect-repair` event); the same transition serves a PR follow-up `repair` after its mechanical check wait. | One per distinct fingerprint, hard cap 3; same fingerprint refused |
| `tooling` | Queue one `fix/` task for the runner or its helpers; the original stays blocked until that fix merges. | 1 per task |
| `skip` / `defer` / `escalate` | Keep the task blocked. `defer` prints a ready-to-paste `docs/tracking/items/<YYYY-MM>/<id>.md` entry; `escalate` records an operator note and the lane continues. | n/a |

An operator block (`operator block:`) is never triaged; only `-Unblock`
returns it to the queue. A `.claude/` task is an operator block by design.

### 9.2 Failure fingerprints and the identical-delivery guard

Every `checks-failed` records a normalized hash of the sorted failing checks
and the first failing assertion, the branch tip that produced it, and a kind
(`deterministic`, `check-wait`, `stale-base`, `unknown`). The task mirrors
`failure_signature`, `failure_tip`, and `failure_kind`. The fingerprint
excludes the tip so a repair is recognized as the same failure.

Before claiming a `pr_open` task, the runner compares the trailing two
`checks-failed` events with the current tip. Two identical deterministic
fingerprints on an unchanged tip block the task without spending an attempt; a
`retry` verdict is refused in that state. The architect repair budget is also
keyed by this fingerprint: one repair per distinct failure, hard cap 3.

### 9.3 Combined replay and known-failure fix

A delivery can need two things at once: a textual replay onto `origin/main` and
a fix for a known deterministic failure. When the task has both a conflict and a
known fingerprint with a bounded CI excerpt, and the evidence is not
substantive, `task-architect` starts `task-coder` in delivery-repair mode to do
both in one pass:

1. replay the reviewed commits onto `origin/main`, preserving every reviewed
   subject;
2. add exactly one fix commit on top, never amending a reviewed commit;
3. the runner verifies the replay parent, the single fix commit, the allowed
   paths, the worktree, and the clean tree; it runs the path-scoped gate on the
   final tip; then it force-pushes once with the recorded remote tip as the lease.

A substantive failure or a failed combined fix/gate leaves the task blocked and
is not pushed. This removes one agent hop and one CI round; the DM tier still
runs only in CI.

### 9.4 Sensitive deliverables

`.claude/**` is a harness-guarded sensitive path. A non-interactive lane cannot
approve the write, and `Edit(**)` does not override it. Queue intake rejects a
task whose touches overlap `.claude/`; the runner's pre-claim guard re-blocks an
operator override with `operator block:`. `scripts/queue-control.ps1 -AddTask
-AllowSensitiveDeliverable` records the task with a `sensitive_deliverable`
stamp instead of rejecting it; the runner still will not run it in a lane. To
finish such a task, the operator applies the exact draft, commits on the task
branch, runs the gate, checkpoints `reviewed`, and marks it done. It is never a
lane task.

## 10. Validating the workflow

This guide is a contract, not a snapshot. The code and its self-tests are the
authority; when they disagree with this page, fix the page in the same change.
The checklist below is how a reviewer checks that the workflow has not drifted.
The workflow-audit skill applies that checklist mechanically and records drift
in the cumulative ledger [docs/audits/workflow/agreed-findings.md](../audits/workflow/agreed-findings.md).

### 10.1 Invariants

1. Under the task queue, the runner is the only actor that pushes, opens or
   merges a PR, or mutates `tasks.json`; merge and CODEOWNERS rules are in §8
   Safety rails.
2. Models stop at `reviewed`; delivery is mechanical and happens in the user
   shell.
3. One task, one branch (`feat/` or `fix/`), one PR; an intake batch may bundle
   at most 5 functions in one PR, with one commit pair and one reviewer pass per
   function.
4. Specs, baselines, and expectations are never edited to make a test pass. A
   changed fixture is a new fixture commit.
5. `.claude/**` is operator-only. A `.claude/` task is rejected at intake and
   re-blocked before a claim; an override never makes it lane-runnable.
6. Task ids are slugs; attempt and triage log filenames are sanitized.
7. Every `checks-failed` has a fingerprint, tip, and kind. Two identical
   deterministic failures on an unchanged tip are not retried.
8. Architect repair is one per distinct fingerprint, hard cap 3; the same
   fingerprint is refused.
9. A triage fix or a combined replay is path-validated and gated by the runner
   on the exact committed tip.
10. The reviewer is independent and read-only; the gate covers the exact
    reviewed tree.
11. Queue state is mutated only under the lock, through queue-control or the
    runner's execution transitions.
12. The DM tier is CI-only; a local green gate does not mean the DM tier passed.

### 10.2 Commands that validate it

Run these before merging a workflow change; all must exit 0.

```powershell
.\scripts\queue-runner.ps1 -SelfTestTooling
.\scripts\queue-runner.ps1 -SelfTestTriage
.\scripts\queue-runner.ps1 -SelfTestRepair
.\scripts\queue-runner.ps1 -SelfTestCheckWait
.\scripts\queue-runner.ps1 -SelfTestRebalance
.\scripts\queue-runner.ps1 -SelfTestLaneWorktree
.\scripts\queue-runner.ps1 -SelfTestGracefulStop
.\scripts\queue-runner.ps1 -SelfTestProcessReap
.\scripts\queue-runner.ps1 -SelfTestFixtureFreeze
.\scripts\queue-runner.ps1 -SelfTestSplit
.\scripts\queue-control.ps1 -SelfTest
.\scripts\queue-proposer.ps1 -SelfTest
.\scripts\check-fixture-freeze.ps1 -SelfTest
.\scripts\pr-state.ps1 -SelfTest
.\scripts\test.ps1 -SelfTestJobTimeout
.\scripts\check-adr-grill.ps1 -SelfTest
.\scripts\check-secrets.ps1 -SelfTest
.\scripts\check-rs-line-budget.ps1 -SelfTest
.\scripts\check-docs-export-surface.ps1 -SelfTest
.\scripts\check-agent-docs.ps1 -SelfTest
.\scripts\gate.ps1 -Base origin/main
```

### 10.3 Source-of-truth map

| Concept | Code | Self-tests | User-facing doc |
|---|---|---|---|
| Claims, lanes, delivery, merge | `scripts/queue-runner.ps1` (entry point) plus `scripts/queue-runner/` submodules (`queue-store.ps1`, `task-state.ps1`, `claude-invoke.ps1`, `lane-loop.ps1`, `delivery.ps1`, `triage.ps1`, `briefs.ps1`, `progress.ps1`, `selftest.ps1`) | `-SelfTestLaneWorktree`, `-SelfTestCheckWait`, `-SelfTestRepair`, `-SelfTestSplit` | `docs/developer/queue-lanes.md` |
| Locked queue mutations | `scripts/queue-control.ps1`, `Enter-QueueLock` | `queue-control.ps1 -SelfTest` | `docs/developer/queue-lanes.md` locking contract |
| Blocked-task recovery (`task-triage`, `task-architect`) | `Invoke-TriageTask`, `Build-TriageBrief`, `Build-ArchitectRecoveryBrief`, `Get-TriageOperatorSettlement`, `Test-TriageChildAborted`, `Invoke-TriageVerdict`, `Invoke-TriageFixVerdict`, `Invoke-ArchitectRepairRoute`, `Invoke-TriageFixGate`, `Get-TriageGatePlan`, `Format-TriageFixRefusalDetail` | `-SelfTestTriage` (`triage-brief-agent`, `triage-repair-brief-agent`, `triage-abandoned-verdict`, `triage-operator-settlement`, `triage-child-abort`), `-SelfTestTooling` (`triage-gate-scope`, `triage-gate-refusal-detail`) | `docs/developer/queue-triage.md` triage section |
| Failure fingerprints and identical guard | `Get-CiFailureFingerprint`, `Get-IdenticalDeliveryBlock` | `-SelfTestTooling` | `docs/developer/queue-progress.md` |
| Repair budget and substantive guard | `Get-ArchitectRepairRefusal`, `Invoke-ArchitectRepairRoute` | `-SelfTestTooling` (`followup-repair-route`) | `docs/developer/queue-lanes.md` |
| PR follow-up (`task-architect`, `task-pr-watcher`) | `Invoke-ArchitectPrFollowUp`, `Build-ArchitectPrFollowUpBrief`, `ConvertFrom-PrFollowUpVerdict`, `Invoke-ArchitectRepairRoute` | `-SelfTestTriage` (`pr-followup-parsing`), `-SelfTestTooling` (`followup-repair-route`) | `docs/developer/queue-lanes.md` delivery section |
| Conflict and combined replay (`task-architect` starts `task-coder` delivery repair) | `Invoke-ArchitectConflictRepair`, `Build-ArchitectConflictRepairBrief`, `Get-CombinedReplayFixRefusal` | `-SelfTestRepair` (`repair-brief-agent`), `-SelfTestTooling` | `docs/developer/queue-triage.md` conflict repair |
| `.claude/` guard | `Get-SensitiveDeliverableReason`, pre-claim guard | `-SelfTestTooling`, `queue-control.ps1 -SelfTest` | this guide §9.4 |
| Security policy, dismissed CodeQL alerts, and the cumulative security ledger | `Get-CodeQlAlertLocationClass`, `Get-CodeQlDismissalDecision`, `Invoke-CodeQlAlertDismissal`, `scripts/codeql-alerts.ps1` | `-SelfTestTooling` (`delivery-codeql-dismissal`), `check-audit-deliverable.ps1 -Prefix SEC -SelfTest` | `docs/developer/security-review.md`, `docs/developer/queue-lanes.md` CodeQL section, `docs/audits/security/agreed-findings.md` |
| Agent role boundaries | `.claude/agents/*`, runner briefs (direct repair limited to `scripts/`, `docs/`, and configuration; driver, mock, and sample code go to `task-coder`) | `-SelfTestTriage` (`triage-brief-agent`, `triage-repair-brief-agent`) | this guide, section 4.1 |
| Workflow audit (docs to code and code to docs) | the functions in the rows above, plus `Format-LogLine`, `Get-EventLogFields`, `Get-ArchitectBlockReason`, `Add-QueueTaskRecord`, `Get-SafeTaskLogId` | `-SelfTestTooling`, `-SelfTestTriage`, `-SelfTestRepair`, `-SelfTestCheckWait`, `queue-control.ps1 -SelfTest`, `check-audit-deliverable.ps1 -Prefix WFL -SelfTest` | `docs/audits/workflow/agreed-findings.md`, `docs/developer/queue-lanes.md`, `docs/developer/queue-triage.md`, `docs/developer/queue-commands.md`, `docs/developer/queue-progress.md`, this guide |
| Performance audit (hot paths, benchmark protocol, and the cumulative ledger) | `tools/perf`, `scripts/perf.ps1`, `scripts/audit.ps1 -Kind performance` | `cargo test -p flex-odbc-perf`, `check-audit-deliverable.ps1 -Prefix PRF -SelfTest` | `docs/audits/performance/agreed-findings.md`, `DEVELOPMENT.md` performance benchmark section, ADR 0016 |
| Memory audit (ownership, release paths, bounds, high-water) | `scripts/audit.ps1 -Kind memory`, `.claude/skills/memory-audit`, `memory-cartographer`, `memory-evaluator` | `check-audit-deliverable.ps1 -Prefix MEM -SelfTest`, `audit.ps1 -Kind memory -WhatIf` | `docs/audits/memory/agreed-findings.md`, `docs/archive/agent-changes/memory-audit-tool.md`, `docs/memory/memory-map.md` (ignored snapshot) |
| Backlog audit (grooming, verdicts, Priority/Effort) | `scripts/backlog-audit.ps1`, `scripts/audit.ps1 -Kind backlog`, `.claude/skills/backlog-audit`, `backlog-cartographer`, `backlog-evaluator`, `tools/backlog-dashboard/backlog_scan.py`, `scripts/update-tracking.ps1`, `scripts/check-tracking.ps1` | `check-tracking.ps1 -SelfTest`, `backlog_scan.py --self-test`, `backlog-audit.ps1 -WhatIf` | `docs/tracking/README.md`, `docs/tracking/items/`, `docs/developer/queue-commands.md` backlog audit section |
| Compliance audit (ODBC 3.5 and diagnostics) | `scripts/audit.ps1 -Kind compliance`, `.claude/skills/compliance-audit`, `compliance-cartographer`, `compliance-evaluator` | `check-audit-deliverable.ps1 -Prefix CMP -SelfTest`, `audit.ps1 -Kind compliance -WhatIf` | `docs/audits/compliance/agreed-findings.md`, `docs/compliance/compliance-map.md` (ignored snapshot) |
| FFI, ABI, and panic-safety audit | `scripts/audit.ps1 -Kind ffi`, `.claude/skills/ffi-audit`, `ffi-cartographer`, `ffi-evaluator` | `check-audit-deliverable.ps1 -Prefix FFI -SelfTest`, `audit.ps1 -Kind ffi -WhatIf` | `docs/audits/ffi/agreed-findings.md`, `docs/ffi/ffi-map.md` (ignored snapshot) |
| Design-patterns audit (module-level design) | `scripts/audit.ps1 -Kind design-patterns`, `.claude/skills/design-patterns-audit`, `design-patterns-cartographer`, `design-patterns-evaluator` | `check-audit-deliverable.ps1 -Prefix DP -SelfTest`, `audit.ps1 -Kind design-patterns -WhatIf` | `docs/audits/design-patterns/agreed-findings.md`, `docs/design-patterns/design-patterns-map.md` (ignored snapshot) |
| Concurrency audit (locks, races, async) | `scripts/audit.ps1 -Kind concurrency`, `.claude/skills/concurrency-audit`, `concurrency-cartographer`, `concurrency-evaluator` | `check-audit-deliverable.ps1 -Prefix CON -SelfTest`, `audit.ps1 -Kind concurrency -WhatIf` | `docs/audits/concurrency/agreed-findings.md`, `docs/concurrency/concurrency-map.md` (ignored snapshot) |
| Test-quality audit (assertions, flakiness, coverage) | `scripts/audit.ps1 -Kind test-quality`, `.claude/skills/test-quality-audit`, `test-quality-cartographer`, `test-quality-evaluator` | `check-audit-deliverable.ps1 -Prefix TST -SelfTest`, `audit.ps1 -Kind test-quality -WhatIf` | `docs/audits/testing/agreed-findings.md`, `docs/testing/test-quality-map.md` (ignored snapshot) |
| Wire-protocol audit (compatibility, capabilities, parity) | `scripts/audit.ps1 -Kind wire-protocol`, `.claude/skills/wire-protocol-audit`, `wire-protocol-cartographer`, `wire-protocol-evaluator` | `check-audit-deliverable.ps1 -Prefix WIR -SelfTest`, `audit.ps1 -Kind wire-protocol -WhatIf` | `docs/audits/wire/agreed-findings.md`, `docs/wire/wire-map.md` (ignored snapshot) |
| ADR grill (draft, three lenses, one counter-round, notes) | `.claude/skills/adr-grill/SKILL.md`, `.claude/agents/adr-griller.md`, `.claude/rules/adr-process.md`, `scripts/check-adr-grill.ps1` | `check-adr-grill.ps1 -SelfTest` | `docs/adr/grill-notes/0015-0017-grill-notes.md`, this guide section 5.2 |
| Repo hygiene checks (secrets, export surface, Rust line budget, agent docs, code owners) | `scripts/check-secrets.ps1`, `scripts/check-docs-export-surface.ps1`, `scripts/check-rs-line-budget.ps1`, `scripts/check-agent-docs.ps1`, `.github/CODEOWNERS` | `.\scripts\check-secrets.ps1 -SelfTest`, `.\scripts\check-docs-export-surface.ps1 -SelfTest`, `.\scripts\check-rs-line-budget.ps1 -SelfTest`, `.\scripts\check-agent-docs.ps1 -SelfTest` | `docs/developer/conformance-matrix.md`, this guide section 8 |
| Fixture freeze | `scripts/check-fixture-freeze.ps1` | `check-fixture-freeze.ps1 -SelfTest` | `docs/developer/queue-triage.md` fixture freeze section |
| Reviewer tree check | `Test-ReviewerTreeUnchanged`, `Test-FixtureFreezeForTask` | `-SelfTestFixtureFreeze` | `docs/developer/queue-triage.md` fixture freeze section |
| PR state | `scripts/pr-state.ps1` | `pr-state.ps1 -SelfTest` | `docs/developer/queue-lanes.md` PR state helper |
| Script self-tests and analyzer | `.github/workflows/ci.yml` `queue_runner_selftest` and `scripts_selftest`, `scripts/run-script-selftests.ps1`, `scripts/PSScriptAnalyzerSettings.psd1` | `.\scripts\run-script-selftests.ps1`, `.\scripts\run-script-selftests.ps1 -SelfTest`, `queue-proposer.ps1 -SelfTest`, `test.ps1 -SelfTestJobTimeout` | `docs/developer/queue-commands.md` script self-tests |

### 10.4 Change checklist

- [ ] Change the runner/control code; keep the runner the sole queue mutator
      and the only push/PR/merge actor under the task queue (merge and
      CODEOWNERS rules: §8 Safety rails).
- [ ] Add or update a self-test for the new behavior, including a negative case.
- [ ] Update `docs/developer/queue-lanes.md`, `docs/developer/queue-triage.md`,
      `docs/developer/queue-commands.md`, `docs/developer/queue-progress.md`,
      the agent file and runner brief if a role's write scope changed, and this
      guide's diagram or boundary table.
- [ ] A new ADR carries a `Grill:` line; a required grill has its notes and
      passes `check-adr-grill.ps1`.
- [ ] A new check has a `-SelfTest` and is wired into `docs_checks` and `gate.ps1`.
- [ ] A new script has a `-SelfTest` and is listed in `scripts/run-script-selftests.ps1` for `scripts_selftest` (or is a `-SelfTest*` switch on `scripts/queue-runner.ps1` for `queue_runner_selftest`, which the runner discovers);
      PSScriptAnalyzer is clean.
- [ ] Run every self-test in 10.2 and `gate.ps1 -Base origin/main`.
- [ ] Open a PR; do not push to `main`.
- [ ] After merging, a running lane reloads the new script after its next task
      (or while idle) when the primary checkout is clean and on `main`; restart
      the lane shells only if the primary is dirty or on another branch, or to
      change the window's OS environment.

### 10.5 What divergence looks like

Treat any of these as a bug, not a workaround opportunity:

- under the task queue, a model pushes, opens a PR, or merges;
- a queue write happens outside `queue-control` or the runner;
- a task id contains `/`;
- a baseline or expectation is edited to make a test pass;
- a `.claude/` task is scheduled into a lane;
- the repair budget falls back to one per task, or a retry runs the same
  deterministic failure on an unchanged tip;
- `task-triage`, `task-pr-watcher`, or the coder's delivery repair gains
  `git push`, a mutating `gh pr` command, or queue-control;
- a child's claimed gate is accepted without the runner running it;
- an ADR with `Grill: required` has no grill notes, or an `open` challenge
  states no owner question;
- an agent file and the runner brief disagree on a role's write scope; fix
  both in the same change.

## 11. What the human does

The point of the workflow is not to remove judgment. It is to spend judgment
where it matters.

- I set the direction and write or approve the ADRs. A guarded invariant changes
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

## 12. What a new contributor should know

1. Read `CLAUDE.md`, `DEVELOPMENT.md`, `BUILD.md`, and `CONTRIBUTING.md` first;
   they define the layout, test tiers, invariants, shell commands, and code
   style.
2. Run `.\scripts\test.ps1` once to see a green gate.
3. Check `.\scripts\queue-runner.ps1 -Status -Diagram` before adding work;
   files touched by two live tasks are a scheduling bug.
4. Never hand-edit `function-baselines.json`, `query-baselines.json`, or
   `test-data/expected/*.csv`; change a scenario and re-capture.
5. Never hand-edit `.local/queue/tasks.json`; use `-AddTask`, `-Checkpoint`,
   `-SetLane`, `-Block`, `-Done`, `-Unblock`, and `-Remove`.
6. When a task blocks, read `last_error`, the progress events, and the log
   under `.local/queue/logs/`; the architect recovers through `task-triage`
   first.
7. The reference decides; the capture fills the gaps.
8. If you change behavior, update the current-facing docs; history belongs in
   the ADR and git.
9. If a finding is real but out of scope, record it in
   `docs/tracking/items/<YYYY-MM>/<id>.md`; do not widen a PR.
10. If an agent is denied an action, ask; do not route around the permission
    boundary.
11. Task ids are slugs (`fix-local-dm-provisioning`, not
    `fix/local-dm-provisioning`).
12. A `.claude/` deliverable is operator-applied; do not unblock such a task
    into a lane.
13. When you change the workflow, change the code, its self-test,
    `docs/developer/queue-lanes.md`/`docs/developer/queue-triage.md`/
    `docs/developer/queue-commands.md`/`docs/developer/queue-progress.md`, and
    this guide in the same PR; run section 10.2.
14. Run the lane runners from the primary checkout on `main`; each lane uses
    its own worktree. Lanes reload in place after a runner change; restart only
    when the primary is dirty or on another branch, or to change OS env.
15. Never edit the primary checkout directly; create a worktree under
    `.worktrees\<slug>` first. `.worktrees\lane1` and `.worktrees\lane2` belong
    to the runner; remove any other worktree with
    `git worktree remove .worktrees\<slug>` and delete its branch after the PR
    merges or closes (`scripts\cleanup-local.ps1` is a backstop).
