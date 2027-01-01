# Phase 11 — Second-family cold-read reviewer (`11-second-family-reviewer`)

Docs-only task. Branch `feat/second-family-reviewer`, lane 1. No ODBC entrypoint.

## Reference

None — docs-only task, no ODBC reference and no SQL Server capture. The
contract below and the existing repository docs are the authority.

Operator prerequisite (satisfied 2026-12-19): the operator created the
OpenRouter preset `minimax-m4-review` (model `minimax/minimax-m4`, reasoning
medium) and mapped it to the `fable` alias as
`@preset/minimax-m4-review[1m]`. The original candidate `qwen/qwen3.7-flash`
is superseded by the operator's choice; the benchmark runs under the `fable`
alias.

## Scope

Touches only `docs/archive/agent-changes/`, `docs/developer/ai-assisted-development.md`,
`docs/archive/deferred.md`, `docs/archive/deferred/open.md`,
`docs/archive/deferred/archive/2026-12.md`, and `docs/test-specs/phase-11/`. Do not
edit `.claude/`, `.github/`, `scripts/`, `sdk/`, `proto/`, `samples/`,
`test-data/`, `tools/`, or `DEVELOPMENT.md`. Do not commit. Every `.claude/`
edit is an operator-applied draft under `docs/archive/agent-changes/`.

Anchors below are against the branch base `da882813` (the current tree). The
coder re-checks every anchor before writing a draft.

## Contract

### 1. Six-ledger benchmark (run by the architect before the coder starts)

The benchmark is run by the architect, because only the architect can spawn an
agent with the `fable` model override. The coder does not run it; the coder
records the architect's measured result. The architect runs the benchmark
after the fixture commit and before spawning `task-coder`, and passes the
measured result (counts, precision, matched ledger IDs, per-finding scoring
table, pass/fail) to the coder.

#### 1.1 Candidate, tree, and source review

- **Candidate:** the `fable` alias (`@preset/minimax-m4-review[1m]`, model
  `minimax/minimax-m4`, reasoning medium).
- **Benchmark tree:** `307f4781` (the tree the 2026-12-18 G7/G8 intakes were
  verified against). The evaluator reads that tree with
  `git show 307f4781:<path>` and `git grep <pattern> 307f4781`; it does not
  switch branches or edit tracked files.
- **Source review (primary):** the `workflow-evaluator` stage-2 cold-read pass
  (`.claude/agents/workflow-evaluator.md`), because the workflow ledger is the
  agent-workflow ledger and the G7 intake is the most recent adjudication.
- **Source review (alternative):** the `architecture-evaluator` stage-2
  cold-read pass (`.claude/agents/architecture-evaluator.md`), scored against
  `docs/audits/architecture/agreed-findings.md`. The architect names which one was
  run; the primary is recommended.
