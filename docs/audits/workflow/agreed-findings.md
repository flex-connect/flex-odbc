# Workflow audit — agreed findings

Cumulative ledger of workflow-audit findings (`WFL` IDs). The audit compares the
human-facing workflow documents (`docs/ai-assisted-development.md`,
`docs/queue-lanes.md`, `docs/queue-progress.md`, `CLAUDE.md`, and the agent
definitions) with the queue code and its self-tests in both directions. The
code and its self-tests are the authority; a mismatch is a finding here, not a
licence to edit either side during the audit.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles, opened by the operator.

## Run header

### Run 2 — 2026-12-26

- Date: 2026-12-26
- Base commit: `64fbc7019557f4af922c374f5c2baa8f65728ff6` (`origin/main` at run
  start)
- Inputs: `docs/workflow/workflow-map.md` (stage-1 cartographer, 277 lines)
  and `docs/workflow/workflow-review.md` (stage-2 evaluator: 5 medium, 7 low
  new; prior WFL001–WFL010 re-verified)
- Reconciliation: one counter-round — the cartographer re-verified WFL011–WFL022 and
  accepted all twelve with line corrections; there were no disputes, so no
  evaluator rebuttal and no second round were needed
- Counts: **12 accepted, 0 rejected, 0 disputed, 0 withdrawn** (12 new this
  run)
- Cumulative: **0 carried open (WFL009 closed 2026-12-30 by task WFL009), 8 closed
  this run (WFL001–WFL006, WFL008, WFL010; WFL005 closed with residual tracked as WFL009/WFL021), 12 new
  (WFL011–WFL022), 0 disputed; WFL007 closed 2026-12-30 by task WFL007**
- Prior G7 intake re-verified: WFL056, WFL049, WFL057 still open (see Grok review
  intake)
- Grok review reconciliation (2026-12-27): `.local/grok-reviews/07-agentic-ai-workflow-review.md`
  (Pass 7 re-run, reviewed `e8b723e2`) diffed by substance; 15 matched, 9
  Grok-only added as WFL023–WFL031 (1 high, 2 medium, 6 low; 8 open, 1 fixed at
  HEAD), 20 ours-only WFL findings; see the reconciliation section at the end

This is run 2 of the workflow audit. The queue code and its self-tests were
treated as the authority; this run changed no source, tests, specs, baselines,
configuration, or queue state. Each accepted finding maps to one reviewable PR
through the normal roles; this task does not queue follow-ups.

### Run 1 — 2026-12-14

- Date: 2026-12-14
- Base commit: `ea82a41af2e1546b392be6e3d909a17e99b2ea4b` (`origin/main` at
  run start)
- Inputs: `docs/workflow/workflow-map.md` (stage-1 cartographer, 225 lines)
  and `docs/workflow/workflow-review.md` (stage-2 evaluator: 0 high, 5 medium,
  5 low)
- Reconciliation: one counter-round — the cartographer re-verified WFL001–WFL010 and
  accepted all ten with line corrections; there were no disputes, so no
  evaluator rebuttal and no second round were needed
- Counts: **10 accepted, 0 rejected, 0 disputed, 0 withdrawn** (10 new this
  run, 10 open; nothing carried in from a prior run)
- Intake (task `7-workflow-findings-intake-20261214`): every open finding was
  re-verified against `origin/main` (`856bb527`). **9 queued, 1 not queued**
  (0 not-reproduced, 0 decision). Each `Queued as` line names the task, branch,
  and lane; WFL005 is operator-applied because its fix touches `.claude/`.

This is run 1 of the workflow audit. The queue code and its self-tests were
treated as the authority; this run changed no source, tests, specs, baselines,
configuration, or queue state. Each accepted finding maps to one reviewable PR
through the normal roles; this task does not queue follow-ups (the dependent
`7-workflow-findings-intake-20261214` task does).

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| WFL001 | medium | trust boundary | the normal-mode architect is launched with an empty runner-side denylist | runner launch (`scripts/queue-runner.ps1`) |
| WFL002 | medium | log/status mapping | 15 s / 30 s poll and the `[HH:mm:ss]` log line are stale; code is 10 s log4j | `docs/queue-progress.md`, `docs/queue-lanes.md` |
| WFL003 | medium | documented rule unenforced | `repair` requires a clean merge and a failing merged tree, but the refusal checks neither | triage repair (`Get-ArchitectRepairRefusal`) |
| WFL004 | medium | denylist gap | documented `git rebase`/`git merge` (and branch-rewrite) denials are missing from `--disallowedTools` | conflict-repair / PR-follow-up launch |
| WFL005 | medium | stale command surface | coder/queue docs name `queue-runner -Checkpoint`/`-Unblock` and `queue-planner.ps1`, which do not exist | agent files, `.claude/commands/queue.md`, docs |
| WFL006 | low | guard missing | `-Unblock` reopens a `done` task or clears a live `claimed` task | `scripts/queue-control.ps1` |
| WFL007 | low | log/event completeness | one emitted event is undocumented, one documented event has no producer, and `blocked` producers are misattributed | event table + runner writers |
| WFL008 | low | docs omission | the §10.2 validating-command list omits `-SelfTestRebalance` | `docs/ai-assisted-development.md` |
| WFL009 | low | staging-record drift | the pending `.claude/` apply-record's "before" anchors are stale | `docs/agent-changes/queue-checkpoint-command.md` |
| WFL010 | low | code inconsistency | the `tooling` refusal is not negation-aware, unlike `repair` | `Get-ToolingRepairRefusal` |
| WFL011 | medium | role boundary | §4.1 names `block-reviewer-writes.mjs` and `second-family-reviewer` as applied; neither exists | `.claude/` hooks/agents, `docs/ai-assisted-development.md` |
| WFL012 | medium | trust boundary | conflict-repair brief carries raw task JSON, bypassing `Remove-CredentialText` | `scripts/queue-runner/briefs.ps1` |
| WFL013 | medium | budget / gate mapping | `Get-TriageGatePlan` docs-only mirror omits `CLAUDE.md` | `scripts/queue-runner/triage.ps1` |
| WFL014 | medium | role boundary | `Get-PrFollowUpDeniedTools` misses `MultiEdit`/`NotebookEdit` and `git worktree` | `scripts/queue-runner/briefs.ps1` |
| WFL015 | medium | documented mechanism absent | `Wait-ForChecks` has no general failed-run rerun | `scripts/queue-runner/delivery.ps1`, `docs/ai-assisted-development.md` |
| WFL016 | low | status mapping | `Get-TaskDisplayState` shows `blocked (triaging)` for settled retry-exhausted/refused | `scripts/queue-runner/task-state.ps1` |
| WFL017 | low | log/status mapping | `Get-EventLogFields` missing mappings for four events | `scripts/queue-runner/task-state.ps1` |
| WFL018 | low | log format | `queue-progress.md` log example pads the stage; `Format-LogLine` pads only the actor | `docs/queue-progress.md`, `scripts/queue-runner/queue-store.ps1` |
| WFL019 | low | guard documentation | `Test-ReviewerTreeUnchanged` accepts `operator-fixed`; `queue-lanes.md` documents only `triage-fix`/`review-fix-done` | `docs/queue-lanes.md` |
| WFL020 | low | agent file vs code | `task-architect.md` follow-up says recovery; code routes to the architect repair brief | `.claude/agents/task-architect.md` |
| WFL021 | low | stale statement | `queue-lanes.md:1518-1527` stale staging text | `docs/queue-lanes.md` |
| WFL022 | low | role boundary | `Get-TriageFixRefusal` does not forbid the CodeQL dismissal policy | `scripts/queue-runner/triage.ps1` |
| WFL023 | high | staging / doc lint | workflow fixes sit in unapplied `docs/agent-changes/` drafts; the doc lint hides drift | `docs/agent-changes/`, `scripts/check-agent-docs.ps1` |
| WFL024 | medium | stale rule content | loaded ODBC rule was stale for `SQL_ATTR_MAX_LENGTH` and async (fixed by the rules split) | `.claude/rules/odbc-attributes.md`, `.claude/rules/wire-capabilities.md` |
| WFL025 | medium | trust boundary | risky-path list for the second-family trigger misses security paths | `docs/ai-assisted-development.md`, `docs/agent-changes/second-family-reviewer.md` |
| WFL026 | low | merge policy | CODEOWNERS `scripts/queue-*.ps1` does not cover `scripts/queue-runner/*.ps1` | `.github/CODEOWNERS` |
| WFL027 | low | docs drift | `CONTRIBUTING.md` tells contributors to use `.worktrees/lane<N>` | `CONTRIBUTING.md` |
| WFL028 | low | docs drift | `CLAUDE.md` clippy command omits `--exclude flex-odbc-perf` | `CLAUDE.md`, `scripts/gate.ps1` |
| WFL029 | low | docs drift | PR template and `task-reviewer.md` still say record deferrals in `docs/deferred.md` | `.github/PULL_REQUEST_TEMPLATE.md`, `.claude/agents/task-reviewer.md` |
| WFL030 | low | guard gap | `Test-ReviewerTreeUnchanged` returns OK without checking working-tree status after a recorded fix | `scripts/queue-runner/delivery.ps1` |
| WFL031 | low | lint coverage | `fuzz`, `installer/custom-action`, and `tools/dm-proxy` are outside the workspace lints | `Cargo.toml`, `installer/custom-action/Cargo.toml`, `tools/dm-proxy/Cargo.toml` |

## Findings

### WFL001 — medium — normal-mode architect launched with an empty denylist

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
- Status: fixed (run 2 re-verified: `scripts/queue-runner.ps1:856` passes
  `@(Get-BaseDeniedTools)`; `scripts/queue-runner/briefs.ps1:461-474`; self-test
  `normal-mode-denylist` at `scripts/queue-runner/selftest.ps1:2973-2999`).
- Queued as: `wf-w1-normal-mode-denylist` (branch `fix/normal-mode-denylist`,
  lane 1).

### WFL002 — medium — stale poll interval and log line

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
- Status: fixed (run 2 re-verified: `docs/queue-progress.md:30-65,225` now says
  10 s and log4j; `scripts/queue-runner/claude-invoke.ps1:343`;
  `scripts/queue-runner.ps1:776-801`; stale 15/30 s and `[HH:mm:ss]` absent).
- Queued as: `wf-w2-poll-log-docs` (branch `feat/poll-log-docs`, lane 2).

