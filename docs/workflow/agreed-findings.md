# Workflow audit — agreed findings

Cumulative ledger of workflow-audit findings (`W` IDs). The audit compares the
human-facing workflow documents (`docs/ai-assisted-development.md`,
`docs/queue-lanes.md`, `docs/queue-progress.md`, `CLAUDE.md`, and the agent
definitions) with the queue code and its self-tests in both directions. The
code and its self-tests are the authority; a mismatch is a finding here, not a
licence to edit either side during the audit.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles, opened by the operator.

## Run header

- Date: 2026-12-14
- Base commit: `ea82a41af2e1546b392be6e3d909a17e99b2ea4b` (`origin/main` at
  run start)
- Inputs: `docs/workflow/workflow-map.md` (stage-1 cartographer, 225 lines)
  and `docs/workflow/workflow-review.md` (stage-2 evaluator: 0 high, 5 medium,
  5 low)
- Reconciliation: one counter-round — the cartographer re-verified W1–W10 and
  accepted all ten with line corrections; there were no disputes, so no
  evaluator rebuttal and no second round were needed
- Counts: **10 accepted, 0 rejected, 0 disputed, 0 withdrawn** (10 new this
  run, 10 open; nothing carried in from a prior run)
- Intake (task `7-workflow-findings-intake-20261214`): every open finding was
  re-verified against `origin/main` (`856bb527`). **9 queued, 1 not queued**
  (0 not-reproduced, 0 decision). Each `Queued as` line names the task, branch,
  and lane; W5 is operator-applied because its fix touches `.claude/`.

This is run 1 of the workflow audit. The queue code and its self-tests were
treated as the authority; this run changed no source, tests, specs, baselines,
configuration, or queue state. Each accepted finding maps to one reviewable PR
through the normal roles; this task does not queue follow-ups (the dependent
`7-workflow-findings-intake-20261214` task does).

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| W1 | medium | trust boundary | the normal-mode architect is launched with an empty runner-side denylist | runner launch (`scripts/queue-runner.ps1`) |
| W2 | medium | log/status mapping | 15 s / 30 s poll and the `[HH:mm:ss]` log line are stale; code is 10 s log4j | `docs/queue-progress.md`, `docs/queue-lanes.md` |
| W3 | medium | documented rule unenforced | `repair` requires a clean merge and a failing merged tree, but the refusal checks neither | triage repair (`Get-ArchitectRepairRefusal`) |
| W4 | medium | denylist gap | documented `git rebase`/`git merge` (and branch-rewrite) denials are missing from `--disallowedTools` | conflict-repair / PR-follow-up launch |
| W5 | medium | stale command surface | coder/queue docs name `queue-runner -Checkpoint`/`-Unblock` and `queue-planner.ps1`, which do not exist | agent files, `.claude/commands/queue.md`, docs |
| W6 | low | guard missing | `-Unblock` reopens a `done` task or clears a live `claimed` task | `scripts/queue-control.ps1` |
| W7 | low | log/event completeness | one emitted event is undocumented, one documented event has no producer, and `blocked` producers are misattributed | event table + runner writers |
| W8 | low | docs omission | the §10.2 validating-command list omits `-SelfTestRebalance` | `docs/ai-assisted-development.md` |
| W9 | low | staging-record drift | the pending `.claude/` apply-record's "before" anchors are stale | `docs/agent-changes/queue-checkpoint-command.md` |
| W10 | low | code inconsistency | the `tooling` refusal is not negation-aware, unlike `repair` | `Get-ToolingRepairRefusal` |

## Findings

### W1 — medium — normal-mode architect launched with an empty denylist

- Evidence: `scripts/queue-runner.ps1:7772` passes `@()` as the
  `DisallowedTools` argument for a normal task run, and `Invoke-Claude:1425-1428`
  omits `--disallowedTools` entirely when the list is empty. The recovery
  (`:2617-2629`), conflict-repair (`:3412-3421`), and PR-follow-up
  (`:3881-3892`) launches all pass a list; the self-tests assert only those
  lists (`:5683-5685`, `:7308-7311`). Documents: `docs/ai-assisted-development.md:163`
  and `:498-499` state the invariant that the runner alone pushes, opens PRs,
  and merges; `:374-382` names the per-machine `.claude/settings.local.json`
  allowlist as the enforcement, which is outside the repository and unverified
  here.
- Problem: the most common launch (a normal task run) has no runner-side
  denial. The invariant rests solely on a per-machine, git-ignored allowlist,
  and no self-test asserts a normal-mode list, so a misconfigured allowlist
  would go unnoticed.
- Smallest fix: pass a base deny set (push, `gh pr create|merge|comment|ready`,
  `git reset|checkout -B|branch -f`, worktree, queue-control/queue-runner) for
  the normal architect too, and add a self-test assertion for it.
- Scope: one PR in `scripts/queue-runner.ps1` plus its self-test.
- Status: resolved (fixed; `scripts/queue-runner.ps1:8871` passes `@(Get-BaseDeniedTools)`, defined at `:3894`, with self-test `normal-mode-denylist` at `:7691`).
- Queued as: `wf-w1-normal-mode-denylist` (branch `fix/normal-mode-denylist`,
  lane 1).

### W2 — medium — stale poll interval and log line

- Evidence: `docs/queue-progress.md:190-192` says `Invoke-Claude` re-reads every
  15 seconds and prints `[HH:mm:ss] <event> - <detail>`; `:470` repeats the
  15-second figure; `docs/queue-lanes.md:246` says a "30-second idle poll". The
  code uses `Start-Sleep -Seconds 10` at `scripts/queue-runner.ps1:1453` and
  `:7735`, and prints via `Get-EventLogFields` + `Write-RunnerLog` at
  `:1475-1476` (`Format-LogLine:359-364`, log4j style). `docs/queue-progress.md:225`
  already states 10 seconds, and idle lines print log4j via `Write-Stamped:464`,
  but the `:232` idle example still shows `[HH:mm:ss]`, so the same document
  contradicts itself.