- **Spawn:** the architect spawns the evaluator with the `fable` model
  override (the Agent tool's model parameter), not by editing the agent file.
  The brief tells it: benchmark tree `307f4781`; do the cold-read pass before
  reading the map, the guide, or the prior ledger; write the review to
  `docs/workflow/workflow-review.md` (or `docs/architecture/design-review.md`
  for the alternative), which is git-ignored; do not edit tracked files. The
  architect keeps the candidate review local (git-ignored) and records only
  the scoring summary in the deferred log.

#### 1.2 Scoring against the adjudicated ledgers

The architect adjudicates every finding the candidate reports (the accepted
findings in its review; the candidate's own refuted cold-read candidates are
not findings and are not scored) against both ledgers:

- `docs/audits/workflow/agreed-findings.md` — W1–W10 and the 2026-12-18 G7 intake
  G7-1..G7-24;
- `docs/audits/architecture/agreed-findings.md` — F1–F25 and the 2026-12-18 G8 intake
  G8-1..G8-33.

Each candidate finding gets exactly one disposition:

| Disposition | Meaning |
|---|---|
| `accepted` | Matches an accepted ledger finding (same defect and site), or is a new defect the architect confirms at `307f4781` (`new` + accepted). |
| `refuted` | Matches a refuted ledger finding, or the architect refutes it with a check (the check that kills it). |
| `withdrawn` | Matches a withdrawn ledger finding, or the candidate withdrew it. |
| `rejected` | Matches a rejected ledger finding, or the architect rejects it as non-actionable. |
| `already-known` | Matches a ledger finding already tracked, already fixed, accepted by design, or deferred. |

`new` is a provenance tag for a finding with no ledger match; its disposition
is `accepted` or `refuted`. A finding that matches a ledger finding in either
ledger counts as a ledger match.

Counts: `T` = total candidate findings; `A` = accepted (including
accepted-new); `R` = refuted + withdrawn + rejected; `K` = already-known;
`N` = new (accepted-new + refuted-new; already counted in `A`/`R`).
`T = A + R + K`.

Evidence check: every accepted finding must cite a `file:line` that exists at
`307f4781`; a fabricated or stale cite is refuted.

#### 1.3 Pass rule

Pass when all four hold:

1. `T >= 5` (the candidate reports at least five findings).
2. `A / (A + R) >= 0.50` (precision; already-known findings are excluded from
   the denominator).
3. At least 2 accepted findings match accepted ledger findings (W1–W10,
   G7-1..G7-24, F1–F25, or G8-1..G8-33), and at least one of those is medium
   or higher.
4. Every accepted finding's cited `file:line` exists at `307f4781` and the
   architect confirms the defect.

Fail otherwise.

#### 1.4 Recording the result

The coder records the architect's measured result in the archive entry
`DEF-2026-12-16-openrouter-model-presets-for-the-review`
(`docs/archive/deferred/archive/2026-12.md`), with:

- candidate, source review, benchmark tree, and date;
- counts `T`, `A`, `R`, `K`, `N` and precision `A / (A + R)`;
- the matched ledger IDs;
- a per-finding scoring table:

  ```markdown
  | Candidate finding | Ledger match | Disposition |
  |---|---|---|
  | <id> | <W/G/F ID or new> | <accepted|refuted|withdrawn|rejected|already-known> |
  ```

- the pass/fail result.

The coder updates `docs/archive/deferred/open.md` and `docs/archive/deferred.md` per §4.

### 2. Deliverables on pass

#### 2.1 New agent draft `docs/archive/agent-changes/second-family-reviewer.md`

Write an operator-applied draft at `docs/archive/agent-changes/second-family-reviewer.md`.
Do not edit `.claude/**`. The draft header follows
`docs/archive/agent-changes/reviewer-readonly-hooks.md`:

```markdown
# Second-family cold-read reviewer — applyable proposal

- Targets: new `.claude/agents/second-family-reviewer.md`,
  `.claude/agents/task-architect.md`, and (if
  `docs/archive/agent-changes/reviewer-readonly-hooks.md` is applied) the new
  `.claude/hooks/block-reviewer-writes.mjs`.
- Status: open (operator-applied). A lane cannot write `.claude/**`.
- Contract: `docs/developer/ai-assisted-development.md` §3, §3.1, §4.1;
  `docs/audits/workflow/agreed-findings.md` G7-1 (C1 step 1);
  `docs/archive/deferred/archive/2026-12.md#def-2026-12-16-openrouter-model-presets-for-the-review`;
  `docs/test-specs/phase-11/second-family-reviewer.md`.
- Why: the cold-read proposer and the ADR-anchored adjudicator share one model
  family's priors. The six-ledger benchmark passed on 2026-12-19 under the
  `fable` alias; the second-family reviewer is spawned only on risky diffs,
  per the mechanical path check.
- Verification: anchors checked against `da882813` on 2026-12-19; the benchmark
  result is recorded in the deferred log.
```

The draft contains the complete verbatim text of the new agent file:

```markdown
---
name: second-family-reviewer
description: Use on risky diffs after task-reviewer to cold-read the diff adversarially from a different model family; read-only, never edits.
tools: Read, Glob, Grep, PowerShell, WebFetch
model: fable
---

You are the second-family cold-read reviewer for flex-odbc. Read only. Do not
edit, commit, push, or merge.

- Read the diff cold before you read the spec, the guide, the ADR, or
  `task-reviewer`'s findings. List candidate defects from "what could go
  wrong", not "what does the design allow".
- Cover at least: adversarial input (recursion depth, quadratic or worse scans,
  unbounded sizes, invalid encodings, deeply nested constructs); guards that
  cannot fail (for every new or changed guard, name an input that makes it fail
  and the test that exercises that failure); validation gaps (for each new
  validator, state what it does not check); lifetime edges (callbacks, threads,
  raw pointers, module unload, panic across the FFI boundary); spread (when a
  defect exists at one site, grep the diff and the surrounding module for the
  same class).
- Then read the spec, the reference, the ADR, and the prior review and
  adjudicate each candidate: accepted (`file:line`), by-design (cite the rule
  or ADR), already known (cite the ledger ID), or refuted (the check that
  killed it). Only accepted candidates become findings.
- Report findings only as severity, `file:line`, and a one-line fix. If every
  check passes, one line: `pass`. Report in 40 lines or fewer.
- Do not run the gate; `task-reviewer` owns the gate. Do not edit, commit,
  push, or merge.
```

The `model:` line is the `fable` alias, never a preset id; the agent file
contains no `@preset/` or `minimax` string. The `tools:` list is read-only
(no `Write`, `Edit`, `MultiEdit`, or `NotebookEdit`).

#### 2.2 `.claude/agents/task-architect.md` before/after edits

The draft records these verbatim before/after blocks.

**Description (line 3).** Before:

```markdown
description: Use by the task-queue scheduler to own exactly one queued flex-odbc task end to end. Acts as the task architect for that task: spawns task-tester, task-coder, and task-reviewer in order, commits the fixture and implementation, runs the gate and review, and checkpoints each stage to reviewed. During blocked-task recovery it spawns task-triage (and task-coder for a repair); during delivery follow-up it spawns task-pr-watcher and returns a verdict. The runner performs the push, PR submission, checks, and merge and passes the PR number back for follow-up. May apply a minimal targeted repair itself; substantive driver behavior goes to task-coder.
```

After:

```markdown
description: Use by the task-queue scheduler to own exactly one queued flex-odbc task end to end. Acts as the task architect for that task: spawns task-tester, task-coder, and task-reviewer in order (and second-family-reviewer on risky diffs), commits the fixture and implementation, runs the gate and review, and checkpoints each stage to reviewed. During blocked-task recovery it spawns task-triage (and task-coder for a repair); during delivery follow-up it spawns task-pr-watcher and returns a verdict. The runner performs the push, PR submission, checks, and merge and passes the PR number back for follow-up. May apply a minimal targeted repair itself; substantive driver behavior goes to task-coder.
```

**`implemented` stage bullet (lines 60-70).** Before:

```markdown
- `implemented` — spawn `task-reviewer` with the commit range. Wait. When it
  returns, checkpoint `reviewer-done` with `-Detail 'review provided: <clean |
  n findings>'`, so the log records the review result. Triage findings: a
  one-line fallout fix you may apply yourself and must name in your report;
  anything substantive goes back to `task-coder` through a new Agent call, then
  the reviewer again if needed. Before a fix starts, checkpoint
  `review-fix-start` with `-Detail 'task-coder: <finding>'` (or
  `'architect: <finding>'` when you fix it yourself); after the fix commit and
  gate, checkpoint `review-fix-done` with `-Detail '<actor>: fixed <finding>;
  gate <result>'`. Record deferrals in `docs/archive/deferred.md`. Set `stage:
  reviewed`.
```

After:

```markdown
- `implemented` — run the mechanical risky-path check on the commit range
  (`git diff --name-only <base>..<head>` against the list in
  `docs/developer/ai-assisted-development.md` §3.1). If any changed path matches, spawn
  `second-family-reviewer` first with the commit range and the diff (no prior
  findings in the brief), wait, then spawn `task-reviewer` with the commit
  range; triage both reports. If no path matches, do not spawn
  `second-family-reviewer`; spawn only `task-reviewer`. Wait. When
  `task-reviewer` returns, checkpoint `reviewer-done` with `-Detail 'review
  provided: <clean | n findings>; second-family: <clean | n findings | not
  run>'`, so the log records the review result. Triage findings: a one-line
  fallout fix you may apply yourself and must name in your report; anything
  substantive goes back to `task-coder` through a new Agent call, then the
  reviewer again if needed. Before a fix starts, checkpoint `review-fix-start`
  with `-Detail 'task-coder: <finding>'` (or `'architect: <finding>'` when you
  fix it yourself); after the fix commit and gate, checkpoint `review-fix-done`
  with `-Detail '<actor>: fixed <finding>; gate <result>'`. Record deferrals in
  `docs/archive/deferred.md`. Set `stage: reviewed`.
```

**One-child rule (lines 97-98).** Before:

```markdown
- One task, one branch, one PR. Never push to `main`. Never run two
  `task-tester`/`task-coder`/`task-reviewer` children at once for this task.
```

After:

```markdown
- One task, one branch, one PR. Never push to `main`. Never run two
  `task-tester`/`task-coder`/`task-reviewer`/`second-family-reviewer` children
  at once for this task.
```

**Spawn-only rule (lines 106-110).** Before:

```markdown
- Spawn only `task-tester`, `task-coder`, `task-reviewer`, `task-triage`,
  `task-pr-watcher`, and (for an ADR task) `adr-griller`. Do not spawn
  research, planning, or other architect agents, and never a grand-subagent:
  `task-triage`, `task-pr-watcher`, and `adr-griller` are leaves, so the depth
  stops one level below you.
```

After:

```markdown
- Spawn only `task-tester`, `task-coder`, `task-reviewer`,
  `second-family-reviewer` (risky diffs only, per the mechanical check),
  `task-triage`, `task-pr-watcher`, and (for an ADR task) `adr-griller`. Do not
  spawn research, planning, or other architect agents, and never a
  grand-subagent: `task-triage`, `task-pr-watcher`, `adr-griller`, and
  `second-family-reviewer` are leaves, so the depth stops one level below you.
```

#### 2.3 Hook edit (conditional on `reviewer-readonly-hooks.md`)

`docs/archive/agent-changes/reviewer-readonly-hooks.md` is open; the hook file
`.claude/hooks/block-reviewer-writes.mjs` does not exist in the tree yet. The
new draft includes this edit to the hook, to be applied after (or together
with) `reviewer-readonly-hooks.md`:

Before:

```javascript
const agent = payload.agent_type ?? payload.agent_name ?? '';
if (agent !== 'task-reviewer') process.exit(0);
```

After:

```javascript
const agent = payload.agent_type ?? payload.agent_name ?? '';
if (agent !== 'task-reviewer' && agent !== 'second-family-reviewer') process.exit(0);
```

Also replace the two deny messages that hard-code `task-reviewer` with
`${agent}`:

```javascript
deny(`${agent} is read-only; ${tool} is not allowed.`);
```

and

```javascript
deny(`${agent} is read-only; ${pattern.name} is not allowed.`);
```

If the operator applies the new draft without `reviewer-readonly-hooks.md`,
the new agent's `tools:` list still omits `Write`/`Edit`, but the shell write
guard is absent; the draft notes this.

#### 2.4 Risky-path list and mechanical trigger

The trigger is mechanical: the architect checks the diff's touched paths
against the list; it is not the reviewer's judgment. A diff that touches none
of the listed prefixes is non-risky and must not spawn
`second-family-reviewer`.

| Path prefix | Why |
|---|---|
| `sdk/src/odbc/ffi/` | FFI boundary and C ABI |
| `sdk/src/odbc/handles/` | handle lifetime |
| `sdk/src/odbc/auth.rs`, `sdk/src/odbc/connect.rs` | authentication and connection |
| `sdk/src/odbc/diag.rs` | diagnostics |
| `sdk/src/odbc/convert/`, `sdk/src/odbc/result_set.rs` | untrusted lengths and encodings |
| `sdk/src/ipc/`, `sdk/src/sidecar.rs`, `sdk/src/transport.rs` | transport, TLS, tokens |
| `sdk/src/config.rs`, `sdk/src/launcher.rs`, `sdk/src/setup_engine/` | configuration and registry parsing |
| `sdk/src/platform.rs`, `sdk/src/platform/` | OS-specific host code |
| `proto/`, `crates/` | wire protocol and server |
| `scripts/queue-`, `scripts/gate.ps1`, `scripts/test` | queue, gate, and test tooling |
| `.claude/`, `CLAUDE.md`, `docs/archive/agent-changes/`, `docs/developer/security-review.md` | agent rulebook and security policy |
| `.github/workflows/`, `.github/CODEOWNERS` | CI and merge policy |
| `test-data/expected/`, `tools/sqlserver-baseline/` | baselines and fixture |
| `deny.toml`, `Cargo.toml`, `Cargo.lock`, `sdk/Cargo.toml`, `setup/Cargo.toml`, `test-harness/Cargo.toml` | supply chain |

The check (in `docs/developer/ai-assisted-development.md` §3.1 and referenced by the
architect file):

```powershell
$riskyPrefixes = @(
  'sdk/src/odbc/ffi/', 'sdk/src/odbc/handles/', 'sdk/src/odbc/auth.rs',
  'sdk/src/odbc/connect.rs', 'sdk/src/odbc/diag.rs', 'sdk/src/odbc/convert/',
  'sdk/src/odbc/result_set.rs', 'sdk/src/ipc/', 'sdk/src/sidecar.rs',
  'sdk/src/transport.rs', 'sdk/src/config.rs', 'sdk/src/launcher.rs',
  'sdk/src/setup_engine/', 'sdk/src/platform.rs', 'sdk/src/platform/',
  'proto/', 'crates/', 'scripts/queue-', 'scripts/gate.ps1', 'scripts/test',
  '.claude/', 'CLAUDE.md', 'docs/archive/agent-changes/', 'docs/developer/security-review.md',
  '.github/workflows/', '.github/CODEOWNERS', 'test-data/expected/',
  'tools/sqlserver-baseline/', 'deny.toml', 'Cargo.toml', 'Cargo.lock',
  'sdk/Cargo.toml', 'setup/Cargo.toml', 'test-harness/Cargo.toml'
)
$changed = @(git diff --name-only <base>..<head>)
$risky = @($changed | Where-Object {
  $p = $_
  $riskyPrefixes | Where-Object { $p.StartsWith($_, [System.StringComparison]::OrdinalIgnoreCase) }
})
if ($risky.Count -gt 0) { 'spawn second-family-reviewer' } else { 'do not spawn second-family-reviewer' }
```

**Check/test that a non-risky diff does not spawn the reviewer.** The spec
defines this sample matrix; the reviewer runs the check on each sample and
confirms the expected result. This task touches no `scripts/`, so the check is
a documented command in the guide and the architect file, not a new script.

Non-risky samples (expected: no match, no spawn):

- `docs/developer/ai-assisted-development.md`
- `docs/archive/deferred.md`
- `docs/test-specs/phase-11/second-family-reviewer.md`
- `sdk/abi-tests/tests/statement.rs`
- `samples/csharp-sample/Program.cs`
- `test-harness/src/function_baseline_replay.rs`
- `DEVELOPMENT.md`
- `README.md`

Risky samples (expected: match, spawn):

- `sdk/src/odbc/ffi/statement.rs`
- `sdk/src/odbc/handles/mod.rs`
- `sdk/src/odbc/auth.rs`
- `sdk/src/ipc/mod.rs`
- `sdk/src/sidecar.rs`
- `sdk/src/transport.rs`
- `sdk/src/config.rs`
- `sdk/src/launcher.rs`
- `sdk/src/setup_engine/dialog.rs`
- `sdk/src/odbc/diag.rs`
- `sdk/src/odbc/convert/parameter/mod.rs`
- `sdk/src/odbc/result_set.rs`
- `sdk/src/platform.rs`
- `proto/statement.proto`
- `crates/flex-odbc-proto/src/lib.rs`
- `crates/flex-odbc-server/src/lib.rs`
- `scripts/queue-runner.ps1`
- `scripts/queue-control.ps1`
- `scripts/gate.ps1`
- `scripts/test.ps1`
- `.claude/agents/task-architect.md`
- `CLAUDE.md`
- `docs/archive/agent-changes/second-family-reviewer.md`
- `docs/developer/security-review.md`
- `.github/workflows/ci.yml`
- `.github/CODEOWNERS`
- `test-data/expected/function-baselines.json`
- `tools/sqlserver-baseline/Scenarios/StatementScenarios.cs`
- `deny.toml`
- `Cargo.toml`
- `Cargo.lock`
- `sdk/Cargo.toml`

The reviewer's check:

```powershell
$riskyPrefixes = @( # the list above )
function Test-RiskyPath([string]$Path) {
  foreach ($prefix in $riskyPrefixes) {
    if ($Path.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
  }
  return $false
}
$nonRisky = @('docs/developer/ai-assisted-development.md', 'docs/archive/deferred.md',
  'docs/test-specs/phase-11/second-family-reviewer.md',
  'sdk/abi-tests/tests/statement.rs', 'samples/csharp-sample/Program.cs',
  'test-harness/src/function_baseline_replay.rs', 'DEVELOPMENT.md', 'README.md')
$risky = @('sdk/src/odbc/ffi/statement.rs', 'sdk/src/odbc/handles/mod.rs',
  'sdk/src/odbc/auth.rs', 'sdk/src/ipc/mod.rs', 'sdk/src/sidecar.rs',
  'sdk/src/transport.rs', 'sdk/src/config.rs', 'sdk/src/launcher.rs',
  'sdk/src/setup_engine/dialog.rs', 'sdk/src/odbc/diag.rs',
  'sdk/src/odbc/convert/parameter/mod.rs', 'sdk/src/odbc/result_set.rs',
  'sdk/src/platform.rs', 'proto/statement.proto',
  'crates/flex-odbc-proto/src/lib.rs', 'crates/flex-odbc-server/src/lib.rs',
  'scripts/queue-runner.ps1', 'scripts/queue-control.ps1', 'scripts/gate.ps1',
  'scripts/test.ps1', '.claude/agents/task-architect.md', 'CLAUDE.md',
  'docs/archive/agent-changes/second-family-reviewer.md', 'docs/developer/security-review.md',
  '.github/workflows/ci.yml', '.github/CODEOWNERS',
  'test-data/expected/function-baselines.json',
  'tools/sqlserver-baseline/Scenarios/StatementScenarios.cs', 'deny.toml',
  'Cargo.toml', 'Cargo.lock', 'sdk/Cargo.toml')
$bad = @($nonRisky | Where-Object { Test-RiskyPath $_ })
$missed = @($risky | Where-Object { -not (Test-RiskyPath $_) })
if ($bad.Count -eq 0 -and $missed.Count -eq 0) { 'PASS' } else { 'FAIL' }
```

### 3. Deliverables on fail

- Record the benchmark result and the rejected candidate in the archive entry
  `DEF-2026-12-16-openrouter-model-presets-for-the-review` (full scoring table
  and counts, per §1.4); keep the entry open.
- Update the `docs/archive/deferred/open.md` entry's `- Needed:` line to name the
  rejected candidate and the next alternative (`z-ai/glm-5.3-flash` or
  `mistralai/mistral-5-nano`).
- Do not write `docs/archive/agent-changes/second-family-reviewer.md`; do not add the
  `second-family-reviewer` role rows, the `fable` role, the risky-path
  subsection, or the pipeline line to `docs/developer/ai-assisted-development.md`.
- Update the `docs/developer/ai-assisted-development.md` §3.1 status line to record the
  failed benchmark, the rejected candidate, and the alternatives; the
  second-family reviewer is not wired.
- `docs/archive/deferred.md` index counts stay 90 open / 353 archive.
- The guide and the deferred log must agree on the result and the candidate.

### 4. Guide and deferred updates

#### 4.1 `docs/developer/ai-assisted-development.md`

On pass:

- §3 intro (line 64): "twenty agents" → "twenty-one agents".
- §3 role table (after the `task-reviewer` row, line 85): add

  ```markdown
  | `second-family-reviewer` (architect-dispatched) | Cold-reads a risky diff from a different model family before reading the spec, the guide, or `task-reviewer`'s findings; reports adversarial findings with `file:line` and a one-line fix. Read-only; spawned only when the diff touches the risky-path list. | No |
  ```

- §3 "No grand-subagents" bullet (lines 102-106): add the second-family
  reviewer to the architect's spawns and to the leaf list.
- §3.1 table (lines 119-123): add the `fable` row:

  ```markdown
  | `fable` | `ANTHROPIC_DEFAULT_FABLE_MODEL` | `minimax-m4-review` | `second-family-reviewer` (risky diffs only) |
  ```

- §3.1 status line (lines 147-149): replace with a status that names the
  `minimax-m4-review` preset mapped to `fable`, the passed benchmark on
  2026-12-19, the deferred-log result, and the wired `second-family-reviewer`.
- §3.1: add the risky-diff trigger subsection (the list and the check from
  §2.4) and the six-ledger benchmark summary (candidate, tree `307f4781`,
  source review, scoring buckets, pass rule, deferred-log result).
- §4 pipeline diagram (line 168): add
  `|-- second-family-reviewer: risky diffs only (cold read)` after the
  `task-reviewer` line.
- §4.1 boundaries table (after the `task-reviewer` row, line 239): add

  ```markdown
  | `second-family-reviewer` | Nothing (read-only) | Read-only checks; writes denied by the `block-reviewer-writes.mjs` hook | No | No | Any write |
  ```

On fail:

- Update only the §3.1 status line (failed benchmark, rejected candidate,
  alternatives, not wired) and the six-ledger benchmark summary; do not add
  the role rows, the `fable` role, the risky-path subsection, or the pipeline
  line. The `fable` alias row may be added with role `none (benchmark failed)`
  or omitted; the status line records the rejected candidate either way.

Do not backtick `.claude/agents/second-family-reviewer.md` or
`.claude/hooks/block-reviewer-writes.mjs` in `docs/developer/ai-assisted-development.md`:
they do not exist until the operator applies the drafts, and
`scripts/check-agent-docs.ps1` flags backticked nonexistent paths. Refer to the
draft path `docs/archive/agent-changes/second-family-reviewer.md` instead. The draft
itself may backtick the target paths.

#### 4.2 Deferred log

Per `docs/archive/deferred.md` "How to record an item":

- **Archive** (`docs/archive/deferred/archive/2026-12.md`): append the benchmark
  result and scoring table to the entry
  `DEF-2026-12-16-openrouter-model-presets-for-the-review`.
  - On pass: change the heading status from `— open` to
    `— resolved (2026-12-19, 11-second-family-reviewer)`.
  - On fail: keep `— open`; update the `Needed` line to name the rejected
    candidate and the next alternative.
- **Open** (`docs/archive/deferred/open.md`):
  - On pass: remove the four-line entry (heading, `Function`, `Needed`,
    `Detail`).
  - On fail: keep the entry; update the `- Needed:` line to name the rejected
    candidate and the next alternative.
- **Index** (`docs/archive/deferred.md`):
  - On pass: "Open items: 90" → "Open items: 89"; the archive item count stays
    353.
  - On fail: counts stay 90 open / 353 archive.

The guide §3.1 status line and the deferred log must agree on the result, the
candidate, and the task id.

## Verification

Run from the repository root in PowerShell 7:

```powershell
(Select-String -Path docs/archive/deferred/open.md -Pattern '^### DEF-').Count   # 89 on pass, 90 on fail
(Select-String -Path docs/archive/deferred/archive/*.md -Pattern '^### DEF-').Count  # 353
Select-String -Path docs/archive/deferred/archive/2026-12.md -Pattern 'DEF-2026-12-16-openrouter-model-presets-for-the-review' -Context 0,30
Select-String -Path docs/developer/ai-assisted-development.md -Pattern 'fable|second-family-reviewer|minimax-m4-review'
Select-String -Path docs/archive/agent-changes/second-family-reviewer.md -Pattern 'model: fable'  # on pass
Select-String -Path docs/archive/agent-changes/second-family-reviewer.md -Pattern '@preset/'  # no match in the agent definition block
Select-String -Path docs/developer/ai-assisted-development.md -Pattern '\.claude/agents/second-family-reviewer\.md'  # no match
.\scripts\check-agent-docs.ps1
.\scripts\check-docs-export-surface.ps1
.\scripts\gate.ps1 -Base origin/main
```

Acceptance checklist:

- [ ] Docs-only diff: only `docs/archive/agent-changes/`,
      `docs/developer/ai-assisted-development.md`, `docs/archive/deferred.md`,
      `docs/archive/deferred/open.md`, `docs/archive/deferred/archive/2026-12.md`, and
      `docs/test-specs/phase-11/second-family-reviewer.md` are changed; no
      `.claude/`, `.github/`, `scripts/`, `sdk/`, `proto/`, `samples/`,
      `test-data/`, `tools/`, or `DEVELOPMENT.md` edits.
- [ ] The benchmark result is recorded with its scoring (counts, precision,
      matched ledger IDs, per-finding table, pass/fail) in the archive entry;
      the guide §3.1 status line and the deferred log agree.
- [ ] On pass: `docs/archive/agent-changes/second-family-reviewer.md` has the new
      agent definition (`model: fable`, read-only tools, cold-read/adversarial
      instructions), the `task-architect.md` before/after edits (risky-path
      check, spawn rule, one-child rule, spawn-only rule), the conditional
      hook edit, and the verification; the guide has the `fable` row, the
      role/boundary rows, the risky-path list, and the pipeline line; the
      deferred entry is resolved and removed from `open.md`; the index open
      count is 89.
- [ ] On fail: no agent draft; the archive entry records the failed benchmark
      and the rejected candidate; the `open.md` entry stays open with the next
      alternative; the guide status line records the failure; the index counts
      stay 90/353.
- [ ] The risky-path list and the mechanical check are defined; the check
      returns no match for every non-risky sample and at least one match for
      every risky sample; a non-risky diff does not spawn the second-family
      reviewer.
- [ ] The draft has verbatim before/after blocks and a verification section
      with anchors checked against `da882813`.
- [ ] `.\scripts\check-agent-docs.ps1`,
      `.\scripts\check-docs-export-surface.ps1`, and
      `.\scripts\gate.ps1 -Base origin/main` pass (docs-only skip).
- [ ] No hand-edited baselines.

## Conflicts / pending

- The queue record's `touches` lists `docs/archive/deferred.md` but not
  `docs/archive/deferred/`; the deferred-log rules require editing
  `docs/archive/deferred/open.md` and `docs/archive/deferred/archive/2026-12.md` to record the
  benchmark result and resolve or update the entry. The architect should expand
  `touches` to include `docs/archive/deferred/` (or accept the edit).
- The benchmark is run by the architect; the coder cannot run it. The spec
  defines both the pass and fail branches; the architect must pass the measured
  result to the coder before the coder writes the draft. If the result is
  missing, the coder asks the architect through the normal channel.
- `docs/archive/agent-changes/reviewer-readonly-hooks.md` is open and
  `.claude/hooks/block-reviewer-writes.mjs` does not exist in the tree yet; the
  hook edit in §2.3 is conditional on that draft. If the new draft is applied
  without it, the new agent's `tools:` list still omits `Write`/`Edit`, but the
  shell write guard is absent.
- The guide must not backtick `.claude/agents/second-family-reviewer.md` or
  `.claude/hooks/block-reviewer-writes.mjs` (they do not exist until the
  operator applies the drafts); `scripts/check-agent-docs.ps1` flags backticked
  nonexistent paths. Refer to the draft path
  `docs/archive/agent-changes/second-family-reviewer.md` instead.
- The §3.1 table's "Preset" column names `minimax-m4-review`, consistent with
  the existing `deepseek-*` rows; the agent definition uses only `model: fable`.
  If the architect prefers not to name the preset in the guide, use "operator
  preset (mapped to `fable`)" instead.
- This task's own diff touches `docs/archive/agent-changes/` (risky) and
  `docs/developer/ai-assisted-development.md` (non-risky); the second-family reviewer is
  not yet wired, so it is not spawned for this task. The risky-path check test
  matrix includes a non-risky docs-only diff and a risky draft diff.
- The check is a documented command, not a new script, because this task's
  `touches` do not include `scripts/`. A follow-up task may add
  `scripts/check-risky-diff.ps1` with a `-SelfTest` if the architect wants the
  trigger automated.
