# G3-3 review round — `2bc739ba` + `7a717a5a`

- PR: https://github.com/flex-connect/flex-odbc/pull/1072
- Branch: `cursor/g3-3-runner-reliability-921d`
- Reviewed tip: `7a717a5a` (`Record the interactive git pull residual as a follow-up`)
- Implementation commit: `2bc739ba` (`Address final review findings in the G3-3 delivery guard`)
- Reviewer: Grok, 2026-12-29
- Do not merge. CODEOWNERS `@xsgao-github`.
- Do not post this as GitHub review comments unless the owner asks.

Verdict: **no blocking findings.** Prior High/Medium items on the delivery
guard are addressed or explicitly accepted. Residual work stays in
`docs/agent-changes/g3-3-runner-reliability-followup.md`. Land when CI on
`7a717a5a` is green.

Accepted disagreements from the previous round (owner / implementing agent):

| Item | Decision | Reviewer stance this round |
|---|---|---|
| M6 | Denylist only. Leave `.claude/settings.json` `git pull origin main` / `git checkout -b` for operators. | Accept. Residual is recorded in the follow-up. |
| Architect-gap | Trailer in `CLAUDE.md` only. Do not rewrite `docs/ai-assisted-development.md` 436–441. | Accept. The one-line `Fixture-Revision:` mention at 441 is the existing text, not a scope expansion. |
| H1 | Chain-walk catch-up merges (`Test-IsRunnerMainCatchUpMerge`) instead of `--first-parent` count. | Accept. Topology check is stricter than a count. |

---

## What `2bc739ba` changed

Delivery guard (`scripts/queue-runner/delivery.ps1`):

- Catch-up identity is parent topology, not `git rev-list --count A..merge`.
  `Test-MergeSecondParentIsOriginMain` (`679`) requires two parents and
  second parent ancestor of `origin/main`. `Test-IsRunnerMainCatchUpMerge`
  (`730`) walks first-parent, depth 50, fails extra non-merge commits.
- Remote-tip fast-forward: `Test-IsRunnerRemoteTipFastForward` (`791`) plus
  `Test-CatchUpBase` (`702`) accepts the origin branch tip when the recorded
  reviewer-start is an ancestor.
- Working-tree check on every guard path: `Test-ReviewerWorkingTreeUnchanged`
  (`2483`) from `Test-ReviewerTreeUnchanged` (`2497`).
- Combined conflict-repair requires a runner merge (origin/main second parent)
  and a single recorded fix commit on the replay (`Get-CombinedReplayFixRefusal`
  `989`).
- Restore refuses a dirty tree (`Restore-LaneBranchTip` `1515`).
- Conflict-repair push is plain `git push origin $branch` (`1099`), not force.

Role launch denylist (`scripts/queue-runner/briefs.ps1` `Get-BaseDeniedTools`
`522`): `git -C`, `git -c`, `git pull origin main`, `git switch -c`. Base list
still allows `git checkout -b` (operator / M6).

Gate cache (`scripts/gate.ps1` `Get-WorkingTreeId` `183`, `Get-GateReuseDecision`
`216`): reuse keyed on the tested working tree, not HEAD alone.

Fixture freeze (`scripts/check-fixture-freeze.ps1`): clean-merge tree of both
parents; a conflict resolution that is not that tree is a task revision.

`CLAUDE.md` `132–135`: `Fixture-Revision:` trailer on frozen-path commits after
the recorded fixture.

Self-tests in `scripts/queue-runner/selftest.ps1`: `delivery-catchup-reviewer-tree`,
`-amend`, `-legacy-fix`, `-latest-fix`, `-chain`, `-amend-changed`, `-dirty`,
`delivery-remote-tip-ff`.

## What `7a717a5a` changed

Follow-up only. Records the interactive-session residual: an operator session
can still `git pull origin main` / `git checkout -b` because
`.claude/settings.json` still allows them. Queue role launches deny those
commands. No code change.

---

## Prior findings — status at `7a717a5a`

### High (closed)

| ID | Ask | Status |
|---|---|---|
| H1 | Catch-up merge must not fail the reviewer-tree guard. | **Fixed** as chain walk. `delivery-catchup-chain` covers two merges, extra non-merge, and a non-main second parent. |
| H2 | Combined repair must be a runner merge of origin/main, not an arbitrary two-parent merge. | **Fixed.** `Get-CombinedReplayFixRefusal` plus `Test-MergeSecondParentIsOriginMain`. |