- Problem: the log-format contract is wrong for the stage watchdog and the idle
  poll, and one example still shows the retired non-log4j format.
- Smallest fix: change 15 → 10 at `:190` and `:470`, 30 → 10 at
  `docs/queue-lanes.md:246`, and replace the `[HH:mm:ss]` sentence at `:192`
  and the `:232` example with the `Format-LogLine` log4j description.
- Scope: one docs-only PR touching `docs/queue-progress.md` and
  `docs/queue-lanes.md`.
- Status: open (new, W2).
- Queued as: `wf-w2-poll-log-docs` (branch `feat/poll-log-docs`, lane 2).

### W3 — medium — `repair` preconditions are documented but not enforced

- Evidence: `docs/queue-lanes.md:802-805` says a `repair` verdict is "Allowed
  only when the task is blocked at `reviewed` or `pr_open`, its branch merges
  `origin/main` textually cleanly, and the merged tree fails to build or test."
  `Get-ArchitectRepairRefusal:1832-1891` checks only the delivery stage
  (`:1833`), the repair budget (`:1837`), the substantive markers
  (`:1866-1880`), and the failure fingerprint (`:1888`); it never checks
  mergeability or that the merged tree fails. `Invoke-TriageVerdict:2501` calls
  it directly. The condition also lives only in `task-triage.md:54-58`, which
  the runner does not verify.
- Problem: a bogus `repair` verdict for a branch that already merges cleanly and
  whose tree is healthy is still routed, spending the repair budget and an agent
  hop.
- Smallest fix: require a verified conflict or a known failing-merged-tree
  signal before accepting `repair`, or downgrade the doc wording from "Allowed
  only when" to a recommendation.
- Scope: one PR (`Get-ArchitectRepairRefusal` plus a self-test, or the doc
  wording alone).
- Status: open (new, W3).
- Queued as: `wf-w3-repair-preconditions` (branch `fix/repair-preconditions`,
  lane 1); the task enforces a machine-checkable failure signal and reconciles
  the doc sentence.

### W4 — medium — documented denylist entries missing from `--disallowedTools`

- Evidence: `docs/queue-lanes.md:566-567` states the rule that `git rebase`,
  `git merge`, `git reset`, and `git push` are denied; `:722-723` says the
  follow-up child cannot "rewrite the branch". `Get-ConflictRepairDeniedTools:3412-3421`
  denies push, `gh pr`, reset, worktree, and queue-control/queue-runner but not
  `git rebase` or `git merge`; `Get-PrFollowUpDeniedTools:3881-3892` denies
  reset but not `git checkout -B` or `git branch -f`. The self-tests check only
  push / `gh pr` / reset (`:5683-5685`).
- Problem: the runner-side defense the documents promise is narrower than
  written; the brief and the out-of-repo allowlist are the only other cover.
- Smallest fix: add `Bash(git rebase:*)` and `Bash(git merge:*)` (and their
  PowerShell spellings) to the conflict-repair list, and `git checkout -B` /
  `git branch -f` to the follow-up list; extend the self-tests. Or reword the
  document to "the brief tells the child".
- Scope: one PR in `scripts/queue-runner.ps1` plus self-test, or a docs-only
  reword.
- Status: open (new, W4).
- Queued as: `wf-w4-denylist-rewrite-entries` (branch
  `fix/denylist-rewrite-entries`, lane 1); the task takes the code-enforcement
  option.

### W5 — medium — stale command surfaces name switches and scripts the tree lacks

- Evidence: `.claude/agents/task-coder.md:40,47` tells the coder to run
  `.\scripts\queue-runner.ps1 -Checkpoint ...`; `.claude/commands/queue.md:16,19`
  names `.\scripts\queue-planner.ps1` and `.\scripts\queue-runner.ps1 -Unblock`;
  `docs/ai-assisted-development.md:311-312` shows `/queue next` with no lane.
  The runner's switches are at `scripts/queue-runner.ps1:257-274` (no
  `-Checkpoint`, `-Unblock`, or `-AddTask`); `scripts/queue-control.ps1:868-883`
  owns `-Checkpoint` and `:775-791` owns `-Unblock`; `scripts/queue-planner.ps1`
  does not exist (the tool is `scripts/queue-proposer.ps1`); `/queue next`
  needs `<lane>` per `.claude/commands/queue.md:21-22`. `scripts/queue-proposer.ps1:358`
  also points at the absent `.claude/agents/queue-proposer.md` (the tree has
  `queue-planner.md`).
- Problem: a coder that follows its agent file calls a nonexistent switch, so
  its sub-stage events are not recorded unless the architect overrides the
  command. `.claude/` cannot be written by a lane, and part of the fix is
  already tracked in `docs/agent-changes/queue-checkpoint-command.md`, so this
  is operator-blocked rather than coder-fixable — but the tree is inconsistent
  now.
- Smallest fix: the operator applies the pending `agent-changes` records; change
  `docs/ai-assisted-development.md:312` to `/queue next <lane>`; reconcile the
  proposer/planner naming in `scripts/queue-proposer.ps1:358`.
- Scope: one PR for the in-repo document and agent-file text (the operator
  applies the `.claude/` edits outside the lane), plus the queued
  `agent-changes` record.
- Status: open (new, W5).
- Not queued - operator-applied: the fix touches `.claude/`, which a lane
  cannot write, and the finding cannot be split. Exact edits:
  - Apply the pending record `docs/agent-changes/queue-checkpoint-command.md`
    (after `wf-w9-agent-changes-anchors` refreshes its anchors). It retargets
    `task-coder.md`, `task-architect.md`, and `queue.md` at
    `queue-control.ps1`/`queue-proposer.ps1`, and fixes `queue.md`'s
    `queue-planner.ps1` and `queue-runner.ps1 -Unblock` lines.
  - `docs/ai-assisted-development.md:312`: change `/queue next` to
    `/queue next <lane>`.
  - Apply `docs/agent-changes/queue-proposer-agent.md`: it creates
    `.claude/agents/queue-proposer.md` and deletes `queue-planner.md`, which is
    the direction `scripts/queue-proposer.ps1:7,358` already names. Do not
    repoint the script at `queue-planner.md`.
  - Order: land W9, then apply the record and the two in-repo edits in one
    operator change.

