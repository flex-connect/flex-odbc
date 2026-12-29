# G3-3 remaining work: delivery guard vs runner merge

- PR: https://github.com/flex-connect/flex-odbc/pull/1072
- Branch: `cursor/g3-3-runner-reliability-921d`
- Landed HEAD: `3ea3374a` (CI green) plus the fixes for the bugs below in
  `7470545f` and later commits on this branch. Do not merge; CODEOWNERS
  `@xsgao-github`.
- Scope of this note: **blocking delivery defects** still open after `3ea3374a`.
  Not the leftover efficiency backlog (slim architect, timeouts, memories,
  `items.csv` split, replacing `PowerShell(git *)`).
- Status: the fixes below are implemented on this branch. The Pitfall section
  is kept as a record of the first failed attempt.

Owner asked for a fresh code review of the remaining code. Do not post
counter-review comments; land the code, then review from a clean thread.

## Already in `3ea3374a`

| Item | What landed |
|---|---|
| 1. Scoped tracking | `gate.ps1` passes `-TaskId`; live-queue / merged-PR checks are per-task |
| 2. Low findings | Prompt-only in briefs / `task-reviewer.md`. `Test-ReviewNeedsRereview` exists but is **un-wired** |
| 3. Docs-only gate reuse | Cache keyed by last green commit/tree. Rust-read docs under `docs/` are not docs-only |
| 4. Runner merge at delivery | `Merge-OriginMainIntoBranch` + conflict-repair runner merge. **Broken:** the delivery guard rejects the merge (High below) |
| 5. Fixture freeze remap | patch-id batch + parent frozen-signature content fallback |
| 05:58 review | Rust-read `docs/*` list, content-revert self-test, `openLinkedDefs`, docs-only cache preserve |

`ci-json-query-line` in `check-fixture-freeze.ps1 -SelfTest` fails on `main` too. Not this PR.

## Remaining blocking bugs

All were agreed. None of them are in `3ea3374a`.

### 1. High — catch-up merge fails `Test-ReviewerTreeUnchanged`

`Invoke-Delivery` (`delivery.ps1` ~2282) merges `origin/main`, then
`Test-DeliveryGuard` → `Test-ReviewerTreeUnchanged` (~2078). That helper
accepts only the recorded `reviewer-start` tip or a later `triage-fix` /
`review-fix-done` commit equal to the branch tip. A two-parent runner merge
is neither, so a branch behind `main` dies with `reviewer-tree-violation`.
That is the normal delivery case. Same root cause as amended-tip delivery
(`Invoke-AmendedTipReplay`).

**Fix.** Accept a two-parent merge when:

- first parent is the reviewed tip, an amend of it (same rewrite key or
  tree), a recorded review/triage-fix commit, or the `origin/<branch>` tip
  after a fast-forward of that snapshot
- second parent is `origin/main` or an ancestor of it
- the only first-parent commit after that snapshot is the merge itself

Add `Test-IsRunnerMainCatchUpMerge` and call it from `Test-ReviewerTreeUnchanged`
before the `tip A -> B` failure.

### 2. High — conflict-repair cannot run `git merge`

`.claude/settings.json` denies `Bash(git merge:*)` and `PowerShell(git merge:*)`.
Keep that deny (G3-3 workaround this PR forbids).
`Get-ConflictRepairDeniedTools` currently **allows** merge, and the brief still
tells task-coder to run `git merge origin/main` (`briefs.ps1` ~466, ~481).
`Merge-OriginMainIntoBranch` **aborts** on conflict (`delivery.ps1` ~1239), so
the agent would have to start the merge and cannot.

**Fix.**

- Keep project deny. Add `git merge` to `Get-ConflictRepairDeniedTools`.
- `Merge-OriginMainIntoBranch -LeaveConflict`: on textual conflict, do **not**
  `merge --abort`; leave `MERGE_HEAD`.
- Brief + `task-coder.md`: resolve, `git add`, commit the merge. Do **not**
  list `git merge origin/main` as a coder step.
- Delivery catch-up still aborts on conflict (worktree stays clean). Only
  conflict-repair passes `-LeaveConflict`.