### WFL003 — medium — `repair` preconditions are documented but not enforced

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
- Status: fixed (run 2 re-verified: `Get-ArchitectRepairRefusal` at
  `scripts/queue-runner/triage.ps1:481-494` requires a `pr-conflict` event or a
  delivery-failure fingerprint; self-test `architect-repair-budget` at
  `scripts/queue-runner/selftest.ps1:2023-2128`).
- Queued as: `wf-w3-repair-preconditions` (branch `fix/repair-preconditions`,
  lane 1); the task enforces a machine-checkable failure signal and reconciles
  the doc sentence.

### WFL004 — medium — documented denylist entries missing from `--disallowedTools`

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
- Status: fixed (run 2 re-verified: `Get-ConflictRepairDeniedTools` at
  `scripts/queue-runner/briefs.ps1:481-482` denies `git rebase`/`git merge`;
  `Get-PrFollowUpDeniedTools` at `:547-548` denies `git checkout -B`/`git
  branch -f`; self-tests at `scripts/queue-runner/selftest.ps1:669-674` and
  `:3904-3909`).
- Queued as: `wf-w4-denylist-rewrite-entries` (branch
  `fix/denylist-rewrite-entries`, lane 1); the task takes the code-enforcement
  option.

### WFL005 — medium — stale command surfaces name switches and scripts the tree lacks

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
- Status: fixed in `.claude/` (run 2 re-verified: `.claude/` has no
  `queue-runner.ps1 -Checkpoint`/`-Unblock`/`-AddTask` or `queue-planner.ps1`;
  `.claude/agents/queue-proposer.md` exists; `docs/ai-assisted-development.md:539`
  shows `/queue next <lane>`). Residual stale staging text was tracked as WFL009
  (closed 2026-12-30, task WFL009).
- Not queued - operator-applied: the fix touches `.claude/`, which a lane
  cannot write, and the finding cannot be split. Exact edits:
  - Applied the record `docs/agent-changes/queue-checkpoint-command.md`
    (2026-12-24; anchors refreshed by task WFL009, 2026-12-30). It retargets
    `task-coder.md`, `task-architect.md`, and `queue.md` at
    `queue-control.ps1`/`queue-proposer.ps1`, and fixes `queue.md`'s
    `queue-planner.ps1` and `queue-runner.ps1 -Unblock` lines.
  - `docs/ai-assisted-development.md:312`: change `/queue next` to
    `/queue next <lane>`.
  - Applied `docs/agent-changes/queue-proposer-agent.md` (2026-12-24): it
    creates `.claude/agents/queue-proposer.md` and deletes `queue-planner.md`,
    which is the direction `scripts/queue-proposer.ps1:7,358` already names. Do
    not repoint the script at `queue-planner.md`.
  - Order: the record and the two in-repo edits were applied in one operator
    change (2026-12-24); WFL009 refreshed the record's anchors (2026-12-30).
- Grok cross-reference (2026-12-27): Grok 2026-12-24 M1 (matched; fixed at
  HEAD — `queue.md` and `task-coder.md` now name `queue-proposer.ps1` and
  `queue-control.ps1`; Grok reviewed `e8b723e2` before the fix).

### WFL006 — low — `-Unblock` has no status or claim guard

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
- Status: fixed (run 2 re-verified: `scripts/queue-control.ps1:990-1013` refuses
  `done` at `:996-998` and `claimed` at `:999-1001`; self-test
  `unblock-status-guard` at `scripts/queue-control.ps1:849`).
- Queued as: `wf-w6-unblock-status-guard` (branch
  `fix/unblock-status-guard`, lane 1).

### WFL007 — low — event table incomplete and a documented event has no writer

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
- Status: fixed (2026-12-30, task WFL007): `docs/queue-progress.md` adds the
  `sub-item-excluded` row (queue-control `-ExcludeSubItem`, operator/ready),
  the `implemented`/`reviewed` rows (architect `-Checkpoint` stage
  transitions), and the `codeowners-merge-refused`, `fixture-freeze-blocked`,
  and `reviewer-tree-violation` rows; documents the reader-only legacy
  `runner-reloaded` boundary; and confirms the `blocked` row covers the
  attempts-exhausted status-only block (`Block-Exhausted`, stale-claim
  reclaim, `Set-TaskFailure`, and the delivery failure path).
  `docs/queue-lanes.md` notes the legacy `runner-reloaded` boundary in the
  identical-delivery guard. No code change.
- Queued as: task WFL007 (branch `feat/w7-event-table-residual`, lane 2); the task
  chooses the docs-only reconcile (remove the writerless event) rather than
  adding a code writer.

### WFL008 — low — §10.2 validating-command list omits `-SelfTestRebalance`

- Evidence: `docs/ai-assisted-development.md:524-533` lists the validating
  commands but omits `-SelfTestRebalance`; the switch exists at
  `scripts/queue-runner.ps1:269` and the suite dispatches at `:7436`;
  `docs/queue-lanes.md:291` already lists it.
- Problem: the audit-verification command list is incomplete.
- Smallest fix: add `.\scripts\queue-runner.ps1 -SelfTestRebalance` to §10.2.
- Scope: docs-only PR.
- Status: fixed (run 2 re-verified: `docs/ai-assisted-development.md:786` lists
  `.\scripts\queue-runner.ps1 -SelfTestRebalance`).
- Queued as: `wf-w8-selftest-rebalance-docs` (branch
  `feat/selftest-rebalance-docs`, lane 2).

