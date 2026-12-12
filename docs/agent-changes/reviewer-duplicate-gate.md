# Reviewer duplicate gate and early-PR contract — applyable proposal

- Target: `.claude/agents/odbc-reviewer.md`, `.claude/agents/task-architect.md`
- Status: proposal only; not applied. The queue brief forbids writes under
  `.claude/`, so a main session applies it.
- Contract: `docs/roadmap.md` D3 (lines 295-301), "Delivery overlap and the
  review gate" (lines 739-746), and the reviewer brief (lines 840-845);
  `scripts/queue-runner.ps1` `Test-EarlyPrSubmit` / `Invoke-EarlyPrSubmit`
  (lines 2114-2201) and the delivery gate on `reviewed`/`pr_open` (line 4667).
  The runner and roadmap already carry the contract and need no change; only
  the two agent files lack it.
- Scope: replace one reviewer bullet and two architect stage bullets. Do not
  weaken the gate; the only run removed is the duplicate full gate over an
  already-green, unchanged tree.

## Apply step

Apply both edits in one main-session change.

1. `.claude/agents/odbc-reviewer.md`: replace the gate bullet (currently
   lines 25-29) with the text below.
2. `.claude/agents/task-architect.md`: replace the `fixture_committed` and
   `reviewed` bullets in the stage machine (currently lines 33-47) with the
   text below. The `implemented` bullet between them is unchanged.

The two proposals that touch `.claude/agents/odbc-reviewer.md` do not
conflict: `docs/agent-changes/reviewer-security-checklist.md` inserts a bullet
after the wire-neutrality bullet (line 23), while this edit replaces the gate
bullet at lines 25-29. Either order applies cleanly.

## 1. `.claude/agents/odbc-reviewer.md`

### Before (verbatim, lines 25-29)

```markdown
- Run `.\scripts\gate.ps1` once, not once per finding. It skips the Rust gate
  for a documentation-only diff and otherwise runs fmt, clippy, and
  `test.ps1 -Parallel`; pass `-Sequential` to confirm a parallel failure. Use
  PowerShell on Windows (see `CLAUDE.md`). Review the task worktree and branch
  the architect provides (roadmap D5).
```

### After (verbatim replacement)

```markdown
- Run `.\scripts\gate.ps1` once, not once per finding. It skips the Rust gate
  for a documentation-only diff and otherwise runs fmt, clippy, and
  `test.ps1 -Parallel`; pass `-Sequential` to confirm a parallel failure. Use
  PowerShell on Windows (see `CLAUDE.md`). Review the task worktree and branch
  the architect provides (roadmap D5). Skip the full gate only when the
  architect states the coder's green `gate-done` covered the exact tree at the
  reviewed commit and no later commit changed it; after any review fix commit,
  the full gate runs again before `reviewed`. A documentation-only diff has no
  coder gate to inherit, so run `gate.ps1` once yourself.
```

## 2. `.claude/agents/task-architect.md`

### Before (verbatim, lines 33-47)

```markdown
- `fixture_committed` — spawn `odbc-coder` with the roadmap's coder brief and
  the spec path. Wait. Review the report, confirm the fixture commit still
  precedes the implementation commit, and commit the implementation. Set
  `stage: implemented`. If the coder asks a capture/spec question, resume the
  tester through a new Agent call, relay the answer, and continue; never edit
  the baseline.
- `implemented` — spawn `odbc-reviewer` with the commit range. Wait. Triage
  findings: a one-line fallout fix you may apply yourself and must name in
  your report; anything substantive goes back to `odbc-coder` through a new
  Agent call, then the reviewer again if needed. Record deferrals in
  `docs/deferred.md`. Set `stage: reviewed`.
- `reviewed` — run the D3 gate once via `.\scripts\gate.ps1` if the reviewer
  has not, record the gate result in `notes`, set `stage: reviewed`, and stop.
  The runner performs the delivery: push, PR, CI, and squash merge. Do not
  push, open a PR, or merge.
```

### After (verbatim replacement)

```markdown
- `fixture_committed` — spawn `odbc-coder` with the roadmap's coder brief and
  the spec path. Wait. Review the report, confirm the fixture commit still
  precedes the implementation commit, and commit the implementation. Set
  `stage: implemented`; that checkpoint also makes the runner push the branch,
  open (or find) the PR, and append `pr-submitted`, leaving the stage unchanged.
  Never push, open a PR, or merge yourself. If the coder asks a capture/spec
  question, resume the tester through a new Agent call, relay the answer, and
  continue; never edit the baseline.
- `implemented` — spawn `odbc-reviewer` with the commit range. Wait. Triage
  findings: a one-line fallout fix you may apply yourself and must name in
  your report; anything substantive goes back to `odbc-coder` through a new
  Agent call, then the reviewer again if needed. Record deferrals in
  `docs/deferred.md`. Set `stage: reviewed`.
- `reviewed` — run the D3 gate once via `.\scripts\gate.ps1` if the reviewer
  has not, record the gate result in `notes`, set `stage: reviewed`, and stop.
  The reviewer need not repeat the full gate when the coder's green `gate-done`
  covered the exact reviewed tree and no later commit changed it; after any
  review fix commit, the full gate runs again before `reviewed`. A
  documentation-only diff has no coder gate to inherit, so the reviewer runs
  `gate.ps1` once (it skips the Rust gate). Record in `notes` which case
  applied. Merge is gated on this `reviewed` checkpoint plus green checks; the
  runner performs the delivery: push, PR, CI, and squash merge. Do not push,
  open a PR, or merge.
```

## Verification

- `.claude/agents/odbc-reviewer.md:25-29` is the gate bullet quoted above;
  `:23` is the wire-neutrality bullet the security-checklist proposal inserts
  after, so the two edits are disjoint.
- `.claude/agents/task-architect.md:33-47` holds the two stage bullets quoted
  above; `:39-43` is the unchanged `implemented` bullet.
- `docs/roadmap.md:295-301` (D3) already states: run the gate once per commit,
  the reviewer does not repeat a green gate over the same tree when review
  changes nothing, and any review fix gets a fresh full gate before `reviewed`.
- `docs/roadmap.md:739-746` already states the delivery overlap: the runner
  submits the PR when the architect checkpoints `implemented`, records
  `pr-submitted`, leaves the stage alone, and gates merge on `reviewed` plus
  green checks.
- `docs/roadmap.md:840-845` already gives the reviewer the skip condition
  ("Skip the full gate only when the architect says the coder's green gate
  covers this exact tree and you change nothing; after any fix you make, run
  the full gate yourself").
- `scripts/queue-runner.ps1:2117-2126` (`Test-EarlyPrSubmit`) accepts only a
  claimed task at `implemented` with a branch and no PR; `:2179-2187` appends
  `pr-submitted` and sets only the PR URL, never the stage; `:4667` runs
  delivery only at `reviewed` or `pr_open`.
- The gate is not weakened: a non-documentation diff still runs fmt, clippy,
  and `test.ps1` unless the architect confirms the exact reviewed tree was
  already green; any later commit re-runs it.
- `docs/deferred.md` entry 2026-12-10 "Reviewer and architect agent files still
  require a duplicate full gate" names this proposal and the main-session
  apply step.