### 3. Medium — catch-up on a behind branch becomes `diverged`

`Invoke-Delivery` merges `origin/main` before `Sync-DeliveryBranch`. If local
is behind `origin/<branch>`, the merge commit is not an ancestor of remote;
`Get-DeliveryPushState` returns `diverged` and the push is refused.

**Fix.** `Sync-LaneBranchFastForward`: when `Get-DeliveryPushState` is
`behind`, `git pull --ff-only origin $Branch` **before** the catch-up merge.
Refuse if HEAD is not the task branch or the branch is `main`.

### 4. Low — restore lane tip if conflict-repair push fails

`Invoke-ArchitectConflictRepair` (~893-914): a clean runner merge that later
fails the lease-push leaves the lane merged and falls through to the agent
brief. The brief's "fast-forward if you lag" step is then wrong, and the push
error is swallowed.

**Fix.** Record `$preMergeTip`. On missing subjects, merge-check failure, or
lease-push failure: `Restore-LaneBranchTip` (`git merge --abort` if needed,
then `git reset --hard $preMergeTip`) **only** when HEAD is the task branch
and the branch is not `main`. Return the push/check error. Do not fall
through to the brief with a silent merge.

Combine mode (`-not $combine` is the current runner-merge path): start the
merge in both modes with `-LeaveConflict`. Non-combine + clean → push.
Combine + clean → brief (one fix commit on the merge). Conflict → leave in
progress, brief resolves.

### 5. Low — `gate.ps1 -SelfTest` vs `FLEX_ODBC_QUEUE_TASK`

`Resolve-GateTaskId` returns the env var first. Self-test
`resolve-task-from-branch` fails when `FLEX_ODBC_QUEUE_TASK=OTHER`.

**Fix.** Save / `Remove-Item Env:FLEX_ODBC_QUEUE_TASK` / restore around the
branch-resolution assertion. Add `resolve-task-from-env` that env wins, and
keep explicit `-TaskId` winning over env.

### 6. Low — missing `origin/main` looks like success

`Merge-OriginMainIntoBranch` (~1215): no `origin/main` → `Ok=$true, Merged=$false`.
Hermetic self-tests have no `origin`; that skip must stay. A configured
`origin` whose fetch/rev-parse fails must not look like success.

**Fix.** No `origin` remote → `Ok=$true, Merged=$false`. Fetch failure or
unresolvable `origin/main` after a configured `origin` → `Ok=$false`.

### 7. Medium — `Test-RustSurfaceDoc` list is incomplete

`3ea3374a` covered the `docs/*` files Rust tests read. Still skipped:

- `docs/agent-changes/gitattributes-agent-dir-normalize.md`
  (`gitattributes_normalize.rs`)
- `AGENTS.md`, `CONTRIBUTING.md` (`crate_surface.rs`)

Root `*.md` other than `CLAUDE.md` is docs-only (`gate.ps1` `Test-DocsOnly`,
`triage.ps1` `Get-TriageGatePlan`).

**Fix.** Add those three to `Test-RustSurfaceDoc` and the triage `rustDocs`
list. Call `Test-RustSurfaceDoc` before the `*.md` docs-only continue.
Self-tests: `docs-only-gitattributes-draft`, `docs-only-agents`,
`docs-only-contributing`; triage-gate-scope Kind `full` for each.

### 8. Medium — deny lists omit the G3-3 replay commands

`Get-BaseDeniedTools` omits `cherry-pick`, `update-ref`, `switch -c`,
`checkout -b`. `Get-ConflictRepairDeniedTools` omits `switch -c`,
`checkout -b`, `branch -f`, and (after High 2) must **deny** `git merge`.

**Fix.** Add them to both lists. Self-test `normal-mode-denylist` and
`repair-brief-agent`. Keep `.claude/settings.json` merge deny.

### 9. Low — `Get-CombinedReplayFixRefusal` accepts any merge

`delivery.ps1` ~854: a non-reviewed `$ReplayedTip` is allowed if
`Test-CommitIsMerge`. Any two-parent merge passes.