### W6 — low — `-Unblock` has no status or claim guard

- Evidence: `docs/queue-lanes.md:307-308` describes `-Unblock` as "Retry a
  blocked task"; `docs/queue-progress.md:172-180` says only `-Unblock` returns
  an operator block to the queue and resets attempts. `scripts/queue-control.ps1:775-791`
  sets `status=pending` for any task with no `done` or `claimed` check, unlike
  `scripts/queue-runner.ps1:608-613` (`Set-TaskBlocked`), `:621-627`
  (`Set-TaskDone`), and `scripts/queue-control.ps1:831-833` (`-Remove`); the
  self-test (`scripts/queue-control.ps1:708-714`) unblocks only a blocked task.
- Problem: `-Unblock` can reopen a `done` task or clear a live `claimed` task
  out from under an in-flight runner, producing a double claim. No document
  states this bound.
- Smallest fix: refuse a `done` task and a `claimed` task (matching `-Done` and
  `-Remove`), document the refusal in `docs/queue-lanes.md`, and add a negative
  self-test.
- Scope: one PR in `scripts/queue-control.ps1` plus self-test and doc note.
- Status: open (new, W6).
- Queued as: `wf-w6-unblock-status-guard` (branch
  `fix/unblock-status-guard`, lane 1).

### W7 — low — event table incomplete and a documented event has no writer

- Evidence: `docs/queue-progress.md:67-105` and `docs/queue-lanes.md:867-870`.
  `pr-conflict-unverified` is emitted at `scripts/queue-runner.ps1:3527` but is
  absent from the table; `runner-reloaded` is documented but
  `Update-RunnerScript:1784-1806` never appends it; `Get-EventLogFields:445-446`
  maps `implemented`/`reviewed` that no production writer emits;
  `Block-Exhausted:1547-1557` blocks with no `blocked` progress event; the
  pre-claim and architect-block paths write `blocked` at `:7681` and `:7789`
  although `docs/queue-progress.md:103` attributes `blocked` to queue-control
  (`:100` already attributes a runner operator block, so the table is
  internally inconsistent).
- Problem: the documented event table does not match the code's writers and
  consumers.
- Smallest fix: add `pr-conflict-unverified` and the runner-side `blocked`
  producers to the table; either emit `runner-reloaded` in `Update-RunnerScript`
  or remove it from `docs/queue-lanes.md:867-870`.
- Scope: one PR (event-table docs, plus an emit-or-remove decision in
  `scripts/queue-runner.ps1` if chosen).
- Status: open (new, W7).
- Queued as: `wf-w7-event-table-sync` (branch `feat/event-table-sync`,
  lane 2); the task chooses the docs-only reconcile (remove the writerless
  event) rather than adding a code writer.

### W8 — low — §10.2 validating-command list omits `-SelfTestRebalance`

- Evidence: `docs/ai-assisted-development.md:524-533` lists the validating
  commands but omits `-SelfTestRebalance`; the switch exists at
  `scripts/queue-runner.ps1:269` and the suite dispatches at `:7436`;
  `docs/queue-lanes.md:291` already lists it.
- Problem: the audit-verification command list is incomplete.
- Smallest fix: add `.\scripts\queue-runner.ps1 -SelfTestRebalance` to §10.2.
- Scope: docs-only PR.
- Status: open (new, W8).
- Queued as: `wf-w8-selftest-rebalance-docs` (branch
  `feat/selftest-rebalance-docs`, lane 2).

### W9 — low — the pending `.claude/` apply-record is itself stale

- Evidence: `docs/agent-changes/queue-checkpoint-command.md:96-109` (§2b) gives
  a "before" block for `.claude/agents/task-architect.md:70-71`, but that range
  now holds the `reviewed` bullet; the `blocked` text is at `:82-85`. The record
  is stale in three more places: the inline `:58-67` reference (reviewed is
  `:70-79`); §1's `task-coder.md:33-36` "before" block, which now sits at
  `:38-45`; and §2's `task-architect.md:17-28` "before" block, which is already
  applied (the tree now uses `queue-control.ps1`).
- Problem: applying the record verbatim will fail to match and leave the host
  text unretargeted.
- Smallest fix: refresh the "before" blocks and line anchors in the record when
  the operator applies it.
- Scope: one docs-only PR (`docs/agent-changes/queue-checkpoint-command.md`).
- Status: open (new, W9).
- Queued as: `wf-w9-agent-changes-anchors` (branch
  `feat/agent-changes-anchors`, lane 2); this must land before the operator
  applies W5's record.

### W10 — low — `tooling` refusal is not negation-aware, unlike `repair`

- Evidence: `docs/queue-lanes.md:822-825` promises negation-aware marker
  matching for `repair`; the `tooling` bullet (`:838-844`) is silent.
  `Get-ToolingRepairRefusal:1677-1688` uses a plain `-match` (at `:1685`), so
  evidence such as "this is a CI wiring bug, not a spec/baseline conflict" is
  refused as substantive; `Get-ArchitectRepairRefusal:1874-1880` uses
  `Test-SubstantiveMarker` (`:1876`).
- Problem: the two refusal paths disagree, so a legitimate tooling verdict can
  be refused on a negated marker.
- Smallest fix: route `Get-ToolingRepairRefusal` through `Test-SubstantiveMarker`
  and note the behavior in the `tooling` bullet.
- Scope: one PR in `scripts/queue-runner.ps1` plus self-test and doc note.
- Status: open (new, W10).
- Queued as: `wf-w10-tooling-negation-aware` (branch
  `fix/tooling-negation-aware`, lane 1).

## Disputed — human decision required

None. The cartographer accepted all ten findings in the first counter-round;
there were no disputes, so no evaluator rebuttal or second round was required.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable)

