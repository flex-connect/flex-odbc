# Second-family cold-read reviewer — applyable proposal

- Targets: new `.claude/agents/second-family-reviewer.md`,
  `.claude/agents/task-architect.md`, and `.claude/hooks/block-reviewer-writes.mjs`
  (present since PR #1191, `ca2a4bb1`, applied `docs/agent-changes/reviewer-readonly-hooks.md`).
- Status: open (operator-applied). A lane cannot write `.claude/**`.
- Contract: `docs/developer/ai-assisted-development.md` §3, §3.1, §4.1;
  `docs/workflow/agreed-findings.md` G7-1 (C1 step 1);
  `docs/deferred/archive/2026-12.md#def-2026-12-16-openrouter-model-presets-for-the-review`;
  `docs/test-specs/phase-11/second-family-reviewer.md`.
- Why: the cold-read proposer and the ADR-anchored adjudicator share one model
  family's priors. The six-ledger benchmark passed on 2026-12-19 under the
  `fable` alias; the second-family reviewer is spawned only on risky diffs,
  per the mechanical path check.
- Verification: anchors checked against `da882813` on 2026-12-19; the benchmark
  result is recorded in the deferred log.

## 1. New agent: `.claude/agents/second-family-reviewer.md`

Create the file with this exact content:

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
contains no `@preset/` or `minimax` string. The `tools:` list is read-only (no
`Write`, `Edit`, `MultiEdit`, or `NotebookEdit`).

## 2. `.claude/agents/task-architect.md` edits

Anchors checked against `da882813` on 2026-12-19.

### 2.1 Description (line 3)

Before:

```markdown
description: Use by the task-queue scheduler to own exactly one queued flex-odbc task end to end. Acts as the task architect for that task: spawns task-tester, task-coder, and task-reviewer in order, commits the fixture and implementation, runs the gate and review, and checkpoints each stage to reviewed. During blocked-task recovery it spawns task-triage (and task-coder for a repair); during delivery follow-up it spawns task-pr-watcher and returns a verdict. The runner performs the push, PR submission, checks, and merge and passes the PR number back for follow-up. May apply a minimal targeted repair itself; substantive driver behavior goes to task-coder.
```

After:

```markdown
description: Use by the task-queue scheduler to own exactly one queued flex-odbc task end to end. Acts as the task architect for that task: spawns task-tester, task-coder, and task-reviewer in order (and second-family-reviewer on risky diffs), commits the fixture and implementation, runs the gate and review, and checkpoints each stage to reviewed. During blocked-task recovery it spawns task-triage (and task-coder for a repair); during delivery follow-up it spawns task-pr-watcher and returns a verdict. The runner performs the push, PR submission, checks, and merge and passes the PR number back for follow-up. May apply a minimal targeted repair itself; substantive driver behavior goes to task-coder.
```

### 2.2 `implemented` stage bullet (lines 60-70)

This `.claude/agents/task-architect.md` wiring is operator-applied with this
draft, not a lane edit (a lane cannot write `.claude/`).

Before:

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
  gate <result>'`. Record deferrals in `docs/deferred.md`. Set `stage:
  reviewed`.
```

After:

```markdown
- `implemented` — run the mechanical risky-path check on the commit range
  (`.\scripts\check-risky-diff.ps1 -Base <base> -Head <head>`). If it exits 1
  (a changed path matches the risky-path list), spawn
  `second-family-reviewer` first with the commit range and the diff (no prior
  findings in the brief), wait, then spawn `task-reviewer` with the commit
  range; triage both reports. If the check exits 0, do not spawn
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
  `docs/deferred.md`. Set `stage: reviewed`.
```

### 2.3 One-child rule (lines 97-98)

Before:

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

### 2.4 Spawn-only rule (lines 106-110)

Before:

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

## 3. Conditional hook edit: `.claude/hooks/block-reviewer-writes.mjs`

`docs/agent-changes/reviewer-readonly-hooks.md` was applied 2026-12-31 (PR
#1191, `ca2a4bb1`); `.claude/hooks/block-reviewer-writes.mjs` is in the tree
and keys only on `task-reviewer`. Apply this edit with the rest of the draft.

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

If the operator applies this draft without `reviewer-readonly-hooks.md`, the
new agent's `tools:` list still omits `Write`/`Edit`, but the shell write guard
is absent.

## 4. Risky-path list and mechanical trigger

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
| `sdk/src/oauth/`, `sdk/src/secret.rs`, `sdk/src/session.rs`, `sdk/src/connstr.rs` | OAuth, secrets, sessions, connection strings |
| `sdk/src/odbc/descriptor/`, `sdk/src/odbc/sql_normalize/`, `sdk/src/odbc/parameters.rs` | descriptors, SQL normalization, parameter markers |
| `setup/`, `sdk/abi-tests/` | installer and ABI surface |
| `proto/`, `crates/` | wire protocol and server |
| scripts/queue-, `scripts/gate.ps1`, scripts/test | queue, gate, and test tooling |
| `scripts/check-fixture-freeze.ps1`, `scripts/check-secrets.ps1`, `scripts/check-risky-diff.ps1` | fixture, secret, and risky-diff guards |
| `.claude/`, `CLAUDE.md`, `docs/archive/agent-changes/`, `docs/developer/security-review.md` | agent rulebook and security policy |
| `.github/workflows/`, `.github/CODEOWNERS` | CI and merge policy |
| `test-data/expected/`, `tools/sqlserver-baseline/` | baselines and fixture |
| `deny.toml`, `Cargo.toml`, `Cargo.lock`, `sdk/Cargo.toml`, `setup/Cargo.toml`, `test-harness/Cargo.toml` | supply chain |

The check runs as `scripts/check-risky-diff.ps1` (also in
`docs/developer/ai-assisted-development.md` §3.1; the `.claude/agents/task-architect.md`
call at the `implemented` stage is operator-applied, not a lane edit):

```powershell
.\scripts\check-risky-diff.ps1 -Base <base> -Head <head>
.\scripts\check-risky-diff.ps1 -Paths 'sdk/src/oauth/device.rs', 'docs/README.md'
.\scripts\check-risky-diff.ps1 -SelfTest
```

## 5. Apply steps

1. Add `.claude/agents/second-family-reviewer.md` (section 1).
2. Apply the four `task-architect.md` edits (section 2).
3. If `reviewer-readonly-hooks.md` is applied, apply the hook edit (section 3).
4. Restart every lane shell and interactive session so the new agent and hook
   load.

## 6. Verification

Anchors checked against `da882813` on 2026-12-19; the benchmark result is
recorded in `docs/deferred/archive/2026-12.md` under
`DEF-2026-12-16-openrouter-model-presets-for-the-review`.

Risky-path check against the sample matrix: run
`.\scripts\check-risky-diff.ps1 -SelfTest` (expected: no match for every
non-risky sample, at least one match for every risky sample; exit 0). The
non-risky samples are `docs/developer/ai-assisted-development.md`, `docs/deferred.md`,
`docs/test-specs/phase-11/second-family-reviewer.md`,
`samples/csharp-sample/Program.cs`,
`test-harness/src/function_baseline_replay.rs`, `DEVELOPMENT.md`, and
`README.md`. The risky samples add `sdk/src/odbc/connect.rs`,
`sdk/src/platform/windows.rs`, `setup/Cargo.toml`, `test-harness/Cargo.toml`,
`sdk/abi-tests/tests/statement.rs` (moved from the non-risky set), and one
sample for every new prefix: `sdk/src/oauth/device.rs`, `sdk/src/secret.rs`,
`sdk/src/session.rs`, `sdk/src/connstr.rs`, `sdk/src/odbc/descriptor/field.rs`,
`sdk/src/odbc/sql_normalize/engine.rs`, `sdk/src/odbc/parameters.rs`,
`setup/src/installer.rs`, `sdk/abi-tests/tests/connect.rs`,
`scripts/check-fixture-freeze.ps1`, `scripts/check-secrets.ps1`, and
`scripts/check-risky-diff.ps1`. A single path can be checked with
`.\scripts\check-risky-diff.ps1 -Paths <path>`.

After applying the draft:

- `Select-String -Path .claude/agents/second-family-reviewer.md -Pattern 'model: fable'`
  matches; `Select-String -Path .claude/agents/second-family-reviewer.md -Pattern '@preset/|minimax'`
  has no match.
- `node --check .claude/hooks/block-reviewer-writes.mjs` exits 0 (when the hook
  draft is applied).
- Sample payloads piped to `block-reviewer-writes.mjs` with
  `{"agent_type":"second-family-reviewer","tool_name":"Edit","tool_input":{"file_path":"sdk/src/lib.rs"}}`
  and `{"agent_type":"second-family-reviewer","tool_name":"PowerShell","tool_input":{"command":"git commit -m x"}}`
  exit 2; `{"agent_type":"second-family-reviewer","tool_name":"PowerShell","tool_input":{"command":"cargo test -q -p flex-odbc"}}`
  exits 0.
- `.\scripts\check-agent-docs.ps1` passes.