**Fix.** `Test-MergeSecondParentIsOriginMain`: second parent is `origin/main`
or an ancestor of it. Else refuse with a distinct message
(`combined repair replay parent must be a merge of origin/main`). Existing
fake-SHA tests still hit `exactly one fix commit` because `Test-CommitIsMerge`
is false on missing objects.

### 10. Docs nits (not behavior)

In `docs/agent-changes/g3-3-runner-reliability-followup.md`:

- Ranked-fix row 2: "prompt-only; `Test-ReviewNeedsRereview` is un-wired".
  Keep the helper; do not delete it.
- Ranked-fix row 1: store-shape checks (unique ids, frontmatter, malformed
  `- Task:`) stay whole-checkout under `-TaskId`.
- Open item "Replace `PowerShell(git *)`": conflict repair does **not** need
  agents to run `git merge origin/main`.

## Pitfall — `git rev-list --count A..merge` is wrong

A first implementation used:

```powershell
git rev-list --count "${first}..${branchTip}"   # must equal 1
```

That is **not** "only the merge commit". `A..M` for merge `M` of `A` and
`origin/main` also counts every commit on `origin/main` that `A` does not
have. After main advanced, the count is 2+, the guard still fails, and
self-test `delivery-catchup-reviewer-tree` reports:

`tip <reviewed> -> <merge>`

Use first-parent only:

```powershell
git rev-list --count --first-parent "${first}..${branchTip}"
```

That is 1 for a two-parent catch-up merge. Or skip the count: two parents +
first-parent identity checks are enough.

`--no-ff` on the runner merge makes the catch-up always two-parent when
`origin/main` is not already an ancestor (the early `merge-base --is-ancestor`
return still skips a no-op).

## Suggested tests (PowerShell, `--test-threads` N/A)

From repo root, `pwsh`:

```powershell
.\scripts\gate.ps1 -SelfTest
.\scripts\queue-runner.ps1 -SelfTestRepair
.\scripts\queue-runner.ps1 -SelfTestTooling
.\scripts\queue-runner.ps1 -SelfTestFixtureFreeze
.\scripts\queue-runner.ps1 -SelfTestSplit
.\scripts\check-fixture-freeze.ps1 -SelfTest   # ci-json-query-line may fail on main too
.\scripts\tracking\check.ps1 -SelfTest
```

New cases to add in `Invoke-RepairSelfTests` (that suite already has `origin`
and an advancing `main`; `New-FfRepo` does not):

- catch-up merge + `Test-ReviewerTreeUnchanged` OK
- unrecorded extra commit after the merge still fails
- behind `origin/<branch>` + advanced `main`: FF then merge →
  `Get-DeliveryPushState` is `ahead`, not `diverged`; guard OK
- `-LeaveConflict` leaves `MERGE_HEAD`; `Restore-LaneBranchTip` restores and
  refuses `main`
- no `origin` remote → `Ok=$true, Merged=$false`; origin without `main` →
  `Ok=$false`
- brief: `Do not run git merge`, `git add`, `commit the merge`; no step
  `N. git merge origin/main`
- `Get-ConflictRepairDeniedTools` contains `Bash(git merge:*)`

`Invoke-SplitSelfTests` `expectedByModule['delivery.ps1']` must list every new
top-level function (`Test-IsRunnerMainCatchUpMerge`,
`Test-MergeSecondParentIsOriginMain`, `Restore-LaneBranchTip`,
`Sync-LaneBranchFastForward`). The count assertion message still says 246;
bump it when the lists match.

## Out of scope (leave on the follow-up list)

- Slim the architect / resume subagents
- Timeout extension, scripted triage, operator memories
- Per-task `items.csv` split
- Replacing local `PowerShell(git *)` with an allow list
- Wiring `Test-ReviewNeedsRereview` into the spawn loop
- Running freeze at `reviewer-start`
- Direct push to `main`; this PR stays unmerged for a human

## Suggested shape of the code PR

One commit on this branch after `3ea3374a`. No force-push. Do not merge.
After the commit is green, start the code review from a clean comment thread.