None.

## Accepted by design (not findings)

- The §12 hand-edit prohibitions (`docs/ai-assisted-development.md:580-671`) and
  "the DM tier is CI-only" (`:518`) are policy, not queue-code guards; no
  mechanical queue check is intended.
- The `Get-SensitiveDeliverableReason` raw-`touches` rescan
  (`scripts/queue-control.ps1:191-200`, used at `scripts/queue-runner.ps1:913-919`
  and `:7673-7675`) is a deliberate belt-and-braces fallback for legacy tasks
  that have no `touches`, not a second contract.
- `Add-QueueTaskRecord` forcing `status=pending`, `pr=null`, and `attempts=0`
  (`scripts/queue-runner.ps1:1259-1277`) is the documented "adds a pending task"
  contract.
- The reviewer's independence and exact-tree gate is enforced by the agent tool
  lists and prose (`.claude/agents/task-reviewer.md:4`), not by a queue-code
  assertion, by design.
- Process rules enforced by the architect/tester/coder briefs and `CLAUDE.md`
  prose rather than queue code — one function/task/branch/PR, the fixture
  freeze, and the 3-round caps (`CLAUDE.md:164-207`, `Build-ArchitectBrief:2009`)
  — are deliberate prompt-level enforcement. They are recorded here so the
  intake task can decide whether to mechanize any of them; none is a
  contradiction between a document and the code.

## Suggested order

Ranked by risk to the workflow (a broken invariant or trust boundary first):

1. W1 — trust boundary; the normal launch has no runner-side denial.
2. W3 — a documented `repair` precondition is unenforced; budget can be spent
   on bogus repairs.
3. W4 — documented denylist entries are missing from the runner-side defense.
4. W5 — a coder that follows its agent file calls a nonexistent switch.
5. W2 — the log/status contract is stale and self-contradictory.
6. W10 — the two refusal paths disagree; legitimate tooling verdicts can be
   refused.
7. W7 — the event table drifts from its writers.
8. W6 — `-Unblock` can double-claim.
9. W8 — §10.2 command-list omission.
10. W9 — stale apply-record anchors.

## Grok review intake (2026-12-18)

Provenance: third-party review `.local/grok-reviews/07-agentic-ai-workflow-review.md`
(Grok, tree `8c03bbc4`, 2026-12-17). Three independent verifiers checked every
finding against `307f4781` (the tree after #774, #772, #773, #767, #771, #764,
#770, #775) in two rounds; the scheduler adjudicated and all six verifiers
agreed on every disposition and fix shape before this section was written.
The review's 1 Critical, 7 High, 15 Medium (M1–M10, M12–M16; the review has no
M11), and 6 Low items are adjudicated below. No source, test, spec, baseline,
or configuration changed in this intake.

| Grok | Verdict | Task |
|---|---|---|
| C1 | accepted (partial, high) | `11-merge-policy-codeowners`, `11-conformance-matrix-test-ids`; step 1 deferred |
| H1 | accepted (high) | `11-ci-gate-parity` |
| H2 | accepted (high) | `11-fixture-freeze-guard` |
| H3 | accepted (high) | `11-deferred-split`, `11-rules-split` |
| H4 | accepted (high) | `11-queue-selftest-ci` |
| H5 | accepted (partial, medium) | `11-intake-batch-rule` |
| H6 | accepted (partial, medium) | `11-workspace-lint-guardrails` |
| H7 | accepted (partial, medium) | `11-abi-tests-split`, `11-mock-sidecar-split`, `11-convert-descriptor-split`, `11-rs-line-budget`, `11-ffi-statement-split`; `queue-runner.ps1` operator-applied |
| M1 | already tracked — W5 | operator-applied |
| M2 | already fixed; residual folded | `11-ci-gate-parity` |
| M3 | accepted (medium) | `11-ci-gate-parity` |
| M4 | accepted (medium) | operator-applied draft |
| M5 | accepted (medium) | operator-applied draft |
| M6 | accepted (medium) | `11-ci-gate-parity` |
| M7 | accepted (medium) | `11-ci-gate-parity` |
| M8 | accepted (partial, low–medium) | deferred; timeout rule in operator draft |
| M9 | accepted (medium) | `11-agent-loop-bounds`; hooks/maxTurns operator-applied |
| M10 | already fixed by #774 | — |
| M12 | accepted (medium) | `11-rules-split` |
| M13 | accepted (partial, medium) | `11-sample-followup-doc`; codegen deferred |
| M14 | accepted (medium) | `11-baseline-trust-boundary` |
| M15 | accepted (medium) | `11-reviewer-tree-verification`; hooks operator-applied |
| M16 | accepted (medium) | `11-merge-policy-codeowners` |
| Low | accepted (partial) | `11-low-docs-hygiene`, `11-gitattributes-normalize`; `deny.toml` bans = S5; pre-commit folded into M9 |

### G7-1 — critical — one model reviews its own work, and merges are automatic

- Defect: the reviewer is the coder's twin model, merges are automatic, the
  docs disagree on whether an agent may merge its own PR, and
  `docs/conformance-matrix.md` "supported" cells have no test IDs.
- Evidence: `docs/claude-code-token-tuning.md:9`;
  `docs/ai-assisted-development.md:119,419`; `CLAUDE.md:205`; PRs #747–#749
  merged with 0 GitHub reviews; #749 fixed a Critical pyodbc bug
  (`is_known_c_type` omitted `SQL_C_LONG`/`SQL_C_SHORT`/`SQL_C_TINYINT`).
- Correction: the runner spawns `task-architect`, not the reviewer, and the
  reviewer is `model: opus` in frontmatter; the "one model" claim is stale for
  the agent files (see G7-10). Step 1 (different-family reviewer on risky
  diffs) is already recorded in `docs/deferred.md:2055-2068` and is blocked on
  an operator second-family preset; not tasked.