### WFL009 — low — the pending `.claude/` apply-record is itself stale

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
- Status: fixed (2026-12-30, task WFL009): the record is marked applied 2026-12-24
  (PR #966, `f0b016e1`); §1, §2b, §3, and §4/§4b are marked already applied
  with refreshed anchors and current-tree text; `queue-proposer-agent.md` is
  marked applied.
- Queued as: task WFL009 (branch `feat/w9-agent-changes-anchors-refresh`, lane 2).
- Resolved (2026-12-30, task WFL009): `docs/agent-changes/queue-checkpoint-command.md`
  marks all sections applied with current anchors (`task-coder.md:40-43`,
  `task-architect.md:24-36` and `:91-95`, `queue.md:5-14` and `:18-33`,
  `document-audit/SKILL.md:151-154` and `:155-156`);
  `docs/agent-changes/queue-proposer-agent.md` is marked applied 2026-12-24.
  No code change.

### WFL010 — low — `tooling` refusal is not negation-aware, unlike `repair`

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
- Status: fixed (run 2 re-verified: `Get-ToolingRepairRefusal` at
  `scripts/queue-runner/triage.ps1:320-332` uses `Test-SubstantiveMarker`;
  self-test `tooling-repair-helpers` at `scripts/queue-runner/selftest.ps1:2971`).
- Queued as: `wf-w10-tooling-negation-aware` (branch
  `fix/tooling-negation-aware`, lane 1).

### WFL011 — medium — §4.1 names `block-reviewer-writes.mjs` and `second-family-reviewer` as applied; neither exists

- Evidence: `docs/ai-assisted-development.md:344-345` ("writes denied by the
  `block-reviewer-writes.mjs` hook"), `:86` (`second-family-reviewer` row),
  `:110-113` (spawn list), `:165-167` ("wired through the operator-applied
  draft"). `.claude/hooks/` contains only `block-agent-worktree-isolation.mjs`,
  `block-primary-checkout-edits.mjs`, `read-guard.mjs`; `.claude/agents/` has no
  `second-family-reviewer.md`; drafts
  `docs/agent-changes/reviewer-readonly-hooks.md:5` and
  `docs/agent-changes/second-family-reviewer.md:7` are `Status: open`;
  `.claude/agents/task-reviewer.md:4` and `.claude/agents/task-pr-watcher.md:4`
  still have write-capable shells.
- Problem: the guide describes a read-only enforcement hook and a role that are
  not in the tree; the reviewer and PR-watcher still have write-capable shells.
- Smallest fix: reword §4.1 to say the hook and `second-family-reviewer` are
  pending the operator-applied drafts, or apply the drafts.
- Scope: one docs-only PR (or operator-applied `.claude/` drafts).
- Status: fixed (2026-12-30, task WFL011): `docs/ai-assisted-development.md`
  §3/§3.1/§4.1 describe the `block-reviewer-writes.mjs` hook and
  `second-family-reviewer` as pending the operator-applied drafts; the
  risky-diff trigger is `scripts/check-risky-diff.ps1` with `-SelfTest`.
  Related prior: WFL056, WFL049.
- Grok cross-reference (2026-12-27): Grok 2026-12-24 H1 and M7 (matched; no
  `second-family-reviewer` or `block-reviewer-writes.mjs` in the tree; the
  reviewer and PR-watcher still have write-capable shells).

### WFL012 — medium — conflict-repair brief carries raw task JSON, bypassing `Remove-CredentialText`

- Evidence: `docs/ai-assisted-development.md:675` ("`Remove-CredentialText`
  scrubs keys, tokens, passwords, JWTs, and URL userinfo from errors, progress
  details, and briefs"); `scripts/queue-runner/briefs.ps1:383`
  `$taskJson = $Task | ConvertTo-Json -Depth 10` (raw `notes`/`last_error`);
  `Get-TaskCompact` at `:96-107` scrubs and is used at `:490` but not here.
- Problem: a credential in `notes` or `last_error` reaches the conflict-repair
  brief unscrubbed.
- Smallest fix: use `Get-TaskCompact $Task` at `briefs.ps1:383`.
- Scope: one PR in `scripts/queue-runner/briefs.ps1` plus a self-test.
- Status: fixed (2026-12-30, task WFL012): `Build-ArchitectConflictRepairBrief`
  uses `Get-TaskCompact $Task`; self-test `repair-brief-credentials` in
  `scripts/queue-runner/selftest.ps1`.

### WFL013 — medium — `Get-TriageGatePlan` docs-only mirror omits `CLAUDE.md`

- Evidence: `docs/ai-assisted-development.md:673` ("docs 5 minutes, Java sample
  12 minutes, otherwise the full D3 gate with 20"); `scripts/queue-runner/triage.ps1:555-568`
  mirrors `Test-DocsOnly` but omits `CLAUDE.md`; `scripts/gate.ps1:62` treats
  `CLAUDE.md` as non-docs.
- Problem: a triage fix touching `CLAUDE.md` is classified docs-only (5-minute
  timeout) while `gate.ps1` runs the full Rust gate, risking a timeout.
- Smallest fix: add `$path -eq 'CLAUDE.md'` to the non-docs condition at
  `triage.ps1:560-561`.
- Scope: one PR in `scripts/queue-runner/triage.ps1` plus a self-test.
- Status: fixed (2026-12-30, task WFL013): `Get-TriageGatePlan` treats
  `CLAUDE.md` as non-docs; self-test assertions in `triage-gate-scope` in
  `scripts/queue-runner/selftest.ps1`.

### WFL014 — medium — `Get-PrFollowUpDeniedTools` misses `MultiEdit`/`NotebookEdit` and `git worktree`

- Evidence: `docs/ai-assisted-development.md:340` (task-pr-watcher read-only);
  `scripts/queue-runner/briefs.ps1:501` ("Do not edit, commit, push, merge,
  comment, or mutate the queue"); `scripts/queue-runner/briefs.ps1:538-552`
  denies `Write`, `Edit` but not `MultiEdit`, `NotebookEdit`, or `git worktree`;
  applied at `scripts/queue-runner/delivery.ps1:1681-1682`.
- Problem: the follow-up architect can still edit files via
  `MultiEdit`/`NotebookEdit` and create/remove worktrees, contrary to the
  brief's "Do not edit".
- Smallest fix: add `'MultiEdit', 'NotebookEdit'` and
  `'Bash(git worktree:*)', 'PowerShell(git worktree:*)'` to
  `Get-PrFollowUpDeniedTools`.
- Scope: one PR in `scripts/queue-runner/briefs.ps1` plus a self-test.
- Status: fixed (2026-12-30, task WFL012): `Get-PrFollowUpDeniedTools` denies
  `MultiEdit`, `NotebookEdit`, and `git worktree`; self-test assertions in
  `pr-followup-parsing` in `scripts/queue-runner/selftest.ps1`.

### WFL015 — medium — `Wait-ForChecks` has no general failed-run rerun

- Evidence: `docs/ai-assisted-development.md:667` ("reruns a failed run a
  limited number of times"); `scripts/queue-runner/delivery.ps1:1706-1837` has
  no general rerun; `gh run rerun` appears only at `:342,346` in the CodeQL
  dismissal path.
- Problem: the doc promises a bounded rerun for CI flakes; the code only reruns
  for CodeQL dismissal.
- Smallest fix: reword §9 row 667 to "dismisses a CodeQL-only failure and reruns
  that run once; otherwise waits within bounded budgets", or add a bounded
  rerun.
- Scope: one docs-only PR (or one PR in `delivery.ps1` plus a self-test).
- Status: fixed (2026-12-30, task WFL015): `docs/ai-assisted-development.md` §9
  CI-flake row now says the runner dismisses a CodeQL-only failure and reruns
  that run once, otherwise waits within bounded budgets; no code change.

### WFL016 — low — `Get-TaskDisplayState` shows `blocked (triaging)` for settled retry-exhausted/refused

- Evidence: `docs/queue-lanes.md:395-398` ("`blocked (triaging)` ... while
  triage/recovery is still in progress"); `scripts/queue-runner/task-state.ps1:26-28,36`
  only match `^triage (escalate|skip|defer)`; `scripts/queue-runner/triage.ps1:959,968`
  set `last_error` to `triage retry refused`/`triage retry budget exhausted`
  and append a `triage` event, so `Test-TaskNeedsTriage` returns false
  (settled).
- Problem: the display says triaging though triage is settled.
- Smallest fix: add `^triage retry (budget exhausted|refused)` to the operator
  match in `Get-TaskDisplayState:26-28` and `:36`, or document the display.
- Scope: one PR in `scripts/queue-runner/task-state.ps1` plus a self-test.
- Status: fixed (2026-12-30, task WFL016): `Get-TaskDisplayState` matches
  `^triage retry (budget exhausted|refused)` in both `last_error` and the
  trailing `triage` progress event; self-test assertions in `display-state` in
  `scripts/queue-runner/selftest.ps1`.

### WFL017 — low — `Get-EventLogFields` missing mappings for four events

- Evidence: `docs/queue-progress.md:54-58` ("The status is an action or state
  ... not a duplicate of the message"); events at `:126,136,139`;
  `scripts/queue-control.ps1:1154`; `scripts/queue-runner/task-state.ps1:63-97`
  default `Actor='runner'; Stage=$Event`; no mapping for
  `pr-conflict-unverified`, `triage-invalid`, `repair-no-fix`,
  `sub-item-excluded`.
- Problem: the log line shows `runner: pr-conflict-unverified - ...` instead of
  a status like `pr`; `sub-item-excluded` is written by queue-control but logs
  as runner.
- Smallest fix: add mappings (e.g., `pr-conflict-unverified` → runner/pr,
  `triage-invalid` → triage/triage, `repair-no-fix` → runner/blocked,
  `sub-item-excluded` → operator/ready).
- Scope: one PR in `scripts/queue-runner/task-state.ps1` plus a self-test.
- Status: fixed (2026-12-30, task WFL016): `Get-EventLogFields` maps
  `pr-conflict-unverified` (runner/pr), `triage-invalid` (triage/triage),
  `repair-no-fix` (runner/blocked), and `sub-item-excluded` (operator/ready);
  self-test assertions in `log-format` in `scripts/queue-runner/selftest.ps1`.

### WFL018 — low — `queue-progress.md` log example pads the stage; `Format-LogLine` pads only the actor

- Evidence: `docs/queue-progress.md:37,51` (`task      -`); `:33-34` says the
  actor column is padded; `scripts/queue-runner/queue-store.ps1:35-43`
  (`"{0} {1,-9}: {2} - {3}"` pads only actor); comment `:35-36` says "actor and
  stage are padded"; self-test `log-format` at
  `scripts/queue-runner/selftest.ps1:2671-2697` expects unpadded stage.
- Problem: the example and comment contradict the code.
- Smallest fix: change the example lines to `task -` and the comment to "actor
  padded".
- Scope: one docs-only PR (plus the comment in `queue-store.ps1`).
- Status: fixed (2026-12-30, task WFL018): `docs/queue-progress.md` example lines
  now show `task -` and the `Format-LogLine` comment says only the actor is
  padded; no behavior change.

### WFL019 — low — `Test-ReviewerTreeUnchanged` accepts `operator-fixed`; `queue-lanes.md` documents only `triage-fix`/`review-fix-done`

- Evidence: `docs/queue-lanes.md:1082-1104`; `scripts/queue-runner/delivery.ps1:2063`
  (`$eventName -eq 'review-fix-done' -or $eventName -eq 'operator-fixed'`);
  self-test `reviewer-tree-operator-fixed-flow` at
  `scripts/queue-runner/selftest.ps1:4990`.
- Problem: the documented guard description omits the `operator-fixed`
  exception.
- Smallest fix: add the `operator-fixed` case to `queue-lanes.md:1082-1104`.
- Scope: one docs-only PR.
- Status: fixed (2026-12-30, task WFL019): `docs/queue-lanes.md` documents the
  `operator-fixed` exception in `Test-ReviewerTreeUnchanged`; no behavior
  change.

### WFL020 — low — `task-architect.md` follow-up says recovery; code routes to the architect repair brief

- Evidence: `.claude/agents/task-architect.md:164-168` ("The runner blocks the
  task and starts you again in recovery"); `scripts/queue-runner/delivery.ps1:2288-2307`
  calls `Invoke-ArchitectRepairRoute` (`scripts/queue-runner/triage.ps1:512-543`:
  `pending` at `implemented`, `architect-repair` event);
  `Build-ArchitectRepairBrief` at `scripts/queue-runner/briefs.ps1:5-66` is the
  "architect repair" mode, not `Build-ArchitectRecoveryBrief:239-378`.
- Problem: the agent file describes the wrong mode; the architect may expect
  the recovery brief.
- Smallest fix: reword `task-architect.md:164-168` to say the runner routes to
  the architect repair brief (one per distinct fingerprint, cap 3).
  Operator-applied (`.claude/`).
- Scope: one operator-applied `.claude/` edit (or a `docs/agent-changes`
  record).
- Status: fixed (2026-12-31, task WFL020):
  `docs/agent-changes/task-architect-repair-brief.md` carries the exact
  operator-applied wording for `.claude/agents/task-architect.md:177-181`; no
  behavior change.

### WFL021 — low — `queue-lanes.md:1518-1527` stale staging text

- Evidence: `docs/queue-lanes.md:1518-1527` says
  `.claude/agents/queue-proposer.md` is "proposed" and the lane-next edits are
  pending; `.claude/agents/queue-proposer.md` exists;
  `.claude/commands/queue.md:29-31` has lane next; `docs/queue-progress.md:528-529`
  says applied 2026-12-24.
- Problem: stale staging text; residual of WFL005.
- Smallest fix: update `queue-lanes.md:1518-1527` to say the proposer file is
  applied and only the remaining drafts are pending.
- Scope: one docs-only PR.
- Status: fixed (2026-12-30, task WFL019): `docs/queue-lanes.md` says the
  `queue-proposer.md` rename and the lane-next/checkpoint edits are applied and
  only the remaining drafts are pending; no behavior change.

### WFL022 — low — `Get-TriageFixRefusal` does not forbid the CodeQL dismissal policy

- Evidence: `.claude/agents/task-triage.md:18-19` ("Do not change ... the CodeQL
  dismissal policy"); `docs/ai-assisted-development.md:338` (task-triage denied
  list omits it); `scripts/queue-runner/triage.ps1:216-240` forbidden list is
  `.claude/`, `test-data/expected/`, `docs/test-specs/`, `proto/`,
  `.github/workflows/`, scripts outside touches; `docs/security-review.md:78`
  is the policy; contrast `scripts/queue-runner/delivery.ps1:2336-2339` checks
  tooling-fix diffs for the policy pattern.
- Problem: a triage `fix` touching `docs/security-review.md` would be accepted,
  contrary to the agent file.
- Smallest fix: add `docs/security-review.md` to the forbidden list at
  `triage.ps1:216` and to the §4.1 task-triage row.
- Scope: one PR in `scripts/queue-runner/triage.ps1` plus a self-test and the
  §4.1 row.
- Status: fixed (2026-12-30, task WFL022): `docs/security-review.md` is in the
  `Get-TriageFixRefusal` forbidden list and the §4.1 `task-triage` denied row;
  the `triage-fix-gate` self-test covers it.

### WFL023 — high — workflow fixes sit in unapplied `docs/agent-changes/` drafts; the doc lint hides drift

- Evidence: `docs/agent-changes/` holds 27 drafts still marked open/proposed,
  including `second-family-reviewer.md:7`, `reviewer-readonly-hooks.md:5`,
  `settings-guardrails.md:5`, `task-architect-fixture-revision-trailer.md:4`,
  `queue-checkpoint-command.md:6`, `queue-proposer-agent.md:5`,
  `architecture-evaluator-setup-path.md:4`,
  `sql-attr-max-length-behavior-rule.md:5`, and
  `browse-connect-wire-rule.md:5`. `scripts/check-agent-docs.ps1:23-30`
  `$PendingOperatorChanges` drops findings for known bad tokens while the draft
  file exists; `:52-58` scans only `CLAUDE.md`, `.claude/agents`,
  `.claude/rules`, `docs/ai-assisted-development.md`, and `docs/queue-*.md`
  (not `.claude/commands/` or `.claude/skills/`); `:338-346` still downgrades
  an oversized rule file to a warning while `odbc-behavior.md` exists (dead
  code after the 2026-12-25 split). `rules-split.md:5` and
  `task-architect-deferred-read.md:4` are applied 2026-12-25, so Grok's list is
  partly stale.
- Problem: the lane design is safe (agents cannot change their own rules), but
  there is no pressure to apply drafts; fixes pile up and the checks that
  should show the drift are turned down while a draft waits. Agents keep
  reading stale rules and broken commands.
- Smallest fix: track open drafts in the backlog with an age and warn when a
  draft is older than N days; remove `$PendingOperatorChanges` once drafts are
  applied; make the rule-size budget fail (already does once `odbc-behavior.md`
  is gone); add `.claude/commands/` and `.claude/skills/` to the scan; set a
  regular operator time to apply drafts.
- Scope: one PR in `scripts/check-agent-docs.ps1` plus a self-test and a
  backlog/docs note; the draft applications are operator-applied.
- Status: fixed by task WFL023: `scripts/check-agent-docs.ps1` scans
  `.claude/commands/` and `.claude/skills/`, warns when an open draft is older
  than the default 14 days (`-DraftMaxAgeDays`), always fails an oversized rule
  file (no dead pending-split warning), and keeps `$PendingOperatorChanges` as
  a residual for open drafts. From the Grok review reconciliation, Grok
  2026-12-24 H2; originally re-verified at HEAD `6561b2ee`.

### WFL024 — medium — loaded ODBC rule was stale for `SQL_ATTR_MAX_LENGTH` and async

- Evidence: Grok cited `.claude/rules/odbc-behavior.md:545` (now deleted by the
  2026-12-25 rules split). At HEAD `.claude/rules/odbc-attributes.md:93-105`
  makes `SQL_ATTR_MAX_LENGTH` and `SQL_ATTR_ASYNC_ENABLE` host-owned, and
  `:131-132` covers connection-scope async; `.claude/rules/wire-capabilities.md:125-142`
  documents the browse capability. Drafts
  `docs/agent-changes/sql-attr-max-length-behavior-rule.md:5` and
  `browse-connect-wire-rule.md:5` are still marked proposed/open but their
  content is in the split rules.
- Problem: at Grok's reviewed tree `e8b723e2` an agent reading the rule got the
  old `HYC00` behavior; the split fixed the content at HEAD.
- Smallest fix: none at HEAD; mark the two drafts applied and remove their
  stale status.
- Scope: one docs-only PR (draft status cleanup).
- Status: fixed (from the Grok review reconciliation, Grok 2026-12-24 M4;
  re-verified at HEAD `6561b2ee`).

### WFL025 — medium — risky-path list for the second-family trigger misses security paths

- Evidence: `docs/ai-assisted-development.md:190-205` (table) and `:215-226`
  (prefix list); `docs/agent-changes/second-family-reviewer.md:194-240`
  repeats the same list. Missing prefixes include `sdk/src/oauth/`,
  `sdk/src/secret.rs`, `sdk/src/session.rs`, `sdk/src/connstr.rs`,
  `sdk/src/odbc/descriptor/`, `sdk/src/odbc/sql_normalize/`,
  `sdk/src/odbc/parameters.rs`, `setup/`, `sdk/abi-tests/`,
  `scripts/check-fixture-freeze.ps1`, and `scripts/check-secrets.ps1`. The
  trigger is a PowerShell snippet the architect runs by hand (`:211-233`); no
  script owns it.
- Problem: a diff touching those security-sensitive paths is classified
  non-risky and does not spawn `second-family-reviewer`; Pass 6 found a High
  issue in `sdk/src/oauth/device.rs`.
- Smallest fix: add the missing prefixes to both lists and move the check into
  a script the runner or architect calls.
- Scope: one PR in `docs/ai-assisted-development.md` and
  `docs/agent-changes/second-family-reviewer.md` (operator-applied for
  `.claude/`), plus a script if chosen.
- Status: fixed (2026-12-30, task WFL011): the missing security prefixes are in
  both risky-path lists and `scripts/check-risky-diff.ps1` owns the trigger,
  with `-SelfTest` registered in `scripts/gate.ps1` and CI. From the Grok
  review reconciliation, Grok 2026-12-24 M9; re-verified at HEAD `6561b2ee`.

### WFL026 — low — CODEOWNERS `scripts/queue-*.ps1` does not cover `scripts/queue-runner/*.ps1`

- Evidence: `.github/CODEOWNERS:7` lists `scripts/queue-*.ps1 @xsgao-github`;
  the runner logic lives in `scripts/queue-runner/` (`briefs.ps1`,
  `claude-invoke.ps1`, `delivery.ps1`, `lane-loop.ps1`, `progress.ps1`,
  `queue-store.ps1`, `selftest.ps1`, `task-state.ps1`, `triage.ps1`), which
  the glob does not match.
- Problem: most runner logic is outside the CODEOWNERS-protected surface.
- Smallest fix: add `scripts/queue-runner/ @xsgao-github` to
  `.github/CODEOWNERS`.
- Scope: one docs-only PR.
- Status: fixed (2026-12-30, task WFL057): `.github/CODEOWNERS` lists
  `scripts/queue-runner/ @xsgao-github` and `delivery.ps1` refuses to
  auto-merge a PR touching a CODEOWNERS path. From the Grok review
  reconciliation, Grok 2026-12-24 m1; re-verified at HEAD `6561b2ee`.

### WFL027 — low — `CONTRIBUTING.md` tells contributors to use `.worktrees/lane<N>`

- Evidence: `CONTRIBUTING.md:26-29` says work in `.worktrees/lane<N>` and shows
  `git worktree add .worktrees/lane1 ...`; `CLAUDE.md:140-141` says
  `.worktrees/lane1` and `.worktrees/lane2` belong to the runner.
- Problem: contributors following `CONTRIBUTING.md` collide with the runner's
  lane worktrees.
- Smallest fix: change `CONTRIBUTING.md:26-29` to a contributor-owned worktree
  name (for example `.worktrees/<slug>`) and note that `lane1`/`lane2` belong
  to the runner.
- Scope: one docs-only PR.
- Status: fixed (2026-12-30, task WFL027): `CONTRIBUTING.md` now points
  contributors at `.worktrees/<slug>` and notes that `.worktrees/lane1` and
  `.worktrees/lane2` belong to the runner. From the Grok review reconciliation,
  Grok 2026-12-24 m4; re-verified at HEAD `6561b2ee`.

### WFL028 — low — `CLAUDE.md` clippy command omits `--exclude flex-odbc-perf`

- Evidence: `CLAUDE.md:35-36` says the gate runs
  `cargo clippy --workspace --all-targets -- -D warnings`;
  `scripts/gate.ps1:232` runs
  `cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings`
  (ADR 0016 decision 6).
- Problem: the documented command differs from the gate; an agent running the
  documented command lints the perf crate the gate excludes.
- Smallest fix: add `--exclude flex-odbc-perf` to `CLAUDE.md:36` (or state
  that the gate excludes it).
- Scope: one docs-only PR.
- Status: open (from the Grok review reconciliation, Grok 2026-12-24 m5;
  re-verified at HEAD `6561b2ee`).

### WFL029 — low — PR template and `task-reviewer.md` still say record deferrals in `docs/deferred.md`

- Evidence: `.github/PULL_REQUEST_TEMPLATE.md:10` says "Review findings are
  resolved or explicitly deferred in `docs/deferred.md`";
  `.claude/agents/task-reviewer.md:46-47` says "records an explicit deferral
  in `docs/deferred.md`"; new items go to `docs/deferred/open.md` plus the
  archive (`CLAUDE.md:94,133`).
- Problem: the write target is the index, not `docs/deferred/open.md`.
- Smallest fix: change both references to `docs/deferred/open.md`.
- Scope: one docs-only PR (the `.claude/` edit is operator-applied).
- Status: fixed (2026-12-31, task WFL029): `.github/PULL_REQUEST_TEMPLATE.md:10`
  now points at `docs/deferred/open.md`, and
  `docs/agent-changes/task-reviewer-deferred-path.md` carries the exact
  operator-applied wording for `.claude/agents/task-reviewer.md:46-47`. From
  the Grok review reconciliation, Grok 2026-12-24 m6; re-verified at HEAD
  `6561b2ee`.

### WFL030 — low — `Test-ReviewerTreeUnchanged` returns OK without checking working-tree status after a recorded fix

- Evidence: `scripts/queue-runner/delivery.ps1:2047-2061` returns `Ok = $true`
  for a `triage-fix` commit that is the branch tip and descends from the
  recorded tip; `:2063-2084` does the same for `review-fix-done`/`operator-fixed`.
  The working-tree status check is at `:2091-2100` and is skipped by those
  returns.
- Problem: a dirty working tree after a recorded triage or review fix is
  accepted by the guard.
- Smallest fix: run the working-tree status check before the early `Ok = $true`
  returns (or record the post-fix status and compare it).
- Scope: one PR in `scripts/queue-runner/delivery.ps1` plus a self-test.
- Status: open (from the Grok review reconciliation, Grok 2026-12-24 m7;
  re-verified at HEAD `6561b2ee`).

### WFL031 — low — `fuzz`, `installer/custom-action`, and `tools/dm-proxy` are outside the workspace lints

- Evidence: `Cargo.toml:15-17` excludes `fuzz`;
  `installer/custom-action/Cargo.toml:12` and `tools/dm-proxy/Cargo.toml:16`
  declare their own `[workspace]`; none has `[lints] workspace = true`.
- Problem: these crates do not get the workspace lint guardrails.
- Smallest fix: add the workspace lints (or a reasoned crate-level allow) to
  the three standalone crates, or record the decision that they are out of
  scope.
- Scope: one PR in the three `Cargo.toml` files (or a docs note).
- Status: open (from the Grok review reconciliation, Grok 2026-12-24 m10;
  re-verified at HEAD `6561b2ee`).

## Disputed — human decision required

None. The cartographer accepted all twelve new findings (WFL011–WFL022) in the first
counter-round; there were no disputes, so no evaluator rebuttal or second round
was required.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable)

None. The evaluator's cold-read candidates that were refuted during
verification are recorded in `docs/workflow/workflow-review.md` (Cold-read
candidates); they were not findings.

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

Ranked by risk to the workflow (a broken invariant or trust boundary first).
Closed findings (WFL001–WFL006, WFL007, WFL008, WFL010–WFL015, WFL018, WFL019, WFL020, WFL021, WFL022, WFL025) are omitted; WFL005's residual WFL009 is closed.

1. WFL016 — display state says triaging after triage is settled.
2. WFL017 — event-log mappings missing for four events.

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
| M1 | already tracked — WFL005 | operator-applied |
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
| Low | accepted (partial) | `11-low-docs-hygiene`, `11-gitattributes-normalize`; `deny.toml` bans = SEC005; pre-commit folded into M9 |

### WFL049 — critical — one model reviews its own work, and merges are automatic

- Defect: the reviewer is the coder's twin model, merges are automatic, the
  docs disagree on whether an agent may merge its own PR, and
  `docs/conformance-matrix.md` "supported" cells have no test IDs.
- Evidence: `docs/claude-code-token-tuning.md:9`;
  `docs/ai-assisted-development.md:119,419`; `CLAUDE.md:205`; PRs #747–#749
  merged with 0 GitHub reviews; #749 fixed a Critical pyodbc bug
  (`is_known_c_type` omitted `SQL_C_LONG`/`SQL_C_SHORT`/`SQL_C_TINYINT`).
- Correction: the runner spawns `task-architect`, not the reviewer, and the
  reviewer is `model: opus` in frontmatter; the "one model" claim is stale for
  the agent files (see WFL109). Step 1 (different-family reviewer on risky
  diffs) is already recorded in `docs/deferred.md:2055-2068` and is blocked on
  an operator second-family preset; not tasked.
- Disposition: accepted (partial, high). Steps 2–3 (CODEOWNERS plus required
  owner review; fix the `CLAUDE.md:205` / `ai-assisted-development.md:419`
  conflict) → `11-merge-policy-codeowners`. Step 4 (every supported
  conformance-matrix cell has a test ID) → `11-conformance-matrix-test-ids`.
- Grok 2026-12-24: H1 (matched; no second-family reviewer live, CODEOWNERS
  PRs merge without approval; step 1 still deferred).

### WFL105 — high — CI never runs the tests of three workspace crates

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

### WFL050 — high — the frozen-fixture rule is not enforced on the main delivery path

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
- Grok 2026-12-24: M8 (matched; runner path fixed, `-PrBase` PR mode not run
  by CI or the gate).

### WFL106 — high — agents load huge files at task start and on every domain read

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
- Grok 2026-12-24: M2 and m2 (matched; fixed at HEAD — rules split applied
  2026-12-25, largest rule 12,032 B, `CLAUDE.md` 11,334 B, deferred-read
  applied, `.claude/rules/config.md` exists).

### WFL107 — high — the queue runner, the only actor that pushes and merges, is untested in CI

- Defect: `scripts/queue-runner.ps1` is 483 KB, 8,712 lines, 204 functions,
  with 8 `-SelfTest*` switches; `queue-control.ps1` 46 KB; `queue-proposer.ps1`
  29 KB; no CI job runs them; ~936 KB of PowerShell has no linter.
- Fix shape: a required `scripts_selftest` CI job (windows-latest, pwsh 7)
  running every `-SelfTest*` switch, `test.ps1 -SelfTestJobTimeout`, and the
  self-tests in `queue-proposer.ps1` and `queue-control.ps1` when `scripts/**`
  changes; `Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity
  Error,Warning` with a checked-in `PSScriptAnalyzerSettings.psd1`;
  `scripts/queue-*.ps1` in CODEOWNERS (WFL049).
- Disposition: accepted (high) → `11-queue-selftest-ci`.

### WFL051 — high — "one ODBC function per PR" is the rule, but recent PRs are large bundles

- Defect: `CLAUDE.md:183` (D18) vs PR #747 (82 files, +5,244/−430, 7
  commits), #749 (37 files, +3,369), #748 (31 files, +2,405), open #746
  (36 files, +3,705).
- Correction: the review's option (a), a CI size budget with a human
  `size-exception` label, is not adopted (no label automation); option (b) is
  adopted: amend D18 with an explicit intake-batch exception (at most N
  functions, one commit per function, one reviewer pass per commit).
- Disposition: accepted (partial, medium) → `11-intake-batch-rule` (docs-only).
- Grok 2026-12-24: M10 (matched; intake-batch rule landed, no CI size check).

### WFL052 — high — lint guardrails are narrow, and 6 of 11 crates do not opt in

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
  merged with ARC084 (E3) because both edit the root `[workspace.lints]` and
  `clippy.toml`.
- Grok 2026-12-24: m10 (related; outside-workspace crates added as WFL031).

### DP020 — high — very large source files fight the agent's read and edit tools

- Defect: `sdk/src/odbc/ffi/statement.rs` 9,917 lines;
  `sdk/abi-tests/tests/statement.rs` 560 KB; `catalog.rs` 465 KB;
  `test-harness/src/bin/mock_sidecar.rs` 412 KB;
  `sdk/src/odbc/convert/parameter.rs` 253 KB; `test-harness/src/lib.rs`
  239 KB; `function_baseline_replay.rs` 226 KB;
  `sdk/src/odbc/descriptor.rs` 211 KB; `scripts/queue-runner.ps1` 483 KB.
- Correction: splitting `ffi/statement.rs` is rejected by ARC012 (ADR 0003 §4,
  D16 allow a per-domain FFI module); the logic-extraction parts are tasked
  separately (ARC068, ARC069, ARC078, ARC079). `queue-runner.ps1` is executed by
  the lane runner while a task edits it, so its split is operator-applied with
  both lanes stopped.
- Disposition: accepted (partial, medium) → `11-abi-tests-split`,
  `11-mock-sidecar-split`, `11-convert-descriptor-split`,
  `11-rs-line-budget`; `ffi/statement.rs` by design; `queue-runner.ps1`
  operator-applied.
- Grok 2026-12-24: M11 (matched; splits landed, `mock_sidecar/mod.rs` 10,372
  lines and other large files remain).
- Status: resolved in narrowed scope (2026-12-28, task DP020): catalog ABI tests
  split by function, descriptor and parameter tests split by responsibility,
  test-harness and function-baseline replay split into module directories, and
  repeated ABI fixture setup deduplicated; remaining large files (including
  `ffi/statement.rs`, `mock_sidecar`, and `queue-runner.ps1`) stay deferred.

### WFL108 — medium — the `/queue` command and the coder's checkpoint command are broken

- Already WFL005 (`docs/workflow/agreed-findings.md:146`); operator-applied via
  the two pending `docs/agent-changes/` records (`queue-checkpoint-command.md`,
  `queue-proposer-agent.md`). WFL009 refreshed the stale anchors (closed
  2026-12-30). No new task.
- Grok 2026-12-24: M1 (matched; fixed at HEAD via WFL005).

### WFL109 — medium — model-routing docs contradict the agent files and each other

- Correction: already fixed in the agent frontmatter (`task-tester.md:5` is
  `sonnet`, `task-reviewer.md` `opus`, `task-coder.md` `sonnet`,
  `task-architect.md` `opus`, cartographers `haiku`, evaluators `opus`) and
  `docs/ai-assisted-development.md` §3.1 matches. Residual:
  `docs/claude-code-token-tuning.md:9` still says "One model only".
- Disposition: already fixed; the residual doc line is folded into
  `11-ci-gate-parity`, and the WFL110 lint can compare the routing table with
  the frontmatter.

### WFL110 — medium — agent-facing docs drift, and nothing checks them

- Defect: `deny.toml:2` says "CI runs the `security` job" (the job is
  `dependency_scan`); `docs/workflow/agreed-findings.md` WFL001 still says
  "Status: open" though `scripts/queue-runner.ps1:8640` passes
  `@(Get-BaseDeniedTools)`; `scripts/test.ps1` header says the default is
  sequential while `scripts/gate.ps1:147` defaults to `-Parallel`; WFL005.
- Fix shape: `scripts/check-agent-docs.ps1` scans `CLAUDE.md`,
  `.claude/**/*.md`, `docs/ai-assisted-development.md`, and `docs/queue-*.md`
  for script paths, `-FlagName` parameters (parsed with
  `[System.Management.Automation.Language.Parser]::ParseFile`), backticked
  repo paths, and quoted CI job names; run it in `gate.ps1` (also for
  docs-only diffs) and in CI; fix the stale items.
- Disposition: accepted (medium) → `11-ci-gate-parity`.
- Grok 2026-12-24: m3 (matched; fixed at HEAD — `architecture-evaluator.md:61`
  cites `sdk/src/setup_engine/dialog.rs`; the draft
  `architecture-evaluator-setup-path.md` is stale). H2 (related; doc lint
  still hides drift, added as WFL023).

### WFL053 — medium — the primary-checkout guard covers only Edit/Write and fails open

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
- Grok 2026-12-24: M5 (matched; still open — `settings-guardrails.md` open,
  hook still fails open).

### WFL054 — medium — permission deny rules are prefix-based and the committed allow list is broad

- Defect: `.claude/settings.json` denies only `git merge|rebase|reset|clean`
  and `gh issue create`; no `git push` deny; allows `PowerShell(cargo run:*)`,
  `PowerShell(mvn:*)`, `PowerShell(dotnet run:*)`; `Get-BaseDeniedTools`
  applies only to processes the runner launches.
- Fix shape: deny `git push:*`, `git -C:*`, `git branch -D:*`,
  `git worktree remove --force:*`, `gh pr merge:*`, `gh api:*`,
  `Remove-Item -Recurse:*`; narrow `cargo run:*` to the harness and perf
  forms and `mvn:*` to `mvn -B -f samples/java-sample/pom.xml:*`.
- Correction: prefix denies are bypassable; the hook from WFL053 should also
  catch `git push` to `main` patterns.
- Disposition: accepted (medium), operator-applied draft under
  `docs/agent-changes/`.
- Grok 2026-12-24: M6 (matched; still open — deny list unchanged, no
  `git push` deny, broad `cargo run`/`mvn`/`dotnet run` allows).

### WFL111 — medium — the proto compatibility guard silently skips in the local gate

- Defect: `crates/flex-odbc-proto/tests/schema_compat.rs:314` prints
  "skipping the proto schema guard: PROTO_COMPAT_BASE is not set" and passes;
  `scripts/gate.ps1` and `scripts/test.ps1` never set it; only the `ci.yml`
  `test` job sets `origin/main`.
- Fix shape: `gate.ps1` sets `$env:PROTO_COMPAT_BASE = $mergeBase` before
  calling `test.ps1`; the `Invoke-ParallelJobs` job definition carries an
  `Env` hashtable so the parallel tiers inherit it; document the fast form in
  `.claude/rules/wire-protocol.md` (operator draft).
- Disposition: accepted (medium) → `11-ci-gate-parity`.

### WFL112 — medium — the local gate and CI check different things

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

### TST019 — medium — process-global test state forces single-threaded, flaky tests

- Defect: `CLAUDE.md:38` requires `--test-threads=1`; recent flake and hang
  fixes #734, #736, #742, #743, #731.
- Correction: adopting `cargo-nextest` is a large change; deferred and
  recorded in `docs/deferred.md`. The timeout rule ("a fix that only raises a
  timeout must name the race it closes") is folded into the operator draft
  for `.claude/skills/odbc-test-author/SKILL.md`.
- Disposition: accepted (partial, low–medium), deferred.
- Grok 2026-12-24: M12 (matched; `--test-threads=1` and deferred nextest
  remain).

### WFL055 — medium — no fast in-loop feedback and no turn budgets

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
- Grok 2026-12-24: M12 and m9 (matched; watcher polling fixed via
  `pr-state.ps1`; hooks/maxTurns still open; pre-commit folded here).

### WFL113 — medium — fuzzing does not cover the SQL normalizer and escape rewriter

- Correction: already fixed by #774 — `fuzz/fuzz_targets/sql_normalize.rs`
  exists, `.github/workflows/fuzz.yml` runs it (`-max_total_time=120
  -timeout=5`), and `MAX_ESCAPE_DEPTH = 64` bounds recursion
  (`sdk/src/odbc/sql_normalize/mappings.rs:33`). No task.

### WFL114 — medium — path-scoped rules miss two code areas they govern

- Defect: `.claude/rules/wire-protocol.md` paths omit
  `crates/flex-odbc-server/**`; `.claude/rules/odbc-behavior.md` paths omit
  `sdk/abi-tests/**`.
- Fix shape: add both (one line each); operator-applied via
  `docs/agent-changes/` as part of `11-rules-split`.
- Disposition: accepted (medium).
- Grok 2026-12-24: M3 (matched; fixed at HEAD — `wire-protocol.md` includes
  `crates/flex-odbc-server/**`; ODBC rules include `sdk/abi-tests/**`).

### ARC037 — medium — each ODBC function forces edits across five layers and three languages

- Correction: cross-implementation conformance is by design (ADR 0015); the
  codegen half is deferred; the sample follow-up split is docs-only.
- Disposition: accepted (partial, medium) → `11-sample-followup-doc`.

### WFL115 — medium — the "never commit baselines" rule contradicts the committed tree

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

### WFL056 — medium — "read-only" roles have write-capable shells

- Defect: `.claude/agents/task-reviewer.md:4` tools `Bash, PowerShell, Read,
  Glob, Grep, WebFetch`; `.claude/agents/task-pr-watcher.md:4` `Bash,
  PowerShell, Read, Grep`; `docs/ai-assisted-development.md` §4.1 says both
  "May write: Nothing (read-only)".
- Fix shape: take the shell away from `task-pr-watcher` (use
  `scripts/pr-state.ps1` from WFL055) or add a `PreToolUse` hook keyed on agent
  type; for `task-reviewer`, a hook denying `git (add|commit|checkout|restore|stash)`
  and file-writing cmdlets; the runner verifies the branch tip and
  `git status --porcelain` are unchanged after the reviewer returns.
- Disposition: accepted (medium): the runner half is
  `11-reviewer-tree-verification` (the checkpoint command captures the tip);
  the hooks are an operator-applied draft.
- Grok 2026-12-24: M7 (matched; still open — `task-reviewer.md:4` and
  `task-pr-watcher.md:4` retain Bash/PowerShell; watcher now uses
  `pr-state.ps1`).

### WFL057 — medium — no server-side protection for the agent rulebook and CI

- Defect: no `.github/CODEOWNERS`; PR #745 changed `.claude/agents/*` and
  merged; the runner refuses lane tasks that touch `.claude/` but interactive
  sessions are not bound; `ci.yml:87` classes root `*.md`, including
  `CLAUDE.md`, as docs-only.
- Fix shape: `.github/CODEOWNERS` covering `.claude/**`, `CLAUDE.md`,
  `.github/workflows/**`, `scripts/queue-*.ps1`, `proto/`,
  `sdk/src/odbc/ffi/`, `deny.toml`, and `Cargo.toml`; require code-owner
  review on `main`; treat `CLAUDE.md` as tooling in the `changes` job.
- Disposition: accepted (medium) → `11-merge-policy-codeowners`.
- Grok 2026-12-24: H1 (matched; CODEOWNERS exists, merge check absent) and m1
  (related; `scripts/queue-runner/` gap added as WFL026).
- Status: fixed (2026-12-30, task WFL057): `.github/CODEOWNERS` covers the
  listed surfaces plus `scripts/queue-runner/` (WFL026); `delivery.ps1` refuses
  to auto-merge a PR touching a CODEOWNERS path and blocks it as an operator
  block for a human merge; `CLAUDE.md` is tooling in `ci.yml` and
  `gate.ps1`; the external **Require review from Code Owners** branch
  protection on `main` is recorded as operator-applied in
  `docs/ai-assisted-development.md` §8.

### DOC110 — low — documentation and hygiene items

- `AGENTS.md` pointer, `CONTRIBUTING.md` gate alignment, `.gitattributes`,
  and MSRV pin → `11-low-docs-hygiene`.
- Correction: `.gitattributes` is scoped to `*.ps1 text eol=lf` only
  (renormalizes the 5 CRLF `.ps1` files, all lane-writable); the tree has 343
  CRLF files including 18 under `.claude/`, so full-repo normalization is
  recorded in `docs/deferred.md` as an operator item. MSRV is set to
  `rust-version = "1.100.1"` (the pinned toolchain).
- `deny.toml` `[bans]` is already tracked as security ledger SEC005.
- The pre-commit hook is low value; folded into WFL055 (PostToolUse rustfmt).
- Grok 2026-12-24: m8 and m9 (matched; `deny.toml` `[bans]` still SEC005;
  pre-commit still folded into WFL055).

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

- **M1** — WFL005 (`docs/workflow/agreed-findings.md:146`), operator-applied.
- **Low `deny.toml` `[bans]`** — security ledger SEC005.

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
- `11-workspace-lint-guardrails` — H6 and ARC084 (E3).
- `11-large-file-splits` — H7 (ABI tests, mock sidecar, `convert/parameter`,
  `descriptor`).
- `11-crate-surface` — Low items (`AGENTS.md`, `CONTRIBUTING.md`,
  `.gitattributes`, `rust-version`).
- `11-ffi-statement-split` — H7 residual (`ffi/statement.rs` sub-domain split,
  ADR 0003 §4 amendment; lane 2, after `11-ffi-hot-path`).
- `11-gitattributes-normalize` — Low `.gitattributes` full-repo normalization
  (lane 2, after `11-mechanical-sweeps` and `11-adr-sidecar-client-seam`); the
  18 agent-directory files are operator-applied from a draft.
- Operator-applied: M1 (WFL005), M4, M5, M15 hooks, M9 hooks/maxTurns, M8
  timeout rule, H3 rule-file edits, `queue-runner.ps1` split, the 18
  agent-directory `.gitattributes` renormalizations.
- Not queued: M10, C1 step 1, M8 nextest, M13 codegen, `deny.toml` bans (SEC005),
  pre-commit hook.

Counts: **20 accepted** (some partial), **1 accepted by design**, **2 already
tracked**, **2 already fixed**, **3 deferred**, **0 wholly refuted**, **7
sub-claims corrected**.

### Grok intake re-verification (2026-12-26)

- WFL056 still open: `.claude/agents/task-reviewer.md:4` and
  `.claude/agents/task-pr-watcher.md:4` retain write-capable shells;
  `.claude/hooks/` has no `block-reviewer-writes.mjs`; draft
  `docs/agent-changes/reviewer-readonly-hooks.md:5` is `Status: open`.
- WFL049 (C1 step 1) still open: `.claude/agents/second-family-reviewer.md` is
  absent; draft `docs/agent-changes/second-family-reviewer.md:7` is
  `Status: open`; `docs/ai-assisted-development.md:165-167` says it is wired
  through the draft.
- WFL057 still open (partial): `.github/CODEOWNERS` exists;
  `scripts/queue-runner/delivery.ps1:2343` merges without a CODEOWNERS check;
  branch protection is external and unverified.

## Grok review reconciliation (2026-12-27)

Provenance: `.local/grok-reviews/07-agentic-ai-workflow-review.md` (Grok,
Pass 7 re-run, reviewed `main` `e8b723e2`, 2026-12-24). Reconciled 2026-12-27
against this ledger at `6561b2ee` (code identical to the audit base `64fbc701`;
43 commits landed after `e8b723e2`). The review's 24 findings (2 High, 12
Medium, 10 Minor/Low) are diffed by substance, not ID. Every Grok-only finding
was re-verified in code at `6561b2ee`. No source, test, spec, baseline, or
configuration changed in this reconciliation.

Counts: **15 matched** (H1, M1, M2, M3, M5, M6, M7, M8, M10, M11, M12, m2, m3,
m8, m9), **9 Grok-only** (H2, M4, M9, m1, m4, m5, m6, m7, m10; added as
WFL023–WFL031), **20 ours-only WFL findings** (WFL001–WFL004, WFL006–WFL010, WFL012–WFL022; plus G7 entries
are prior Grok intakes, not ours-only).

### Matched findings

| Grok | Grok severity | Deliverable entry | Disposition / note |
|---|---|---|---|
| H1 | High | WFL049, WFL057, WFL011 (fixed) | No second-family reviewer live; CODEOWNERS PRs merge without approval; docs describe the draft as wired. |
| M1 | Medium | WFL005, WFL108 (fixed at HEAD) | `queue.md` and `task-coder.md` now name `queue-proposer.ps1`/`queue-control.ps1`; Grok reviewed `e8b723e2` before the fix. |
| M2 | Medium | WFL106 (fixed at HEAD) | Rules split applied 2026-12-25; largest rule 12,032 B; `CLAUDE.md` 11,334 B; deferred-read applied; `SKILL.md:158` fixed. |
| M3 | Medium | WFL114 (fixed at HEAD) | `wire-protocol.md` includes `crates/flex-odbc-server/**`; ODBC rules include `sdk/abi-tests/**`. |
| M5 | Medium | WFL053 (open) | Primary-checkout guard still Edit/Write only and fails open; `settings-guardrails.md` open. |
| M6 | Medium | WFL054 (open) | Deny list unchanged; no `git push` deny; broad `cargo run`/`mvn`/`dotnet run` allows. |
| M7 | Medium | WFL056, WFL011 (fixed) | `task-reviewer.md:4` and `task-pr-watcher.md:4` still have Bash/PowerShell; watcher now uses `pr-state.ps1`. |
| M8 | Medium | WFL050 (partial) | Runner path fixed (`check-fixture-freeze.ps1 -FixtureCommit`); `-PrBase` mode not run by CI or gate. |
| M10 | Medium | WFL051 (partial) | Intake-batch rule landed; no CI size check. |
| M11 | Medium | DP020 (partial) | `ffi/statement.rs`, ABI tests, `queue-runner.ps1` split; `mock_sidecar/mod.rs` 10,372 lines and others remain large. |
| M12 | Medium | TST019, WFL055 (partial) | Watcher polling fixed via `pr-state.ps1`; `--test-threads=1`, no PostToolUse/Stop hooks, no `maxTurns` remain. |
| m2 | Low | WFL106 (fixed at HEAD) | `.claude/rules/config.md` exists; `CLAUDE.md` points to it. |
| m3 | Low | WFL110 (fixed at HEAD) | `architecture-evaluator.md:61` cites `sdk/src/setup_engine/dialog.rs`; the draft `architecture-evaluator-setup-path.md` is stale. |
| m8 | Low | DOC110 / security ledger SEC005 (open) | `deny.toml` has no `[bans]`; CI runs advisories/licenses/sources only. |
| m9 | Low | DOC110 / WFL055 (folded) | No pre-commit hook; folded into PostToolUse rustfmt. |

Grok's progress table also confirms the status of the Dec 17 findings: H1 CI
crate tests, H2 fixture freeze (queue path), H4 runner self-tests, M2 model
routing, M6 proto guard, M10 fuzz, M14 baseline wording, and the Low items
`AGENTS.md`, `CONTRIBUTING.md` gate, `.gitattributes`, and MSRV are fixed;
H3/H7 are partly fixed (M2/M11); H5 is partly fixed (M10); H6 is mostly fixed;
M3 is partly fixed (H2); M4/M5/M8/M9/M12/M15/M16 remain open or partly fixed
(mapped to M5, M6, M12, M3, M7, H1); M13 is partly fixed; `deny.toml` `[bans]`
and the pre-commit hook remain open. Grok does not address the WFL findings
other than WFL005 and WFL011.

### Grok-only findings (added as WFL023–WFL031)

| Grok | New ID | Severity | One line | Status |
|---|---|---|---|---|
| H2 | WFL023 | high | Workflow fixes sit in unapplied `docs/agent-changes/` drafts; the doc lint hides drift | fixed |
| M4 | WFL024 | medium | Loaded ODBC rule was stale for `SQL_ATTR_MAX_LENGTH` and async | fixed |
| M9 | WFL025 | medium | Risky-path list for the second-family trigger misses security paths | fixed |
| m1 | WFL026 | low | CODEOWNERS `scripts/queue-*.ps1` does not cover `scripts/queue-runner/*.ps1` | fixed |
| m4 | WFL027 | low | `CONTRIBUTING.md` tells contributors to use `.worktrees/lane<N>` | fixed |
| m5 | WFL028 | low | `CLAUDE.md` clippy command omits `--exclude flex-odbc-perf` | open |
| m6 | WFL029 | low | PR template and `task-reviewer.md` still say record deferrals in `docs/deferred.md` | fixed |
| m7 | WFL030 | low | `Test-ReviewerTreeUnchanged` returns OK without checking working-tree status after a recorded fix | open |
| m10 | WFL031 | low | `fuzz`, `installer/custom-action`, and `tools/dm-proxy` are outside the workspace lints | open |

### Ours-only findings (not in the Grok 2026-12-24 review)

| ID | Severity | One line | Grok mention |
|---|---|---|---|
| WFL001 | medium | Normal-mode architect launched with an empty denylist (fixed) | none — ours-only |
| WFL002 | medium | Stale poll interval and log line (fixed) | none — ours-only |
| WFL003 | medium | `repair` preconditions documented but not enforced (fixed) | none — ours-only |
| WFL004 | medium | Documented denylist entries missing from `--disallowedTools` (fixed) | none — ours-only |
| WFL006 | low | `-Unblock` has no status or claim guard (fixed) | none — ours-only |
| WFL007 | low | Event table incomplete and a documented event has no writer (fixed) | none — ours-only |
| WFL008 | low | §10.2 validating-command list omits `-SelfTestRebalance` (fixed) | none — ours-only |
| WFL009 | low | Pending `.claude/` apply-record anchors are stale (fixed) | H2 notes the draft is open; not the stale anchors |
| WFL010 | low | `tooling` refusal is not negation-aware (fixed) | none — ours-only |
| WFL012 | medium | Conflict-repair brief carries raw task JSON, bypassing `Remove-CredentialText` (fixed) | none — ours-only |
| WFL013 | medium | `Get-TriageGatePlan` docs-only mirror omits `CLAUDE.md` (fixed) | none — ours-only |
| WFL014 | medium | `Get-PrFollowUpDeniedTools` misses `MultiEdit`/`NotebookEdit` and `git worktree` (fixed) | none — ours-only |
| WFL015 | medium | `Wait-ForChecks` has no general failed-run rerun (fixed) | none — ours-only |
| WFL016 | low | `Get-TaskDisplayState` shows `blocked (triaging)` for settled retry-exhausted/refused (open) | none — ours-only |
| WFL017 | low | `Get-EventLogFields` missing mappings for four events (open) | none — ours-only |
| WFL018 | low | `queue-progress.md` log example pads the stage; `Format-LogLine` pads only the actor (fixed) | none — ours-only |
| WFL019 | low | `Test-ReviewerTreeUnchanged` accepts `operator-fixed`; `queue-lanes.md` documents only `triage-fix`/`review-fix-done` (fixed) | none — ours-only |
| WFL020 | low | `task-architect.md` follow-up says recovery; code routes to the architect repair brief (fixed) | none — ours-only |
| WFL021 | low | `queue-lanes.md:1518-1527` stale staging text (fixed) | none — ours-only |
| WFL022 | low | `Get-TriageFixRefusal` does not forbid the CodeQL dismissal policy (fixed) | none — ours-only |

G7 entries are prior Grok intakes, not ours-only. The new review's progress
table confirms the G7 statuses listed above; it does not re-list the G7
findings.

### New findings (WFL023–WFL031)

#### WFL023 — H2 — High — workflow fixes sit in unapplied drafts; the doc lint hides drift

- **Evidence.** `docs/agent-changes/` holds 27 drafts still marked
  open/proposed, including `second-family-reviewer.md:7`,
  `reviewer-readonly-hooks.md:5`, `settings-guardrails.md:5`,
  `task-architect-fixture-revision-trailer.md:4`,
  `queue-checkpoint-command.md:6`, `queue-proposer-agent.md:5`,
  `architecture-evaluator-setup-path.md:4`,
  `sql-attr-max-length-behavior-rule.md:5`, and
  `browse-connect-wire-rule.md:5`. `scripts/check-agent-docs.ps1:23-30`
  `$PendingOperatorChanges` drops findings for known bad tokens while the draft
  file exists; `:52-58` scans only `CLAUDE.md`, `.claude/agents`,
  `.claude/rules`, `docs/ai-assisted-development.md`, and `docs/queue-*.md`
  (not `.claude/commands/` or `.claude/skills/`); `:338-346` still downgrades
  an oversized rule file to a warning while `odbc-behavior.md` exists (dead
  code after the 2026-12-25 split). `rules-split.md:5` and
  `task-architect-deferred-read.md:4` are applied 2026-12-25, so Grok's list is
  partly stale.
- **Trigger.** A lane cannot write `.claude/**`; fixes wait for the operator.
- **Consequence.** Fixes pile up, and the checks that should show the drift are
  turned down while a draft waits. Agents keep reading stale rules and broken
  commands.
- **Problem.** The lane design is safe, but there is no pressure to apply
  drafts.
- **Smallest proposed fix.** Track open drafts in the backlog with an age and
  warn when a draft is older than N days; remove `$PendingOperatorChanges` once
  drafts are applied; make the rule-size budget fail (already does once
  `odbc-behavior.md` is gone); add `.claude/commands/` and `.claude/skills/` to
  the scan; set a regular operator time to apply drafts.
- **Scope.** One reviewable PR in `scripts/check-agent-docs.ps1` plus a
  self-test and a backlog/docs note; the draft applications are
  operator-applied.
- **Status.** open (partly fixed). From the Grok review reconciliation (Grok
  2026-12-24 H2); re-verified at HEAD `6561b2ee`.

#### WFL024 — M4 — Medium — loaded ODBC rule was stale for `SQL_ATTR_MAX_LENGTH` and async

- **Evidence.** Grok cited `.claude/rules/odbc-behavior.md:545` (now deleted by
  the 2026-12-25 rules split). At HEAD `.claude/rules/odbc-attributes.md:93-105`
  makes `SQL_ATTR_MAX_LENGTH` and `SQL_ATTR_ASYNC_ENABLE` host-owned, and
  `:131-132` covers connection-scope async; `.claude/rules/wire-capabilities.md:125-142`
  documents the browse capability. Drafts
  `docs/agent-changes/sql-attr-max-length-behavior-rule.md:5` and
  `browse-connect-wire-rule.md:5` are still marked proposed/open but their
  content is in the split rules.
- **Trigger.** An agent reads the ODBC rule for `SQL_ATTR_MAX_LENGTH` or async.
- **Consequence.** At Grok's reviewed tree `e8b723e2` the rule said `HYC00`;
  the split fixed the content at HEAD.
- **Problem.** The loaded rule was stale for two implemented features.
- **Smallest proposed fix.** None at HEAD; mark the two drafts applied and
  remove their stale status.
- **Scope.** One docs-only PR (draft status cleanup).
- **Status.** fixed. From the Grok review reconciliation (Grok 2026-12-24 M4);
  re-verified at HEAD `6561b2ee`.

#### WFL025 — M9 — Medium — risky-path list for the second-family trigger misses security paths

- **Evidence.** `docs/ai-assisted-development.md:190-205` (table) and
  `:215-226` (prefix list); `docs/agent-changes/second-family-reviewer.md:194-240`
  repeats the same list. Missing prefixes include `sdk/src/oauth/`,
  `sdk/src/secret.rs`, `sdk/src/session.rs`, `sdk/src/connstr.rs`,
  `sdk/src/odbc/descriptor/`, `sdk/src/odbc/sql_normalize/`,
  `sdk/src/odbc/parameters.rs`, `setup/`, `sdk/abi-tests/`,
  `scripts/check-fixture-freeze.ps1`, and `scripts/check-secrets.ps1`. The
  trigger is a PowerShell snippet the architect runs by hand (`:211-233`); no
  script owns it.
- **Trigger.** A diff touches one of the missing security-sensitive paths.
- **Consequence.** The diff is classified non-risky and does not spawn
  `second-family-reviewer`; Pass 6 found a High issue in
  `sdk/src/oauth/device.rs`.
- **Problem.** The mechanical risky-path list is incomplete and unowned.
- **Smallest proposed fix.** Add the missing prefixes to both lists and move
  the check into a script the runner or architect calls.
- **Scope.** One reviewable PR in `docs/ai-assisted-development.md` and
  `docs/agent-changes/second-family-reviewer.md` (operator-applied for
  `.claude/`), plus a script if chosen.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 M9);
  re-verified at HEAD `6561b2ee`.

#### WFL026 — m1 — Low — CODEOWNERS `scripts/queue-*.ps1` does not cover `scripts/queue-runner/*.ps1`

- **Evidence.** `.github/CODEOWNERS:7` lists `scripts/queue-*.ps1 @xsgao-github`;
  the runner logic lives in `scripts/queue-runner/` (`briefs.ps1`,
  `claude-invoke.ps1`, `delivery.ps1`, `lane-loop.ps1`, `progress.ps1`,
  `queue-store.ps1`, `selftest.ps1`, `task-state.ps1`, `triage.ps1`), which
  the glob does not match.
- **Trigger.** A PR changes a file under `scripts/queue-runner/`.
- **Consequence.** Most runner logic is outside the CODEOWNERS-protected
  surface.
- **Problem.** The CODEOWNERS glob predates the `queue-runner/` split.
- **Smallest proposed fix.** Add `scripts/queue-runner/ @xsgao-github` to
  `.github/CODEOWNERS`.
- **Scope.** One docs-only PR.
- **Status.** fixed (2026-12-30, task WFL057): `.github/CODEOWNERS` lists
  `scripts/queue-runner/ @xsgao-github` and `delivery.ps1` refuses to
  auto-merge a PR touching a CODEOWNERS path. From the Grok review
  reconciliation (Grok 2026-12-24 m1); re-verified at HEAD `6561b2ee`.

#### WFL027 — m4 — Low — `CONTRIBUTING.md` tells contributors to use `.worktrees/lane<N>`

- **Evidence.** `CONTRIBUTING.md:26-29` says work in `.worktrees/lane<N>` and
  shows `git worktree add .worktrees/lane1 ...`; `CLAUDE.md:140-141` says
  `.worktrees/lane1` and `.worktrees/lane2` belong to the runner.
- **Trigger.** A contributor follows `CONTRIBUTING.md`.
- **Consequence.** The contributor collides with the runner's lane worktrees.
- **Problem.** The contributor guide names the runner-owned lane worktrees.
- **Smallest proposed fix.** Change `CONTRIBUTING.md:26-29` to a
  contributor-owned worktree name (for example `.worktrees/<slug>`) and note
  that `lane1`/`lane2` belong to the runner.
- **Scope.** One docs-only PR.
- **Status.** fixed (2026-12-30, task WFL027): `CONTRIBUTING.md` now points
  contributors at `.worktrees/<slug>` and notes that `.worktrees/lane1` and
  `.worktrees/lane2` belong to the runner. From the Grok review reconciliation
  (Grok 2026-12-24 m4); re-verified at HEAD `6561b2ee`.

#### WFL028 — m5 — Low — `CLAUDE.md` clippy command omits `--exclude flex-odbc-perf`

- **Evidence.** `CLAUDE.md:35-36` says the gate runs
  `cargo clippy --workspace --all-targets -- -D warnings`;
  `scripts/gate.ps1:232` runs
  `cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings`
  (ADR 0016 decision 6).
- **Trigger.** An agent runs the documented clippy command.
- **Consequence.** The documented command lints the perf crate the gate
  excludes.
- **Problem.** The documented command differs from the gate.
- **Smallest proposed fix.** Add `--exclude flex-odbc-perf` to `CLAUDE.md:36`
  (or state that the gate excludes it).
- **Scope.** One docs-only PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 m5);
  re-verified at HEAD `6561b2ee`.

#### WFL029 — m6 — Low — PR template and `task-reviewer.md` still say record deferrals in `docs/deferred.md`

- **Evidence.** `.github/PULL_REQUEST_TEMPLATE.md:10` says "Review findings are
  resolved or explicitly deferred in `docs/deferred.md`";
  `.claude/agents/task-reviewer.md:46-47` says "records an explicit deferral
  in `docs/deferred.md`"; new items go to `docs/deferred/open.md` plus the
  archive (`CLAUDE.md:94,133`).
- **Trigger.** A contributor or reviewer records a deferral.
- **Consequence.** The write target is the index, not `docs/deferred/open.md`.
- **Problem.** The references predate the deferred-log split.
- **Smallest proposed fix.** Change both references to `docs/deferred/open.md`.
- **Scope.** One docs-only PR (the `.claude/` edit is operator-applied).
- **Status.** fixed (2026-12-31, task WFL029): `.github/PULL_REQUEST_TEMPLATE.md:10`
  now points at `docs/deferred/open.md`, and
  `docs/agent-changes/task-reviewer-deferred-path.md` carries the exact
  operator-applied wording for `.claude/agents/task-reviewer.md:46-47`. From
  the Grok review reconciliation (Grok 2026-12-24 m6); re-verified at HEAD
  `6561b2ee`.

#### WFL030 — m7 — Low — `Test-ReviewerTreeUnchanged` returns OK without checking working-tree status after a recorded fix

- **Evidence.** `scripts/queue-runner/delivery.ps1:2047-2061` returns
  `Ok = $true` for a `triage-fix` commit that is the branch tip and descends
  from the recorded tip; `:2063-2084` does the same for
  `review-fix-done`/`operator-fixed`. The working-tree status check is at
  `:2091-2100` and is skipped by those returns.
- **Trigger.** A recorded triage or review fix advances the branch tip and the
  working tree is dirty.
- **Consequence.** A dirty working tree after a recorded fix is accepted by the
  guard.
- **Problem.** The early `Ok = $true` returns bypass the status check.
- **Smallest proposed fix.** Run the working-tree status check before the early
  `Ok = $true` returns (or record the post-fix status and compare it).
- **Scope.** One reviewable PR in `scripts/queue-runner/delivery.ps1` plus a
  self-test.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 m7);
  re-verified at HEAD `6561b2ee`.

#### WFL031 — m10 — Low — `fuzz`, `installer/custom-action`, and `tools/dm-proxy` are outside the workspace lints

- **Evidence.** `Cargo.toml:15-17` excludes `fuzz`;
  `installer/custom-action/Cargo.toml:12` and `tools/dm-proxy/Cargo.toml:16`
  declare their own `[workspace]`; none has `[lints] workspace = true`.
- **Trigger.** A change lands in one of the three standalone crates.
- **Consequence.** These crates do not get the workspace lint guardrails.
- **Problem.** The workspace lint opt-in covers only workspace members.
- **Smallest proposed fix.** Add the workspace lints (or a reasoned crate-level
  allow) to the three standalone crates, or record the decision that they are
  out of scope.
- **Scope.** One reviewable PR in the three `Cargo.toml` files (or a docs
  note).
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 m10);
  re-verified at HEAD `6561b2ee`.

### Suggested order (Grok reconciliation)

1. **WFL023** — high; apply the open drafts and stop the doc lint hiding drift.
2. **WFL026** — low; add `scripts/queue-runner/` to CODEOWNERS.
3. **WFL030** — low; check the working tree before the early `Ok = $true` returns.
4. **WFL027–WFL029, WFL031** — low; docs and lint-coverage cleanup.
5. **WFL024** — fixed at HEAD; mark the two drafts applied.

### Disputes / uncertainties

- No finding is disputed.
- Grok's line numbers are from `e8b723e2`; this ledger cites `6561b2ee` (code
  identical to the audit base `64fbc701`). 43 commits landed between the two;
  M1, M2, M3, M4, m2, and m3 are fixed at HEAD, and the rules split applied
  2026-12-25.
- H2's list of open drafts is partly stale: `rules-split.md` and
  `task-architect-deferred-read.md` are applied 2026-12-25; 27 drafts remain
  open/proposed.
- M12's watcher-polling sub-claim is fixed at HEAD (`task-pr-watcher.md` now
  uses `scripts/pr-state.ps1`); the single-threaded tests, missing hooks, and
  missing `maxTurns` remain.
- m3 is matched to WFL110 (agent-facing docs drift) and fixed at HEAD; the
  draft `architecture-evaluator-setup-path.md` is stale and still open.
- m6 is kept as a new finding (WFL029) rather than a WFL106 residual because the
  PR template is not agent-facing and the stale text is a write target, not a
  read reference.
- m10 is kept as a new finding (WFL031) rather than a WFL052 residual because WFL052
  covers workspace members only.
