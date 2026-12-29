# G3-3 fixture-freeze block and task-agent efficiency

- Status: investigation recorded 2026-12-28; reliability changes landed in the
  follow-up PR that adds this file. The PR stays open for owner review.
- Scope: queue runner, gate, tracking check, fixture-freeze guard, and the
  task-agent briefs. Triage routing, timeouts, and the git permission allow
  list stay out of that PR.
- Index: `docs/queue-lanes.md` § G3-3 runner reliability.

The investigation below is the read-only G3-3 report. Times are ET (UTC-5) on
Dec 28, 2026. Historical SHAs and the G3-3 unblock steps are unchanged.
File:line citations that moved after `main` at `529d6544`, or after the
reliability changes, now point at this branch.

Sources: both attached logs, the G3-3 record in `.local/queue/tasks.json`, git
history and reflog, runner scripts, and the Claude Code transcripts for
attempt 1 (`51410aa9`), attempt 2 (`a7983b3f`), triage (`7277eddb`), and 10
subagents.

## Summary

- **Cause.** The gate failed because unrelated tasks had merged on `main`. The
  architect worked around a denied git command and rewrote the branch. Later
  it edited a frozen spec without the `Fixture-Revision` trailer. The runner's
  automatic repair of rewritten SHAs is off when the last commit came after
  the last review.
- **Triage.** Escalating was correct under the rules in force that night. The
  runner would have refused the other verdicts.
- **Recovery.** G3-3 can be unblocked without rewriting history again. Accept
  `93d08ff5` as the fixture commit, then run `-MarkReady`.
- **Efficiency.** Startup size is about the same as a manual session (28-30K
  vs 32K tokens). The loss comes from process: a fragile tracking check,
  repeated gates, low-severity review loops, cold-start handoffs, and an
  architect that does too much itself.

## 1. Why the pipeline could not fix it

### Timeline