- Disposition: accepted (partial, high). Steps 2–3 (CODEOWNERS plus required
  owner review; fix the `CLAUDE.md:205` / `ai-assisted-development.md:419`
  conflict) → `11-merge-policy-codeowners`. Step 4 (every supported
  conformance-matrix cell has a test ID) → `11-conformance-matrix-test-ids`.

### G7-2 — high — CI never runs the tests of three workspace crates

- Defect: `.github/workflows/ci.yml` runs `cargo test -p flex-odbc --lib` and
  other `-p` lines; it never runs `crates/flex-odbc-server` (`src/tests.rs` 32,
  `tests/launch_material.rs` 24), `setup` (22), or
  `crates/flex-odbc-test-support` (16).
- Correction: 118 uncovered tests (server 80, setup 22, test-support 16), not
  94; `flex-odbc-oauth-callback` no longer exists. `scripts/test.ps1:579` runs
  `--workspace` locally, so the local gate covers them.
- Fix shape: add the three crates to the CI `test` job (or switch to
  `--workspace --exclude ...`), plus a guard that fails if a workspace member
  appears in neither list.
- Disposition: accepted (high) → `11-ci-gate-parity`.

### G7-3 — high — the frozen-fixture rule is not enforced on the main delivery path

- Defect: the coder can edit `test-data/expected/*`, `docs/test-specs/**`, or
  `PENDING_REPLAY` to make tests pass; the only defenses are prose, a PR
  checkbox, and a same-model reviewer. `Get-TriageFixRefusal`'s forbidden-path
  list applies only to triage fixes; the baseline marker check near
  `scripts/queue-runner.ps1:1894` matches words in the model's own text, not
  the diff.
- Fix shape: `scripts/check-fixture-freeze.ps1 -FixtureCommit <sha>` fails if
  `git diff --name-only <fixture>..HEAD` touches `test-data/expected/`,
  `docs/test-specs/`, or `tools/sqlserver-baseline/Scenarios/` unless the
  commit carries a `Fixture-Revision: <reason>` trailer; call it from the
  runner before it accepts `reviewed`. In CI, fail a PR that changes
  `test-data/expected/*.json` without also changing a scenario under
  `tools/sqlserver-baseline/Scenarios/` or a `# query:` line.
- Correction: the fallback must not use the merge-base — it includes the
  fixture commit and would false-positive; the fallback must locate the
  fixture commit or fail closed (block) when the recorded SHA is absent.
- Disposition: accepted (high) → `11-fixture-freeze-guard`.

### G7-4 — high — agents load huge files at task start and on every domain read

- Defect: `.claude/agents/task-architect.md:16` tells the architect to read
  `docs/deferred.md` (473,717 bytes); `.claude/rules/odbc-behavior.md` is
  46,801 bytes in one `##` section; `CLAUDE.md` is 22 KB; `DEVELOPMENT.md`
  92 KB; `docs/roadmap.md` 68 KB. Any read under `test-harness/**` loads both
  `odbc-behavior.md` and `wire-protocol.md` (~58 KB).
- Correction: `CLAUDE.md` is auto-loaded, so re-reading it costs duplicate
  tokens; `deferred.md` is an append target for every task, so two lanes edit
  the same file.
- Fix shape: split `docs/deferred.md` into `docs/deferred/open.md` (target
  under 30 KB) and `docs/deferred/archive/YYYY-MM.md` with stable IDs and
  `function:` tags, keeping `docs/deferred.md` as a short index so existing
  references stay valid; change the architect brief to search `open.md` and
  not re-read `CLAUDE.md`; split `odbc-behavior.md` into per-area rule files
  with narrow `paths:`; move "Task queue" and "Configuration and lifecycle"
  out of `CLAUDE.md` into `docs/queue-lanes.md` and a path-scoped
  `.claude/rules/config.md`; add a CI size budget (`CLAUDE.md` ≤ 12 KB, any
  rule file ≤ 15 KB).
- Disposition: accepted (high), split into `11-deferred-split` (deferred log
  and architect brief draft) and `11-rules-split` (rule split, `CLAUDE.md`
  shrink, M12). The `.claude/` edits are operator-applied via
  `docs/agent-changes/` drafts.

### G7-5 — high — the queue runner, the only actor that pushes and merges, is untested in CI

- Defect: `scripts/queue-runner.ps1` is 483 KB, 8,712 lines, 204 functions,
  with 8 `-SelfTest*` switches; `queue-control.ps1` 46 KB; `queue-proposer.ps1`
  29 KB; no CI job runs them; ~936 KB of PowerShell has no linter.
- Fix shape: a required `scripts_selftest` CI job (windows-latest, pwsh 7)
  running every `-SelfTest*` switch, `test.ps1 -SelfTestJobTimeout`, and the
  self-tests in `queue-proposer.ps1` and `queue-control.ps1` when `scripts/**`
  changes; `Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity
  Error,Warning` with a checked-in `PSScriptAnalyzerSettings.psd1`;
  `scripts/queue-*.ps1` in CODEOWNERS (G7-1).
- Disposition: accepted (high) → `11-queue-selftest-ci`.

### G7-6 — high — "one ODBC function per PR" is the rule, but recent PRs are large bundles

- Defect: `CLAUDE.md:183` (D18) vs PR #747 (82 files, +5,244/−430, 7
  commits), #749 (37 files, +3,369), #748 (31 files, +2,405), open #746
  (36 files, +3,705).
- Correction: the review's option (a), a CI size budget with a human
  `size-exception` label, is not adopted (no label automation); option (b) is
  adopted: amend D18 with an explicit intake-batch exception (at most N
  functions, one commit per function, one reviewer pass per commit).
- Disposition: accepted (partial, medium) → `11-intake-batch-rule` (docs-only).

### G7-7 — high — lint guardrails are narrow, and 6 of 11 crates do not opt in

- Defect: `Cargo.toml:26-32` sets only `unsafe_op_in_unsafe_fn` and
  `clippy::undocumented_unsafe_blocks`; six member manifests lack
  `[lints] workspace = true`: `crates/flex-odbc-server`,
  `crates/flex-odbc-test-support`, `samples/rust-sample`, `sdk/abi-tests`,
  `test-harness`, `tools/client-simulator`; no `clippy.toml`.
