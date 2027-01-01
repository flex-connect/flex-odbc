# G3-3 review round 2 — `19adb47f` + `551ebe06`

- PR: https://github.com/flex-connect/flex-odbc/pull/1072
- Branch: `cursor/g3-3-runner-reliability-921d`
- Reviewed tip: `763e8fa6` (merge of `origin/main` after the two commits below)
- Implementation: `19adb47f` (`Fix the two Low review findings in the delivery guard`)
- Tracking: `551ebe06` (`Renumber the PR #1072 tracking item to W34`)
- Prior round: `docs/agent-changes/g3-3-review-round.md` (`a574e40f`)
- Reviewer: Grok, 2026-12-29
- Do not merge. CODEOWNERS `@xsgao-github`.
- Do not post this as GitHub review comments unless the owner asks.

Verdict: **no blocking findings.** L-R1 and L-R2 from round 1 are fixed.
No new High or Medium. W34 rename is the right collision fix against
`origin/main` W33 from #1092.

---

## Prior lows — status

| ID | Ask | Status |
|---|---|---|
| L-R1 | Fetch `origin` once per catch-up chain, not once per merge in the walk. | **Fixed.** `Test-IsRunnerMainCatchUpMerge` fetches once (`delivery.ps1:738`), then calls `Test-MergeSecondParentIsOriginMain -NoFetch` (`779`, `784`). Default still fetches for the other single-call sites (`1015`, `1165`, `2587`). `delivery-catchup-chain` asserts `-NoFetch` after the walk. |
| L-R2 | Deny the exact `git pull origin main` command, not only `git pull origin main:*`. | **Fixed.** Exact `Bash`/`PowerShell` patterns added in `Get-BaseDeniedTools`, `Get-ConflictRepairDeniedTools`, `Get-PrFollowUpDeniedTools`, and `Get-TriageDeniedTools`. `normal-mode-denylist` asserts all four lists contain both. |

---

## What `19adb47f` changed

- `Test-MergeSecondParentIsOriginMain` takes `[switch]$NoFetch`.
- Chain walk fetches once, then reuses `origin/main`.
- Exact `git pull origin main` deny on every role-launch list.
- Self-tests: `-NoFetch` on the chain tip; denylist exact-command contains.

## What `551ebe06` changed

`origin/main` landed #1092 as tracking **W33**. This PR's item is now **W34**
in `docs/tracking/items.csv` and `docs/tracking/items/2026-12/W34.md`.
`W33.md` is no longer this PR's file.

---

## New findings this round

None High. None Medium. None Low.

### Not defects

- `Test-IsRunnerRemoteTipFastForward` still fetches on its own path
  (`delivery.ps1:804`). Out of L-R1 scope (chain walk, not the whole guard).
- The `-NoFetch` self-test does not count `git fetch` calls; it checks the
  helper still returns true without fetching. Enough for this Low.
- Catch-up of `origin/main` at `763e8fa6` brings #1092 `queue-monitor.ps1`.
  That is main, not this PR's delivery-guard work.

---

## Residuals (unchanged; do not expand this PR)

From `docs/agent-changes/g3-3-runner-reliability-followup.md`:

1. Interactive sessions can still `git pull origin main` / `git checkout -b`
   via `.claude/settings.json`. Role launches deny them (now including the
   exact pull command).
2. Fixture freeze at reviewer-start (ranked-fix 4), not only at delivery.
3. Leftover efficiency backlog.

---

## CI

This note is against tree `763e8fa6`. Do not merge on a red required check.
Round 1 was green on `a574e40f`.
