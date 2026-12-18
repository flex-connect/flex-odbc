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