- Correction: `flex-odbc-server` has 0 unsafe; the real gap is `sdk/abi-tests`
  (1,483 unsafe) and `test-harness` (351). Adding `[lints] workspace = true`
  to those two immediately fails `undocumented_unsafe_blocks`, so the same PR
  adds SAFETY comments or a reasoned crate-level allow. `flex-odbc-oauth-callback`
  no longer exists.
- Fix shape: add `[lints] workspace = true` to the six; add `unwrap_used`,
  `expect_used`, `panic`, `todo`, `dbg_macro`, `let_underscore_must_use`,
  `let_underscore_future`, `mem_forget`, `redundant_clone`,
  `needless_pass_by_value`, `large_futures`; `clippy.toml` with
  `allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests`;
  crate-level allows with a reason where a crate cannot meet a lint yet.
- Disposition: accepted (partial, medium) → `11-workspace-lint-guardrails`,
  merged with G8-31 (E3) because both edit the root `[workspace.lints]` and
  `clippy.toml`.

### G7-8 — high — very large source files fight the agent's read and edit tools

- Defect: `sdk/src/odbc/ffi/statement.rs` 9,917 lines;
  `sdk/abi-tests/tests/statement.rs` 560 KB; `catalog.rs` 465 KB;
  `test-harness/src/bin/mock_sidecar.rs` 412 KB;
  `sdk/src/odbc/convert/parameter.rs` 253 KB; `test-harness/src/lib.rs`
  239 KB; `function_baseline_replay.rs` 226 KB;
  `sdk/src/odbc/descriptor.rs` 211 KB; `scripts/queue-runner.ps1` 483 KB.
- Correction: splitting `ffi/statement.rs` is rejected by F12 (ADR 0003 §4,
  D16 allow a per-domain FFI module); the logic-extraction parts are tasked
  separately (G8-14, G8-15, G8-24, G8-25). `queue-runner.ps1` is executed by
  the lane runner while a task edits it, so its split is operator-applied with
  both lanes stopped.
- Disposition: accepted (partial, medium) → `11-abi-tests-split`,
  `11-mock-sidecar-split`, `11-convert-descriptor-split`,
  `11-rs-line-budget`; `ffi/statement.rs` by design; `queue-runner.ps1`
  operator-applied.

### G7-9 — medium — the `/queue` command and the coder's checkpoint command are broken

- Already W5 (`docs/workflow/agreed-findings.md:146`); operator-applied via
  the two pending `docs/agent-changes/` records (`queue-checkpoint-command.md`,
  `queue-proposer-agent.md`). W9 refreshes the stale anchors. No new task.

### G7-10 — medium — model-routing docs contradict the agent files and each other

- Correction: already fixed in the agent frontmatter (`task-tester.md:5` is
  `sonnet`, `task-reviewer.md` `opus`, `task-coder.md` `sonnet`,
  `task-architect.md` `opus`, cartographers `haiku`, evaluators `opus`) and
  `docs/ai-assisted-development.md` §3.1 matches. Residual:
  `docs/claude-code-token-tuning.md:9` still says "One model only".
- Disposition: already fixed; the residual doc line is folded into
  `11-ci-gate-parity`, and the G7-11 lint can compare the routing table with
  the frontmatter.

### G7-11 — medium — agent-facing docs drift, and nothing checks them

- Defect: `deny.toml:2` says "CI runs the `security` job" (the job is
  `dependency_scan`); `docs/workflow/agreed-findings.md` W1 still says
  "Status: open" though `scripts/queue-runner.ps1:8640` passes
  `@(Get-BaseDeniedTools)`; `scripts/test.ps1` header says the default is
  sequential while `scripts/gate.ps1:147` defaults to `-Parallel`; W5.
- Fix shape: `scripts/check-agent-docs.ps1` scans `CLAUDE.md`,
  `.claude/**/*.md`, `docs/ai-assisted-development.md`, and `docs/queue-*.md`
  for script paths, `-FlagName` parameters (parsed with
  `[System.Management.Automation.Language.Parser]::ParseFile`), backticked
  repo paths, and quoted CI job names; run it in `gate.ps1` (also for
  docs-only diffs) and in CI; fix the stale items.
- Disposition: accepted (medium) → `11-ci-gate-parity`.

### G7-12 — medium — the primary-checkout guard covers only Edit/Write and fails open

- Defect: `.claude/settings.json:72` matcher `Edit|Write|MultiEdit|NotebookEdit`;
  `.claude/hooks/block-primary-checkout-edits.mjs` exits 0 on bad input,
  missing git, or no repo (lines 49, 54, 71, 114); `PowerShell(cargo fmt:*)`
  is allowed with no worktree check.
- Fix shape: a `PreToolUse` hook on `Bash|PowerShell` that blocks write
  patterns in the primary checkout (`cargo fmt` without `--check`;
  `Set-Content|Out-File|Add-Content|New-Item|Remove-Item|Move-Item|Copy-Item`;
  `git (checkout|restore|stash|commit|add|switch)`; `>` redirection); both
  hooks fail closed (exit 2); a `SessionStart` hook checks `node` and `git`.
- Disposition: accepted (medium), operator-applied draft under
  `docs/agent-changes/` (a lane cannot write `.claude/`).

### G7-13 — medium — permission deny rules are prefix-based and the committed allow list is broad

- Defect: `.claude/settings.json` denies only `git merge|rebase|reset|clean`
  and `gh issue create`; no `git push` deny; allows `PowerShell(cargo run:*)`,
  `PowerShell(mvn:*)`, `PowerShell(dotnet run:*)`; `Get-BaseDeniedTools`
  applies only to processes the runner launches.
- Fix shape: deny `git push:*`, `git -C:*`, `git branch -D:*`,
  `git worktree remove --force:*`, `gh pr merge:*`, `gh api:*`,
  `Remove-Item -Recurse:*`; narrow `cargo run:*` to the harness and perf
  forms and `mvn:*` to `mvn -B -f samples/java-sample/pom.xml:*`.