### Medium (closed or accepted)

| ID | Ask | Status |
|---|---|---|
| M1 | Remote-tip fast-forward after `Sync-LaneBranchFastForward`. | **Fixed.** `Test-IsRunnerRemoteTipFastForward`. `delivery-remote-tip-ff`. |
| M2 | Working-tree check on catch-up / amend / fix paths. | **Fixed.** `Test-ReviewerWorkingTreeUnchanged` on every `Test-ReviewerTreeUnchanged` path. `delivery-catchup-dirty`. |
| M3 | Combined repair topology. | **Fixed** with H2. |
| M4 | Restore must not clobber a dirty tree. | **Fixed.** `Restore-LaneBranchTip` skips when porcelain is non-empty. |
| M5 | Conflict-repair push without force. | **Fixed** at `delivery.ps1:1099`. `Push-BranchWithLease` remains only on the amended-tip replay path (`1831`), which still needs a lease on the fetched remote tip. |
| M6 | Deny `git pull origin main` / branch create in role launches. | **Accepted as denylist-only.** See residual below. |

### Low / backlog from the previous round

| ID | Status |
|---|---|
| L1–L10, B10 | Treated as addressed in `2bc739ba` (gate working-tree id, denylist `git -C`/`git -c`/`git switch -c`, freeze clean-merge tree, rust-doc surface, tracking check). Not re-opened. |
| Architect-gap | **Accepted deferral.** Trailer is in `CLAUDE.md` and `.claude/agents/task-architect.md` `99–101`. `docs/ai-assisted-development.md` 436–441 left as-is. |

---

## New findings this round

None High. None Medium.

### Low

**L-R1. `Test-MergeSecondParentIsOriginMain` fetches `origin` on every call**
(`delivery.ps1:685`). A chain of *n* catch-up merges fetches *n* times, plus
`Test-IsRunnerRemoteTipFastForward` (`797`). Fail-closed on network is correct.
Delivery already fetched. Extra fetches are noise and a flake surface if GitHub
blips mid-guard. Optional: fetch once in `Test-DeliveryGuard` / `Test-CatchUpBase`
and pass refs in.

**L-R2. Deny glob `Bash(git pull origin main:*)` may miss the exact command**
(`briefs.ps1` `Get-BaseDeniedTools`). Claude `Tool(prefix:*)` globs often need a
trailing token. `git pull origin main` with no extra args can slip through
while `git pull origin main --ff-only` is denied. Same class as the recorded
interactive residual; queue-only. Confirm against current Claude matcher, or
add a second deny of the exact command.

### Not defects

- `Push-BranchWithLease` on `Invoke-AmendedTipReplay` is a different path from
  conflict repair. Leaving the lease there is consistent with M5 as written.
- `Test-CatchUpBase` accepting `RemoteTip -eq Candidate` trusts already-pushed
  origin/branch commits. That is the FF contract, not a local unreviewed tip.
- Freeze still runs at delivery, not reviewer-start. Already ranked-fix 4 in
  the follow-up. Not re-opened here.

---

## Residuals (already recorded; do not expand this PR)

From `docs/agent-changes/g3-3-runner-reliability-followup.md` after `7a717a5a`:

1. Interactive sessions can still `git pull origin main` / `git checkout -b`
   via `.claude/settings.json`. Role launches deny them.
2. Fixture freeze at reviewer-start (ranked-fix 4), not only at delivery.
3. Leftover efficiency backlog (slim architect, timeouts, memories,
   `items.csv` split, replacing operator `PowerShell(git *)`).

---

## Self-test coverage vs the guard

Covered: two-merge catch-up chain; extra non-merge after the chain; non-main
second parent; amend / latest-fix / legacy-fix; dirty working tree; remote-tip
FF.

Not covered (optional, not blocking): deny-glob exact `git pull origin main`;
fetch-failure fail-closed in `Test-MergeSecondParentIsOriginMain`; combined
repair with a non-runner second parent (logic is in production code; add a
self-test if that path is easy to fixture).

---

## CI

This note is against tree `7a717a5a`. Do not merge on a red required check.
Unit-test and Conformance flakes on earlier SHAs of this PR (`49da4dba` /
`afdb0d14`) were not this tree; do not chase them here.