| Time | Event |
|---|---|
| 20:41:45 | DP7 (PR #1061) merges and leaves its tracking item open on `main`. |
| 20:42 | G3-3 starts from `7e182720`. |
| 20:53 / 21:19 | Fixture `645b9412` and implementation `a0087b35`. The early PR #1067 still points at `a0087b35`. |
| 21:14 | First gate stops after 39s: `DP7: - Task 'DP7' is done; close the item`. The coder runs its own subset of tests. |
| 21:25 | Architect closes DP7, G3-3, G3-X1 by hand (`e8b39e40`) because `update-tracking.ps1` is not allowed. PR #1066 (`eb55c21f`, 21:33) later closes DP7 too. |
| 21:25-21:37 | The architect's gate finds the `ffi_statement_split` guard failure. |
| 21:37:57 | Fixture revision `b9ee207a` is recorded. |
| 21:38 | Gate stops again: `C5`, `F29`, `S10` are done in the queue but open on this older branch. |
| 21:40-21:41 | `git checkout -B` and `git branch -f` are denied. The architect uses `git switch -c`, `git cherry-pick`, and `git update-ref`. `b9ee207a` becomes `4d38257c`. |
| 22:15 | Third tracking stop: `M12: - Task 'M12' is done; close the item` (merged 21:44 in `a1c081ff`). |
| 22:51 | Second replay, same method, no conflicts. `4d38257c` becomes `115cb2f3`. |
| 22:53:39 | Architect commits `93d08ff5` on `docs/test-specs/` with no trailer. |
| 23:36 / 23:37 | Last `reviewer-start` at `0871a10d`, then a docs-only fix `52bb55c7`. |
| 23:42:43 | Delivery blocked. |

The log attributes "replayed branch 4d38257c" to the coder. The architect did
both replays. The runner labels every `implemented` event as coder.

### Trigger: the gate's tracking check

On `main` at `529d6544`, `scripts/gate.ps1:168` ran `check-tracking.ps1`,
which compared the branch with the **live** queue
(`scripts/tracking/check.ps1:256`, `:282`). If another task closed an item on
`main` during the run, the gate failed before any test. CI was unaffected
because it has no local queue. The architect's reasoning: "If the gate fails
due to branch staleness, I can't set reviewed."

After the reliability change, the gate resolves the current task and passes
`-TaskId` (`scripts/gate.ps1:304`, `:382`). Live-queue and merged-PR checks
cover only the items that task owns or changed
(`scripts/tracking/check.ps1:150-157`, `:332`).

### How the architect rewrote history

- `.claude/settings.json` denies `git merge`, `rebase`, `reset`. The brief
  also forbids `git pull` (`scripts/queue-runner/briefs.ps1:83`). Merging
  `main` in was therefore unavailable to the agent.
- The runner denies `git checkout -B` and `git branch -f`
  (`scripts/queue-runner/briefs.ps1:530-531`): the runner alone rewrites the
  branch.
- The local `.claude/settings.local.json` allows `PowerShell(git *)`, so
  `switch`, `cherry-pick`, and `update-ref` got through.
- The method came from shared Claude auto-memory:
  `~/.claude/projects/C--Users-xsgao-repos-flex-connect-flex-odbc/memory/repo-denies-rebase-merge-reset.md`
  ("cherry-pick onto a fresh branch to replay work onto main"). All task
  agents load that `MEMORY.md`.

### The freeze check

- **Recording.** `queue-control.ps1 -Checkpoint -Event fixture-committed`
  stores HEAD (`scripts/queue-control.ps1:955`). The newest event wins
  (`scripts/queue-runner/delivery.ps1:2025` and the reverse scan inside
  `Test-FixtureFreezeForTask`).
- **Call path.** `Test-DeliveryGuard` (`delivery.ps1:2190`) ->
  `Test-FixtureFreezeForTask` (`:2025`) -> `check-fixture-freeze.ps1`.
- **Error site on `529d6544`.** `scripts/check-fixture-freeze.ps1:103-107`
  ran `git merge-base --is-ancestor` and failed closed. After the reliability
  change, a non-ancestor SHA is remapped by patch-id or frozen-file contents
  (`scripts/check-fixture-freeze.ps1:177-182`).
- **Trailer rule.** Frozen: `test-data/expected/`, `docs/test-specs/`,
  `tools/sqlserver-baseline/Scenarios/`
  (`scripts/check-fixture-freeze.ps1:35-39`). Each commit touching a changed
  frozen path needs a line matching `^Fixture-Revision:[ \t]*\S`
  (`:65`, `:225`). "a trailer on a different commit does not exempt the path"
  (`docs/queue-lanes.md:1099-1100`). `test-harness/` is not frozen.
- It runs only at delivery.

### Why auto-remap skipped

The remap exists. `Get-ReplayedCommit`
(`scripts/queue-runner/delivery.ps1:1162`) maps old SHAs by unique subject,
then by `git patch-id --stable`, and `Update-TaskReplayRecords` applies them.

`Sync-ReplayedTaskProgress` (`delivery.ps1:1367`) calls it before the guard
only when the last `reviewer-start` tip equals the branch tip, or a runner
marker (`pr-conflict`, `pr-repair`, `tip-replayed`) follows. The last review
was at `0871a10d` and the tip at `52bb55c7`. The other guard,
`Test-ReviewerTreeUnchanged` (`delivery.ps1:2077`), accepts that same
post-review fix. Without the final low finding, the remap would likely have
run and exposed the trailer error directly.

`docs/queue-lanes.md:1198`: "the architect must re-checkpoint
fixture-committed after a rebase/amend". Neither the brief nor
`task-architect.md` repeats this. A checkpoint at the tip would also waive
all earlier changes.

### Why the trailer was missing

- The rule for the architect sits in one very long brief line
  (`scripts/queue-runner/briefs.ps1:87`).
- `task-architect.md:95-98` allows "a documentation-only correction yourself
  with the reason in the notes" and never mentions the trailer.
- Before 21:20 the architect reasoned about the rule. It auto-compacted at
  21:20 and 22:43. Neither summary keeps it. **Inferred:** compaction dropped
  the rule.
- The later reviewer accepted `93d08ff5` without checking the trailer.

### Why triage escalated

| Verdict | Blocker |
|---|---|
| `fix`, rewrite `93d08ff5` | "the fix does not descend from the pre-triage tip" (`scripts/queue-runner/triage.ps1:200`). Only tip amends pass. |
| `fix`, remap only | A fix must change something. Amend remapping covers only the old tip. |
| `fix`, edit spec | `docs/test-specs/` is forbidden (`triage.ps1:216`). |
| `repair` | Needs a `pr-conflict` or failure fingerprint, which `Set-TaskGuardBlock` (`delivery.ps1:2172`) never sets. |
| `tooling` | Refused when evidence names `docs/test-specs/` (`triage.ps1:360`). FL1's plain stale-SHA block earlier that day did get a tooling fix. |
| `retry` | Would hit the same deterministic error. |

### Verdict

Escalation was the **intended safety behavior**. The system around it has
**design gaps**: the tracking trigger, a leaky deny list plus operator
memories, two guards that disagree on post-review fixes, a prompt-only
trailer rule checked too late, and a `repair` suggestion the runner always
refuses.

It recurs: 22 `fixture-freeze-blocked` events across 20 tasks (8 not an
ancestor, 11 missing trailer, 3 no recorded commit).

## 2. Recovering G3-3

### Verified state

- `blocked`, stage `reviewed`, 2 attempts. Local tip `52bb55c7`, remote tip
  `a0087b35`. The branch is not checked out anywhere (lane 2 moved to Q1).
- `b9ee207a` is not an ancestor of `52bb55c7`;
  `115cb2f3bc7e5d1604166ac4f9d8a4a3d7251798` is.
- `b9ee207a` -> `4d38257c` -> `115cb2f3` share subject, patch-id `3d7765d2`,
  and blobs (`15d90524` spec, `b1a2c569` test). The subject matches once, so
  `-MarkReady` maps it.
- Freeze check from `115cb2f3` fails:
  `docs/test-specs/phase-11/ffi-statement-split.md changed after fixture commit 115cb2f3bc7e without a Fixture-Revision trailer`.
  From `93d08ff5` it passes (3 files).
- `93d08ff5` is the only offender. It edits that spec and
  `docs/memory/agreed-findings.md` (+27/-21). The spec now says "41 required
  ... in STATEMENT_TESTS (23 from the original split plus 18 added since)"
  instead of "41 original ... from the old statement.rs". No tests change.
  The 23:22 review verified it.

### What fails

- `-MarkReady` alone: still fails on the trailer.
- `-Unblock`: only resets status and attempts
  (`scripts/queue-control.ps1:1015-1038`).
- Appending a commit with the trailer: `93d08ff5` still lacks one.

### Option A (recommended): no history rewrite

This reuses the normal "new fixture-committed checkpoint" mechanism.

```powershell
cd C:\Users\xsgao\repos\flex-connect\flex-odbc

# 1. Check state (read-only)
git rev-parse --short=8 feat/g3-3-teardown-orphan-resend        # expect 52bb55c7
git show 93d08ff5 -- docs/test-specs/phase-11/ffi-statement-split.md
.\scripts\check-fixture-freeze.ps1 -FixtureCommit 93d08ff5 -Head feat/g3-3-teardown-orphan-resend
#    expect exit 0: "fixture freeze passed (3 files checked)"

# 2. Hold the task so the runner does not start a new triage after the checkpoint
.\scripts\queue-control.ps1 -Block G3-3 -Reason 'operator re-recording fixture commit'

# 3. Record 93d08ff5 as the accepted fixture commit (-Checkpoint records HEAD of -RepoRoot)
git worktree add --detach .worktrees\g3-3-fix 93d08ff5
.\scripts\queue-control.ps1 -Checkpoint G3-3 -RepoRoot .worktrees\g3-3-fix -Event fixture-committed -Detail 'operator: accept reviewed spec wording in 93d08ff5 as fixture revision'
#    No -Stage. Expect: "G3-3 - blocked - stage reviewed - ..."

# 4. Remove the temp worktree
git worktree remove .worktrees\g3-3-fix

# 5. Hand back to the runner
.\scripts\queue-control.ps1 -MarkReady G3-3 -Detail 'operator: fixture commit set to 93d08ff5; gate was green at 52bb55c7'
```

Step 2 matters because triage retakes a blocked task whose last event is not
`triage`, except for `operator block:` errors. `-MarkReady` clears it.

Recording `93d08ff5` waives only changes up to there.
`docs/queue-lanes.md:1198-1200` mentions operator re-checkpointing, but this
exact sequence is derived from the code and was not run.

### Option B: drop the wording change (append only)

Restore just the spec from `115cb2f3` and commit, then `-MarkReady`.
`git revert 93d08ff5` would also undo the other fix. The check ignores paths
with no net diff; this path is inferred from code. The low finding returns,
and a local gate would likely fail on P20 (merged 23:47). Re-applying the
change afterward with a trailer would still fail.

### Option C (destructive): rewrite as triage proposed

Agents in this repo cannot run `git rebase`.

```powershell
git branch backup/g3-3-52bb55c7 52bb55c7
git worktree add -b tmp/g3-3-rewrite .worktrees\g3-3-fix cad9b80a
cd .worktrees\g3-3-fix
git cherry-pick 93d08ff5
git commit --amend -m 'Fix G3-3 review findings 3 and 5 (spec wording, agreed-findings summary)' -m "Fixture-Revision: review finding 3, wording only`nCo-Authored-By: Claude Code <noreply@anthropic.com>"
git cherry-pick 93d08ff5..52bb55c7          # keep every subject line unchanged
git diff --exit-code 52bb55c7 HEAD          # must print nothing
..\..\scripts\check-fixture-freeze.ps1 -FixtureCommit 115cb2f3 -Head HEAD -RepoRoot .
$new = git rev-parse HEAD
cd ..\..
# DESTRUCTIVE: rewrites local history
git update-ref refs/heads/feat/g3-3-teardown-orphan-resend $new 52bb55c78ff61befade1c80c133ddef297b9a923
git worktree remove .worktrees\g3-3-fix
.\scripts\queue-control.ps1 -MarkReady G3-3 -Detail 'operator: added Fixture-Revision trailer; tree unchanged'
```

Because `0871a10d` gets rewritten, `-MarkReady` moves the review snapshot to
the new tip. Same end result as A, with more risk.

### For every option

- Lane 2 picks it up when free and goes straight to delivery.
- **The runner will push with --force-with-lease**, replacing `a0087b35`
  (`scripts/queue-runner/delivery.ps1:1505`). The architect's earlier rewrite
  makes this necessary in every option. Do not push by hand.
- Leave the branch unchecked-out, or delivery fails
  (`delivery.ps1:2277`).
- `main` moved on. Both sides changed `docs/tracking/items.csv` one row
  apart. The original investigation did not test the merge.

## 3. Why task-* agents feel slower

G3-3 is an outlier: the only task timeout in 93 attempt logs since Dec 24
(median 41 min, p90 92 min). Branch size: 16 files, +2956/-78.

### Time

The summary is coarse. "coder 1:01:12" spans first coder start to first
review start, and "review -" just means no `reviewed` event
(`scripts/queue-runner/progress.ps1`).

**Attempt 1 (150 min)**

| Window | ~Min | Activity |
|---|---|---|
| 20:42-20:45 | 3 | Architect setup, 79 tool calls |
| 20:45-20:54 | 9 | Tester |
| 20:54-21:14 | 20 | Implementation |
| 21:14-21:25 | 11 | Tracking failure, fallback tests, architect reads diff, hand-closes DP7 |
| 21:25-21:37 | 11 | Long gate 1 (found real failure) |
| 21:37-21:41 | 5 | Fixture fix (1 min), failed gate, replay 1 |
| 21:41-21:55 | 13 | Long gate 2 |
| 21:55-22:04 | 8 | Review 1 |
| 22:04-22:15 | 11 | Coder fixes |
| 22:15-22:42 | 27 | Coder works around the tracking failure: `test.ps1` overruns the tool timeout, manual line counts, reruns, polling |
| 22:42-22:52 | 9 | Architect chases a false line-budget alarm, then replay 2 |
| 22:52-22:56 | 4 | Spec wording and a fmt failure |
| 22:56-23:09 | 14 | Long gate 3 |
| 23:09-23:12 | 3 | Re-review killed |

The 22:03-22:53 gap was not spec work. That event was written 11s after the
spec commit. Roughly 45 minutes trace back to the tracking check.

**Attempt 2 (30 min)**

| Window | ~Min | Activity |
|---|---|---|
| 23:12-23:19 | 6.5 | Restart. Failed tries to parse `tasks.json`. Found old findings by grepping the prior transcript. |
| 23:19-23:22 | 3.5 | Review 2: 2 low |
| 23:22-23:36 | 14 | About a minute of edits, then long gate 4 |
| 23:36-23:38 | 1.5 | Review 3: 1 low, a line range the previous fix shifted |
| 23:38-23:43 | 5 | 4-line docs edit, long gate 5 |

### Gates

9 `gate.ps1` calls: 3 stopped at tracking, 1 at fmt, 1 test failure, 4
passes. The five long ones took about 55 of 180 minutes (tests: 9:49, 10:51,
11:45, 9:28, 3:08).

- On `529d6544`, "after any review fix, run the full gate again"
  (`briefs.ps1:91`; `task-architect.md:78-79`; `task-reviewer.md:57-58`).
  The docs-only skip looked at the whole branch, so Rust tests reran.
- No cache and no narrower mode. After 600s the command goes to the
  background and agents poll with sleeps.
- After the reliability change, `scripts/gate.ps1` reuses a prior green Rust
  result when only documentation changed since that green tree
  (`scripts/gate.ps1:428-450`).

### Review loop

6 findings (2 medium, 4 low), then 2 low, then 1 low. The 3-round cap is
prompt-only and is not carried across attempts. Re-reviews were scoped
correctly. On `529d6544`, `task-reviewer.md` had no severity policy, and
lines 27-28 made every untested guard path a finding. Two of the final three
findings were stale line numbers.

After the reliability change, low findings are batched and do not start
another review pass (`.claude/agents/task-reviewer.md:68-72`;
`.claude/agents/task-architect.md:69-71`;
`scripts/queue-runner/briefs.ps1:87`).

### Usage (from transcripts)

| Attempt | Agent | Turns | Peak ctx | Cache read | Output |
|---|---|---|---|---|---|
| 1 | architect | 366 | 223K | 43.6M | 291K |
| 1 | coder x3 | 267 | 223K | 27.1M | 215K |
| 1 | tester x2 | 52 | 208K | 6.0M | 66K |
| 1 | reviewer x2 | 100 | 197K | 9.4M | 98K |
| 1 | total | 785 | | 86.1M | 670K |
| 2 | architect | 77 | 153K | 7.8M | 52K |
| 2 | reviewer x2 | 46 | 117K | 2.7M | 38K |
| 2 | coder | 16 | 27K | 0.3M | 4K |
| triage | triage | 35 (59 calls) | 96K | 1.8M | 34K |

- The architect is 51% of cache reads in attempt 1 and 72% in attempt 2. It
  reads driver code, replays, runs gates, and reads runner internals. It
  wrote no driver code. `briefs.ps1:73` ("You may fix work yourself") is
  looser than `task-architect.md`.
- Attempt 1 usage is missing from the log because the process was killed.
  `turns=8` and `in=5924` cover only the final segment. `usage-model` totals
  include subagents.
- `cli_cost_usd` is unreliable (`scripts/queue-usage.ps1:10-12`,
  `unrecognized_model` on stderr). **Estimate** at the earlier Pareto peak
  rates: about $1 for attempt 1 and $0.14 for attempt 2.
- Each "resume" is a cold Agent call. `env.rs` was read 60 times across 7
  contexts; 21 files were read in 3 or more.
- Four auto-compactions (`CLAUDE_CODE_AUTO_COMPACT_WINDOW=256000`), about
  30s each.
- The coder runs `deepseek-quick` and the coordinator `deepseek-standard`.

### Context

| Item | Size |
|---|---|
| First turn: architect / subagent / triage | 28-30K / 15K / 20K tokens |
| First turn: 3 manual sessions | 32K tokens |
| `CLAUDE.md` / `MEMORY.md` | 11.3K / 9.6K chars |
| Agent prompts | 10.3K architect, 2.7-5.9K others (bytes) |
| Briefs: architect / triage / subagent | 10-16K / 18.8K / 1.1-6.5K chars |
| Path rules per long agent context | about 72K chars |

The triage brief carried 3.1K of CI output for the old head.
`odbc-execute.md` and `odbc-connect.md` (18K) both glob
`docs/test-specs/phase-0/**`.

### Permissions

Queue agents use `acceptEdits`
(`scripts/queue-runner/claude-invoke.ps1:285`); sampled manual sessions used
`auto`. Roughly 65 calls were refused: `update-tracking.ps1` (required by
`briefs.ps1:82`), individual check scripts, inline parsing of `tasks.json`,
even `grep` naming `queue-runner.ps1`, and test logs in `%TEMP%`. The
brief's timeline omits recorded SHAs.

Three manual sessions the same evening had the same model and memory, no
subagents, zero comparable refusals in 235 calls, and at most one gate. They
were lighter tasks, so this is indicative only.

Also, the task goal says "Do not change any expectation, spec, baseline, or
test-data" although the tester stage writes a spec, and the early PR opened
before a green gate.

## 4. Fixes, ranked by impact

Savings are estimates for a G3-3-like run. None adds destructive git to
normal flow.

| # | Fix | Where on `529d6544` | Saving | Risk |
|---|---|---|---|---|
| 1 | Scope the gate's queue/tracking check to the current task. Downgrade errors for items closed on `origin/main` or already stale at the branch point. Check the rest on `main`. | `gate.ps1:168`, `tracking/check.ps1:250-283` | ~45 min; removes the replay trigger | Low |
| 2 | One batched fix for low findings and no re-review for them. Persist round counts. Cite symbols, not line numbers. | `briefs.ps1:87`, `task-reviewer.md:26-64` | ~20 min, most attempt-2 tokens | Low if medium+ and security still block |
| 3 | Cache green test results by non-docs tree hash; run `cargo fmt` first; targeted tests mid-loop, one full gate last. | `gate.ps1:211-250`, `briefs.ps1:91` | 5-15 min per avoided gate | Low (cache on clean tree); medium for mid-loop scoping |
| 4 | Check freeze at `reviewer-start`. Align the remap with `Test-ReviewerTreeUnchanged` and match by patch-id. Record approved spec revisions in the queue instead of only in trailers. Add the rule to `task-architect.md`. | `check-fixture-freeze.ps1:103-143`, `delivery.ps1:1139`, `:1315`, `queue-control.ps1` | Avoids late blocks (22 recorded) | Low-medium; keep expectations strict |
| 5 | Slim the architect to coordination. Continue existing subagents, store briefs and findings per task. For small tasks try one builder plus an independent reviewer. | `briefs.ps1:72-74`, `task-architect.md:10-22`, `:58-69` | 20-40% tokens, 10-20 min | Low; medium for merged roles |
| 6 | Allow the read-only check scripts and `update-tracking`, add a read-only `-Show <id>` with SHAs, keep gate logs readable, and tell agents to stop on unrelated gate failures. | `.claude/settings.json`, `queue-control.ps1`, `task-coder.md` | A few min, up to ~25 in a failure | Low |
| 7 | Replace `PowerShell(git *)` with an allow list; deny ref rewrites. Let only the runner sync, by merging `main` in. Keep operator memories out of queue agents. | `settings.local.json`, `briefs.ps1`, `claude-invoke.ps1:289` | Prevention | Medium; preserve conflict repair. Ship after or with #1. |
| 8 | Scripted diagnosis for known guard errors. One bounded timeout extension when progress is recent. Persist usage on timeout. | `triage.ps1`, `claude-invoke.ps1:349` | ~4 min per triage; ~9 min per timeout | Low |

Fixes 1-3 overlap in time, so do not add them up. Minor: correct phase
timing in `progress.ps1`, drop stale CI excerpts, review whether the coder
belongs on `deepseek-quick`.

### Side note

The repo's `.git/config` sets `user.name=selftest`,
`user.email=selftest@example.invalid`, and G3-3 commits use it. Several
self-tests use those values, e.g. `scripts/tracking/check.ps1` baseline
setup, which ignores a failed `git init`. The actual source is unconfirmed.

## Verified vs inferred

- Verified: git facts, code paths, transcript events, timings, tokens.
- Approximate: refusal count and time attribution.
- Inferred: compaction as the cause of the missing trailer, savings, dollar
  cost, the untested recovery writes.

## Status of the ranked fixes

The follow-up PR implements five reliability items. Ranked-fix numbers below
are the investigation's ranking, not the PR item numbers.

| Ranked fix | PR item | Status |
|---|---|---|
| 1. Scope the gate tracking check | Item 1 | Done. `scripts/gate.ps1` resolves the current task and passes `-TaskId`. Live-queue and merged-PR checks cover only items that task owns or changed. Store-shape checks (unique ids, frontmatter, malformed `- Task:`) stay whole-checkout under `-TaskId`. CI on `main` keeps `-SkipQueue`. |
| 2. Batch low findings; no extra re-review | Item 2 | Done in briefs and agent prompts. `Test-ReviewNeedsRereview` covers the low-only rule but is not wired into the runner; keep the helper. Round counts are still prompt-only and are not persisted. |
| 3. Reuse a green gate when only docs changed | Item 3 | Done for the cache keyed by the tested working-tree tree. Docs that Rust tests read are not docs-only. Mid-loop targeted tests and "fmt first" stay open. |
| 4. Freeze remap by patch-id / contents | Item 5 | Partial. A non-ancestor fixture SHA remaps by `git patch-id --stable` or by a frozen-tree delta whose parent signature matches the recorded fixture. Freeze still runs at delivery, not at `reviewer-start`. Approved spec revisions are still trailer-only. `task-architect.md` now requires the `Fixture-Revision:` trailer on a documentation-only correction that touches a frozen path. |
| 5. Slim the architect | — | Open. |
| 6. Allow required scripts and `-Show` | — | Partial. Agents checkpoint `reviewed` with the gate result and drift note when the gate fails only on unrelated drift. The permission allow list and `-Show` stay open. |
| 7. Git allow list, runner merge, operator memories | Item 4 | Partial. Agents are forbidden to rebase, replay, cherry-pick onto `main`, `update-ref`, or recreate the branch. The base deny list keeps `git checkout -b` allowed because the architect creates the task branch; `git switch -c` and `git checkout -B` stay denied. The runner merges `origin/main` at delivery and starts the merge on the conflict-repair path; on a conflict it leaves the merge in progress for the agent to resolve, `git add`, and commit. `PowerShell(git *)` and operator memories stay open. |
| 8. Scripted triage and timeout extension | — | Open. |

Item 4 of the PR also keeps the legacy remap path for already rewritten
branches.

## Agent process model: fresh processes, warm subagents

Decision: keep the fresh-process design. Every runner invocation is a new
`claude -p` process with no conversation history; `Invoke-Claude` passes no
`--resume`, `--continue`, or `--session-id`
(`scripts/queue-runner/claude-invoke.ps1`). That covers the main architect,
conflict repair, PR follow-up, triage, queue repair, and proposer. Within one
architect process, `task-tester`, `task-coder`, and `task-reviewer` are
subagents spawned through the Agent tool; they live only inside that process,
and "resume task-tester" in the brief means within the same architect session.
State across restarts is the task record in `.local/queue/tasks.json` (stage,
attempts, `last_error`, progress events, commits) and the brief built from it,
not conversation history.

Why fresh: the queue is the memory, so a task survives a crash, timeout, or
abort; fresh context per task prevents anchoring on a previous task's
assumptions and keeps review independent; context stays bounded; two lanes stay
isolated without routing or ownership locks.

What fresh costs: cold-start re-reads and incomplete handoff state. F26 and T2
both blocked on fixture freeze because the architect replayed commits onto
`origin/main` during review-fix and the queue record kept pre-replay SHAs;
`Sync-ReplayedTaskProgress` no-ops when the last `reviewer-start` tip is the
pre-replay tip and no replay marker follows. A warm agent would have known its
own replay, but the fix belongs in the durable record: auto-record the replay
mapping or re-record SHAs on replay, not keep agents warm.

## Open items

### Per-task `docs/tracking/items.csv` split

- **Approach.** Stop regenerating one shared CSV for every tracking edit.
  Keep `docs/tracking/items/<YYYY-MM>/<id>.md` as the store and generate
  per-task or per-month views, so one lane's closure does not rewrite a row
  another in-flight branch still carries.
- **Risk.** Medium. Dashboards, `update-tracking.ps1`, and the baseline-id
  guard all read the current views.
- **Expected savings.** Removes the remaining `items.csv` merge conflicts
  after the scoped gate check. Minutes per conflicted delivery, not the
  45-minute G3-3 replay loop.

### Replace `PowerShell(git *)` with an allow list

- **Approach.** Replace the local `PowerShell(git *)` allow with an explicit
  list: `status`, `diff`, `log`, `add`, `commit`, `checkout <branch>`,
  `fetch`. Deny `switch -c`, `cherry-pick`, `update-ref`, `rebase`, `reset`,
  and `checkout -B`.
- **Risk.** Medium. Conflict repair does not need agents to run
  `git merge origin/main`: the runner starts the merge and leaves it in
  progress. The allow list must still deny replay and branch rewrites.
- **Expected savings.** Prevention. G3-3 spent two history rewrites on
  commands the deny list did not catch.

### Interactive sessions can still `git pull origin main`

- **Approach.** The role launch denylists cover runner-launched children, but
  `.claude/settings.json` still allows `git pull` and `git branch` for
  interactive operator sessions. Close that with the same allow-list change
  as replacing `PowerShell(git *)`, or deny `git pull origin main` there.
- **Risk.** Low. Operator sessions are not queue agents; the residual is an
  interactive `claude` that pulls `main` into a task branch outside the
  runner.
- **Expected savings.** Prevention. Same bucket as replacing
  `PowerShell(git *)`.

### Check fixture freeze at `reviewer-start`

- **Approach.** Run `scripts/check-fixture-freeze.ps1` when the
  `reviewer-start` checkpoint is recorded, not only at delivery. Record
  approved spec revisions in the queue instead of only in trailers.
- **Risk.** Low-medium. Keep the expectations strict; a freeze failure at
  review time must still block delivery.
- **Expected savings.** Avoids late blocks (22 recorded in the investigation).

### Efficiency backlog

- **Approach.** The remaining ranked fixes stay open: slim the architect
  (ranked 5), allow the required scripts and add `queue-control.ps1 -Show`
  (ranked 6), and the scripted triage fast path plus one capped timeout
  extension (ranked 8). See the ranked-fix table above.
- **Risk.** Low to Medium per item; the architect split is Medium if tester
  and coder roles are merged.
- **Expected savings.** 20-40% tokens and 10-20 min on a G3-3-like run; about
  4 min per deterministic triage; about 9 min per timeout that was still
  making progress.

### Keep operator memories away from queue agents

- **Approach.** Launch queue `claude -p` processes with a clean memory
  directory, or set the Claude Code flag that skips user/project auto-memory.
  Keep operator notes in the operator session only.
- **Risk.** Low if the runner owns the launch environment. Medium if a
  needed repo memory is dropped with the operator notes.
- **Expected savings.** Prevention. The G3-3 replay method came from that
  shared memory file.

### Keep the architect to coordination and reuse subagents

- **Approach.** Tighten the architect brief so it does not read driver code
  or run the long gate itself. Resume the same tester, coder, and reviewer
  within one architect process instead of a cold Agent call; cross-invocation
  handoffs stay fresh (see "Agent process model" above). Store the brief and
  findings under `.local/queue/` for the task.
- **Risk.** Low for coordination-only. Medium if tester and coder roles are
  merged.
- **Expected savings.** 20-40% tokens and 10-20 min on a G3-3-like run.

### Allow the scripts the briefs require, plus a read-only task show

- **Approach.** Allow `update-tracking.ps1` and the read-only check scripts
  the briefs already name. Add `queue-control.ps1 -Show <id>` that prints
  one task record, recorded SHAs, and the last gate note. Keep gate logs
  readable after a 600s backgrounding.
- **Risk.** Low. `-Show` is read-only. Allowing `update-tracking.ps1` lets
  the architect close items without hand-editing generated views.
- **Expected savings.** A few minutes normally, up to ~25 min in a tracking
  or permission failure.

### Scripted triage fast path for known guard errors

- **Approach.** When `last_error` matches a known guard
  (`fixture freeze:`, `reviewer tree changed`, tracking drift), run a
  scripted diagnosis before spawning triage. Map a rewritten fixture SHA,
  report a missing trailer, or tell the operator to `-MarkReady`.
- **Risk.** Low if the script only classifies and never rewrites history.
- **Expected savings.** About 4 min per triage on those deterministic
  blocks.

### One capped timeout extension on recent progress

- **Approach.** If the task checkpointed within the last stage window, grant
  one extension capped at the original timeout. Persist usage when the
  process is killed.
- **Risk.** Low if the extension is once per attempt and still hard-capped.
- **Expected savings.** About 9 min per timeout that was still making
  progress. G3-3 attempt 1 hit the 150 min cap during a late re-review.

### Leaked `.git/config` identity `user.name=selftest`

- **Approach.** Find the self-test that writes the primary checkout's
  `.git/config`. Make every self-test use `git -C <temp>` and
  `git init` only under `%TEMP%`. Restore the operator identity in a
  dedicated local config, never in the shared repo config.
- **Risk.** Low. The leak publishes `selftest@example.invalid` on every
  commit from that checkout.
- **Expected savings.** None for runtime. It stops false attribution on
  queue commits.

## Apply note

This file is the investigation and the follow-up list. The reliability PR
already applied items 1-5 of the owner request. The open items above are
not applied here.