- Correction: prefix denies are bypassable; the hook from G7-12 should also
  catch `git push` to `main` patterns.
- Disposition: accepted (medium), operator-applied draft under
  `docs/agent-changes/`.

### G7-14 — medium — the proto compatibility guard silently skips in the local gate

- Defect: `crates/flex-odbc-proto/tests/schema_compat.rs:314` prints
  "skipping the proto schema guard: PROTO_COMPAT_BASE is not set" and passes;
  `scripts/gate.ps1` and `scripts/test.ps1` never set it; only the `ci.yml`
  `test` job sets `origin/main`.
- Fix shape: `gate.ps1` sets `$env:PROTO_COMPAT_BASE = $mergeBase` before
  calling `test.ps1`; the `Invoke-ParallelJobs` job definition carries an
  `Env` hashtable so the parallel tiers inherit it; document the fast form in
  `.claude/rules/wire-protocol.md` (operator draft).
- Disposition: accepted (medium) → `11-ci-gate-parity`.

### G7-15 — medium — the local gate and CI check different things

- Defect: `scripts/gate.ps1` runs `check-audit-deliverable.ps1` for six
  ledgers and workspace tests through `test.ps1`; `scripts/test.ps1:588` runs
  `check-docs-export-surface.ps1`; `.github/workflows/ci.yml` runs neither,
  but runs Driver Manager and E2E tiers the gate does not.
- Fix shape: a required `docs_checks` job in `ci.yml` (pwsh) running
  `check-audit-deliverable.ps1` for each ledger against `origin/main`,
  `check-docs-export-surface.ps1`, and `check-agent-docs.ps1`; do not skip it
  for docs-only diffs; add one line to `CLAUDE.md` listing the CI-only tiers
  and the local command for each.
- Disposition: accepted (medium) → `11-ci-gate-parity`.

### G7-16 — medium — process-global test state forces single-threaded, flaky tests

- Defect: `CLAUDE.md:38` requires `--test-threads=1`; recent flake and hang
  fixes #734, #736, #742, #743, #731.
- Correction: adopting `cargo-nextest` is a large change; deferred and
  recorded in `docs/deferred.md`. The timeout rule ("a fix that only raises a
  timeout must name the race it closes") is folded into the operator draft
  for `.claude/skills/odbc-test-author/SKILL.md`.
- Disposition: accepted (partial, low–medium), deferred.

### G7-17 — medium — no fast in-loop feedback and no turn budgets

- Defect: `.claude/settings.json` has only `PreToolUse` hooks; no agent file
  sets `maxTurns` or `effort`; `.claude/agents/task-pr-watcher.md` polls `gh`
  every 15–30 s for up to 5 minutes inside model turns.
- Fix shape: a `PostToolUse` hook (matcher `Edit|Write|MultiEdit`) running
  `rustfmt --edition 2024 <file>` on edited `.rs` files; a `Stop` hook running
  `cargo check -q -p <crate>` for changed crates; `maxTurns` on every agent;
  `scripts/pr-state.ps1` using `gh pr checks --watch` and printing the same
  JSON.
- Disposition: accepted (medium): `scripts/pr-state.ps1` and docs in
  `11-agent-loop-bounds`; hooks and `maxTurns` operator-applied draft under
  `docs/agent-changes/`.

### G7-18 — medium — fuzzing does not cover the SQL normalizer and escape rewriter

- Correction: already fixed by #774 — `fuzz/fuzz_targets/sql_normalize.rs`
  exists, `.github/workflows/fuzz.yml` runs it (`-max_total_time=120
  -timeout=5`), and `MAX_ESCAPE_DEPTH = 64` bounds recursion
  (`sdk/src/odbc/sql_normalize/mappings.rs:33`). No task.

### G7-19 — medium — path-scoped rules miss two code areas they govern

- Defect: `.claude/rules/wire-protocol.md` paths omit
  `crates/flex-odbc-server/**`; `.claude/rules/odbc-behavior.md` paths omit
  `sdk/abi-tests/**`.
- Fix shape: add both (one line each); operator-applied via
  `docs/agent-changes/` as part of `11-rules-split`.
- Disposition: accepted (medium).

### G7-20 — medium — each ODBC function forces edits across five layers and three languages

- Correction: cross-implementation conformance is by design (ADR 0015); the
  codegen half is deferred; the sample follow-up split is docs-only.
- Disposition: accepted (partial, medium) → `11-sample-followup-doc`.

### G7-21 — medium — the "never commit baselines" rule contradicts the committed tree

- Defect: `CLAUDE.md:364` says captured baselines under `test-data/expected/`
  and `tools/sqlserver-baseline/` stay local and are never committed; the
  tree has `test-data/expected/function-baselines.json` (4.78 MB),
  `query-baselines.json`, 13 files under `test-data/expected/`, and 38 under
  `tools/sqlserver-baseline/`.
- Fix shape: rewrite as "Sanitized baselines in `test-data/expected/*.json`
  and scenario sources in `tools/sqlserver-baseline/Scenarios/` are committed.
  Raw captures, DSNs, connection strings, and `SQL.LOG` files stay local."
  Add a CI secret scan on those paths.
- Correction: the scanner prints only `file:line` and the pattern name, never
  the matched value, and scans only `test-data/expected/**` and raw-capture
  patterns; `tools/sqlserver-baseline/` has 6 `Password=|PWD=` hits in C#
  source that must not be flagged.
- Disposition: accepted (medium) → `11-baseline-trust-boundary`.

### G7-22 — medium — "read-only" roles have write-capable shells

- Defect: `.claude/agents/task-reviewer.md:4` tools `Bash, PowerShell, Read,
  Glob, Grep, WebFetch`; `.claude/agents/task-pr-watcher.md:4` `Bash,
  PowerShell, Read, Grep`; `docs/ai-assisted-development.md` §4.1 says both
  "May write: Nothing (read-only)".
- Fix shape: take the shell away from `task-pr-watcher` (use
  `scripts/pr-state.ps1` from G7-17) or add a `PreToolUse` hook keyed on agent
  type; for `task-reviewer`, a hook denying `git (add|commit|checkout|restore|stash)`
  and file-writing cmdlets; the runner verifies the branch tip and
  `git status --porcelain` are unchanged after the reviewer returns.
- Disposition: accepted (medium): the runner half is
  `11-reviewer-tree-verification` (the checkpoint command captures the tip);
  the hooks are an operator-applied draft.

### G7-23 — medium — no server-side protection for the agent rulebook and CI

- Defect: no `.github/CODEOWNERS`; PR #745 changed `.claude/agents/*` and
  merged; the runner refuses lane tasks that touch `.claude/` but interactive
  sessions are not bound; `ci.yml:87` classes root `*.md`, including
  `CLAUDE.md`, as docs-only.
- Fix shape: `.github/CODEOWNERS` covering `.claude/**`, `CLAUDE.md`,
  `.github/workflows/**`, `scripts/queue-*.ps1`, `proto/`,
  `sdk/src/odbc/ffi/`, `deny.toml`, and `Cargo.toml`; require code-owner
  review on `main`; treat `CLAUDE.md` as tooling in the `changes` job.
- Disposition: accepted (medium) → `11-merge-policy-codeowners`.

### G7-24 — low — documentation and hygiene items

- `AGENTS.md` pointer, `CONTRIBUTING.md` gate alignment, `.gitattributes`,
  and MSRV pin → `11-low-docs-hygiene`.
- Correction: `.gitattributes` is scoped to `*.ps1 text eol=lf` only
  (renormalizes the 5 CRLF `.ps1` files, all lane-writable); the tree has 343
  CRLF files including 18 under `.claude/`, so full-repo normalization is
  recorded in `docs/deferred.md` as an operator item. MSRV is set to
  `rust-version = "1.100.1"` (the pinned toolchain).
- `deny.toml` `[bans]` is already tracked as security ledger S5.
- The pre-commit hook is low value; folded into G7-17 (PostToolUse rustfmt).

### Accepted by design

- **M13 cross-implementation conformance** — ADR 0015 makes the three samples
  a goal; only the follow-up split is tasked. Re-evaluated 2026-12-18: ADR 0015
  decision 1 limits the SDK's conformance obligation to the mock, the Java
  strict bar is a deliberate showcase choice, and C#/Rust are
  `--allow-unsupported` starters; the "three languages" claim is overstated,
  and the follow-up split addresses the process gap. No change.
- **H7 `ffi/statement.rs` split** — re-evaluated 2026-12-18 and moved to
  accepted: ADR 0003 §4 forbids one module per function, not one file per
  domain; `ffi/statement.rs` (9,839 lines) holds several sub-domains. Queued as
  `11-ffi-statement-split` (amends ADR 0003 §4, pure move).

### Already tracked

- **M1** — W5 (`docs/workflow/agreed-findings.md:146`), operator-applied.
- **Low `deny.toml` `[bans]`** — security ledger S5.

### Deferred

- **C1 step 1** — different-family reviewer on risky diffs; blocked on an
  operator second-family preset (`docs/deferred.md:2055-2068`).
- **M8** — `cargo-nextest` process isolation.
- **M13 codegen** — generate sample dispatcher and mock handler stubs from
  `proto/`.

### Refuted / withdrawn

No finding was wholly refuted. Sub-claims corrected: (1) H1 test count is 118,
not 94, and `flex-odbc-oauth-callback` no longer exists; (2) H6
`flex-odbc-server` has 0 unsafe, the gap is `sdk/abi-tests` and `test-harness`;
(3) M2 is already fixed in the agent frontmatter; (4) M10 is already fixed by
#774; (5) H2's fallback must not use the merge-base; (6) M5 prefix denies are
bypassable; (7) Low `.gitattributes` full-repo scope would touch 18 `.claude/`
files.

### Queue mapping

- `11-ci-gate-parity` — H1, M6, M7, M3, M2 residual.
- `11-rulebook-consolidation` — H3 (rule split, `CLAUDE.md` shrink, deferred
  log, architect brief draft), H5, M12, M13, M14 (wording), M16 (doc half),
  C1 (doc half).
- `11-repo-hygiene-checks` — M14 (scanner), C1 steps 2–4, M16 (`ci.yml`),
  H7 (line budget), H3 (size budget), H5 (PR template).
- `11-queue-runner-hardening` — H2, H4, M15 (runner half), M9 (script half)
  and the settings/hooks/timeout-rule drafts.
- `11-workspace-lint-guardrails` — H6 and G8-31 (E3).
- `11-large-file-splits` — H7 (ABI tests, mock sidecar, `convert/parameter`,
  `descriptor`).
- `11-crate-surface` — Low items (`AGENTS.md`, `CONTRIBUTING.md`,
  `.gitattributes`, `rust-version`).
- `11-ffi-statement-split` — H7 residual (`ffi/statement.rs` sub-domain split,
  ADR 0003 §4 amendment; lane 2, after `11-ffi-hot-path`).
- `11-gitattributes-normalize` — Low `.gitattributes` full-repo normalization
  (lane 2, after `11-mechanical-sweeps` and `11-adr-sidecar-client-seam`); the
  18 agent-directory files are operator-applied from a draft.
- Operator-applied: M1 (W5), M4, M5, M15 hooks, M9 hooks/maxTurns, M8
  timeout rule, H3 rule-file edits, `queue-runner.ps1` split, the 18
  agent-directory `.gitattributes` renormalizations.
- Not queued: M10, C1 step 1, M8 nextest, M13 codegen, `deny.toml` bans (S5),
  pre-commit hook.

Counts: **20 accepted** (some partial), **1 accepted by design**, **2 already
tracked**, **2 already fixed**, **3 deferred**, **0 wholly refuted**, **7
sub-claims corrected**.
