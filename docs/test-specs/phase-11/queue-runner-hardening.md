# Phase 11 — Queue runner hardening (`11-queue-runner-hardening`)

Tooling task. Branch `feat/queue-runner-hardening`, lane 1. No ODBC entrypoint,
no SQL Server capture, no scenario or baseline change.

## Reference

None — tooling task. The task record, the existing repository scripts/docs, and
the findings G7-3, G7-5, G7-12, G7-13, G7-16, G7-17, G7-22 in
`docs/audits/workflow/agreed-findings.md` are the authority.

## Contract

### 1. `scripts/check-fixture-freeze.ps1` and the fixture-freeze guard

New offline script. Parameters:

```powershell
param(
    [string]$FixtureCommit = '',
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [string]$PrBase = '',
    [switch]$SelfTest
)
```

`$ErrorActionPreference = 'Stop'`. `-FixtureCommit` and `-PrBase` are mutually
exclusive; exactly one is required unless `-SelfTest` is set. Both missing or
both set → usage error, exit 2, message
`fixture freeze: pass exactly one of -FixtureCommit or -PrBase`.

**Fixture-commit mode (`-FixtureCommit <sha>`).**

- Resolve with `git -C $RepoRoot rev-parse --verify --quiet "$FixtureCommit^{commit}"`.
  Empty or non-zero exit → fail closed: print
  `fixture freeze: cannot resolve fixture commit '<value>'` and exit 1.
- Require ancestry: `git -C $RepoRoot merge-base --is-ancestor <resolved> HEAD`.
  Non-zero → fail closed: print
  `fixture freeze: fixture commit <resolved> is not an ancestor of HEAD` and
  exit 1.
- **No merge-base fallback.** An empty `-FixtureCommit` is a fail-closed error
  (`fixture freeze: fixture commit SHA is required (no merge-base fallback)`),
  never a merge-base computation. The script never calls `git merge-base` in
  this mode except the ancestry check above.
- Changed paths: `git -C $RepoRoot diff --name-only --no-renames <resolved>..HEAD`.
  Normalize `\` to `/`. A path is frozen when it starts with one of:
  `test-data/expected/`, `docs/test-specs/`, `tools/sqlserver-baseline/Scenarios/`.
- **Trailer exemption.** For each frozen path, list the commits in
  `<resolved>..HEAD` that touched it:
  `git -C $RepoRoot log --format=%H <resolved>..HEAD -- <path>`.
  A commit carries the trailer when its full message
  (`git -C $RepoRoot log -1 --format=%B <commit>`) contains a line matching
  `(?m)^Fixture-Revision:[ \t]*\S`. The path is exempt only when **every**
  commit in that list carries the trailer. A trailer on a different commit does
  not exempt the path.
- **Upstream exclusion.** Resolve `origin/main` with
  `git -C $RepoRoot rev-parse --verify --quiet origin/main^{commit}`. When it
  resolves, commits reachable from it are upstream, not the task's fixture
  revisions: the log adds `--not <origin/main>` so a merge of `origin/main`
  does not pull upstream frozen-path commits into the range. A merge commit
  still listed for the path (the merge itself touched it) is exempt when it has
  at least one parent reachable from `origin/main` whose tree entry for the
  path (`git ls-tree <parent> -- <path>`) equals the merge's entry — the merge
  took the upstream version unchanged. A merge resolution whose entry differs
  from every upstream parent is the task's own change and still needs the
  trailer. When `origin/main` does not resolve, nothing is excluded and an
  empty commit list is not exempt (fail closed).
- Violation output, one line per offending path, sorted ordinal:
  `fixture freeze: <path> changed after fixture commit <short-sha> without a Fixture-Revision trailer`
  where `<short-sha>` is the first 12 characters of the resolved fixture SHA.
  Exit 1.
- Pass output: `fixture freeze passed (<n> files checked)` where `<n>` is the
  number of changed paths in the diff. Exit 0.

**CI/PR mode (`-PrBase <ref>`).**

- Resolve the base with `git -C $RepoRoot rev-parse --verify --quiet "$PrBase^{commit}"`.
  Empty or non-zero → fail closed: print
  `fixture freeze: cannot resolve PR base '<ref>'` and exit 1.
- Changed paths are the PR diff:
  `git -C $RepoRoot diff --name-only --no-renames <base>...HEAD` (three-dot,
  merge-base diff). If the merge-base cannot be computed → fail closed, exit 1.
- **CI rule.** Let `expectedJson` be the changed paths matching
  `^test-data/expected/.*\.json$`. If `expectedJson` is empty → pass, exit 0.
  Otherwise the PR must also satisfy at least one of:
  1. a changed path matches `^tools/sqlserver-baseline/Scenarios/`; or
  2. the diff of changed `test-data/expected/*.csv` files contains an added or
     removed line whose content (after the leading `+`/`-`) matches
     `^# query:`. Compute with
     `git -C $RepoRoot diff --no-color -U0 <base>...HEAD -- 'test-data/expected/*.csv'`
     and match lines `^[+-]# query:` (excluding `+++`/`---`).
  If neither holds → violation:
  `fixture freeze: test-data/expected/*.json changed without a scenario change under tools/sqlserver-baseline/Scenarios/ or a '# query:' line`
  exit 1. A `# name:` change alone does not satisfy the rule.
- Pass output: `fixture freeze passed (<n> files checked)`; exit 0.

**Recording the fixture commit.**

- `scripts/queue-control.ps1 -Checkpoint` gains an optional
  `[string]$RepoRoot = (Split-Path -Parent $PSScriptRoot)` parameter (default
  unchanged) so self-tests can point at a temp repo.
- When `-Event` is `fixture-committed` or `fixture_committed`, the checkpoint
  captures `git -C $RepoRoot rev-parse HEAD` (trimmed) and stores it on the
  progress entry as the field `commit`. If `git rev-parse HEAD` fails, the
  checkpoint throws and writes nothing (fail closed).
- `Set-TaskCheckpoint` gains an optional `[hashtable]$Extra` parameter passed to
  `Add-TaskProgressEvent`; `queue-control.ps1` builds `$Extra` for the
  `fixture-committed`/`fixture_committed` and `reviewer-start` events (section
  2). Existing callers pass no `-Extra` and are unchanged.
- The runner reads the **last** progress entry whose `event` is
  `fixture-committed` or `fixture_committed` and takes its `commit` field. If
  the entry is absent or `commit` is empty → fail closed (block).

**Runner call sites and failure behavior.**

- New helper `Test-FixtureFreezeForTask($Task, [string]$RepoRoot = $script:RepoRoot)`
  in `scripts/queue-runner.ps1`:
  - finds the last `fixture-committed`/`fixture_committed` entry; absent or
    empty `commit` → returns
    `[pscustomobject]@{ Ok = $false; Reason = 'no recorded fixture commit (fixture-committed event has no commit)' }`;
  - runs `& (Join-Path $PSScriptRoot 'check-fixture-freeze.ps1') -FixtureCommit <commit> -RepoRoot $RepoRoot`
    and captures output and `$LASTEXITCODE`;
  - exit 0 → `Ok = $true`; non-zero → `Ok = $false` with `Reason` set to the
    first non-empty output line (or `check-fixture-freeze.ps1 exited <code>`).
    That first line already starts with `fixture freeze: `, so `Reason` carries
    that prefix. The no-recorded-commit `Reason` above is unprefixed.
- The runner calls `Test-FixtureFreezeForTask` before accepting `reviewed` in
  both paths:
  1. the post-architect path in `Invoke-QueueRunnerMain`, in the branch where
     `$after.stage` is `reviewed` or `pr_open` and `$after.status -ne 'done'`,
     before `Invoke-Delivery`;
  2. the resumed delivery-stage path at the top of the loop (`$deliveryStage`
     true), before `Invoke-Delivery`.
  `Invoke-Delivery` also calls it first as a guard.
- On failure the runner blocks the task: under the queue lock set
  `status = 'blocked'`, `last_error = <message>`, clear `claimed_at` and
  `claimed_by_pid`, append a progress event `fixture-freeze-blocked` with detail
  `<message>`, save the queue, and do not push, open a PR, or merge. The
  delivery result is `[pscustomobject]@{ Ok = $false; Message = <message> }`.
  `<message>` is `Reason` unchanged when it already starts with
  `fixture freeze:`, otherwise `'fixture freeze: ' + Reason`. Thus every case
  carries exactly one `fixture freeze: ` prefix, never
  `fixture freeze: fixture freeze:`.
- A task with no recorded fixture commit is blocked with
  `last_error = 'fixture freeze: no recorded fixture commit (fixture-committed event has no commit)'`.

**`-SelfTest`.** Hermetic temp git repo (`git init -q`, `user.name`/`user.email`
set, commits with `git commit -q`). Cover at least:

- clean: fixture commit, then a commit touching `sdk/x.rs` → exit 0;
- freeze violation: commit touching `test-data/expected/function-baselines.json`
  after the fixture without a trailer → exit 1, output names the path;
- trailer exemption: the same commit with a `Fixture-Revision: recapture after
  spec fix` trailer → exit 0;
- trailer on a different commit only → exit 1;
- `docs/test-specs/phase-1/x.md` changed without a trailer → exit 1;
- `tools/sqlserver-baseline/Scenarios/Foo.cs` changed without a trailer → exit 1;
- empty `-FixtureCommit` → exit 1, message mentions no merge-base fallback;
- unresolvable `-FixtureCommit` → exit 1;
- fixture commit not an ancestor of HEAD (on another branch) → exit 1;
- upstream merge: `origin/main` advances with a frozen-path change, the task
  branch merges it → exit 0;
- upstream merge plus the task's own untrailed frozen-path change → exit 1,
  output names only the task's path;
- upstream merge plus the task's own frozen-path change carrying the trailer →
  exit 0;
- upstream merge with a conflict resolution on a frozen path (merge entry
  differs from the upstream parent) without a trailer → exit 1; with the
  trailer on the task's commit → exit 0;
- upstream merge with no `origin/main` ref → exit 1 (fail closed);
- fixture commit equals HEAD → exit 0;
- CI mode: PR changes `test-data/expected/function-baselines.json` only → exit 1;
- CI mode: changes `test-data/expected/function-baselines.json` plus
  `tools/sqlserver-baseline/Scenarios/Foo.cs` → exit 0;
- CI mode: changes `test-data/expected/function-baselines.json` plus a
  `test-data/expected/query.csv` diff adding `# query: SELECT 1` → exit 0;
- CI mode: changes `test-data/expected/function-baselines.json` plus a CSV row
  change with no `# query:` line → exit 1;
- CI mode: changes `test-data/expected/query.csv` only (no JSON) → exit 0;
- CI mode: unresolvable `-PrBase` → exit 1;
- both `-FixtureCommit` and `-PrBase` → exit 2;
- neither → exit 2.

Print `PASS <case>` / `FAIL <case>`; exit 0/1. No network, no build.

### 2. Reviewer tree check

**Checkpoint capture.** `scripts/queue-control.ps1 -Checkpoint` at
`-Event reviewer-start` captures, from `-RepoRoot`:

- `tip` = `git -C $RepoRoot rev-parse HEAD` (trimmed);
- `status` = `git -C $RepoRoot status --porcelain` output joined with `\n`,
  `\r\n` normalized to `\n`, trailing newline removed (empty string when
  clean).

Both are stored on the progress entry as fields `tip` and `status`. If either
git command fails, the checkpoint throws and writes nothing (fail closed).

**Runner verification.** New helper
`Test-ReviewerTreeUnchanged($Task, [string]$RepoRoot = $script:RepoRoot)`:

- Find the last progress entry with `event = 'reviewer-start'`. If none →
  `[pscustomobject]@{ Ok = $true; Skipped = $true; Reason = 'no reviewer-start' }`
  (triage repair briefs and tasks that never spawned a reviewer are not
  checked).
- If the entry lacks `tip` or `status` → fail closed:
  `Ok = $false`, `Reason = 'reviewer-start has no recorded tip/status'`.
- Read current `git -C $RepoRoot rev-parse HEAD` and
  `git -C $RepoRoot status --porcelain` (same normalization). If the tip
  differs → `Ok = $false`, `Reason = 'tip <recorded> -> <current>'`. If the
  status differs → `Ok = $false`, `Reason = 'working tree changed during review'`.
  Otherwise `Ok = $true`.
- The runner calls it in the same two places as `Test-FixtureFreezeForTask`
  (post-architect before accepting `reviewed`/`pr_open`, and the resumed
  delivery-stage path) and inside `Invoke-Delivery` before any push/PR/merge.
- On violation the runner **blocks** (does not re-run): under the queue lock
  set `status = 'blocked'`,
  `last_error = 'reviewer tree changed during review: <Reason>'`, clear
  `claimed_at` and `claimed_by_pid`, append a progress event
  `reviewer-tree-violation` with detail `reviewer tree changed during review: <Reason>`,
  save the queue, and do not deliver.
- A review fix after `reviewer-start` changes the tip; the architect must
  checkpoint a new `reviewer-start` before the re-review. The last
  `reviewer-start` is the snapshot compared. If the architect fixes after the
  last `reviewer-start` and does not re-review, the check blocks.
- When the task resumes at `reviewed` or `pr_open`, the check runs again
  against the recorded `reviewer-start` snapshot; a tree changed since review
  blocks.
- `git status --porcelain` includes untracked files; the reviewer must use
  `$env:TEMP` for scratch files or clean them up.

**Self-tests.**

- `scripts/queue-runner.ps1 -SelfTestFixtureFreeze` (new switch) covers the pure
  helpers and runner behavior:
  - `Test-ReviewerTreeUnchanged`: no `reviewer-start` → skipped/ok; matching
    tip and status → ok; tip changed → violation; status changed (dirty file) →
    violation; `reviewer-start` missing `tip` or `status` → violation; multiple
    `reviewer-start` events → last one wins.
  - `Test-FixtureFreezeForTask`: recorded commit present and check exit 0 → ok;
    absent commit → fail closed; check exit 1 → not ok with the first output
    line as reason.
  - Runner behavior in a temp queue: task at `reviewed` with a changed tree →
    blocked, `last_error` starts `reviewer tree changed during review:`,
    progress event `reviewer-tree-violation`, no delivery; task at `reviewed`
    with an unchanged tree → proceeds; task at `pr_open` resumed with a changed
    tree → blocked; task with no `reviewer-start` → proceeds; task with a
    fixture-freeze violation → blocked with `last_error` starting
    `fixture freeze:` and progress event `fixture-freeze-blocked`; the
    `last_error`, the `fixture-freeze-blocked` detail, and the delivery
    `Message` each carry exactly one `fixture freeze: ` prefix (never
    `fixture freeze: fixture freeze:`), including a bare no-recorded-commit
    reason receiving exactly one prefix.
- `scripts/queue-control.ps1 -SelfTest` adds:
  - `fixture-committed` checkpoint records `commit` = HEAD;
  - `fixture_committed` (underscore) also records `commit`;
  - `reviewer-start` checkpoint records `tip` = HEAD and `status` (clean and
    dirty cases);
  - a checkpoint in a non-git directory throws and writes nothing;
  - existing checkpoint cases stay green.

### 3. `scripts_selftest` CI job and PSScriptAnalyzer

**`changes` job.** Add output `scripts: ${{ steps.classify.outputs.scripts }}`.
In `Classify changed paths`, compute `scripts=false`; set `scripts=true` when
any changed path matches `scripts/*` (or `scripts/**`). Computation:

- PR: diff `PR_BASE..HEAD_SHA`; any path starting `scripts/`.
- push: diff `PUSH_BEFORE..HEAD_SHA`; any path starting `scripts/`. An all-zero
  `PUSH_BEFORE` (new branch) → `scripts=true` (fail safe).
- schedule: no diff base → `scripts=true` (the weekly sweep runs the script
  self-tests and analyzer too).
- Emit `echo "scripts=$scripts" >> "$GITHUB_OUTPUT"`.

**Job.** Add to `.github/workflows/ci.yml`:

```yaml
  scripts_selftest:
    name: Script self-tests
    needs: changes
    if: ${{ !cancelled() && needs.changes.outputs.scripts == 'true' }}
    runs-on: windows-latest
    timeout-minutes: 20
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7
      - name: Install PSScriptAnalyzer
        shell: pwsh
        run: |
          if (-not (Get-Module -ListAvailable -Name PSScriptAnalyzer)) {
            Install-Module PSScriptAnalyzer -Scope CurrentUser -Force -AllowClobber
          }
      - name: Run script self-tests
        shell: pwsh
        run: |
          $ErrorActionPreference = 'Stop'
          $tokens = $null; $errors = $null
          $ast = [System.Management.Automation.Language.Parser]::ParseFile(
            (Join-Path $PWD 'scripts\queue-runner.ps1'), [ref]$tokens, [ref]$errors)
          $switches = @($ast.ParamBlock.Parameters |
            Where-Object { $_.Name.VariablePath.UserPath -match '^SelfTest' } |
            ForEach-Object { '-' + $_.Name.VariablePath.UserPath })
          foreach ($required in @('-SelfTestCheckWait', '-SelfTestRebalance',
              '-SelfTestLaneWorktree', '-SelfTestRepair', '-SelfTestTooling',
              '-SelfTestTriage', '-SelfTestGracefulStop', '-SelfTestProcessReap',
              '-SelfTestFixtureFreeze')) {
            if ($switches -notcontains $required) { throw "missing $required" }
          }
          foreach ($switch in $switches) {
            $params = @{ $switch.TrimStart('-') = $true }
            & .\scripts\queue-runner.ps1 @params
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
          }
          foreach ($command in @(
              @('.\scripts\test.ps1', 'SelfTestJobTimeout'),
              @('.\scripts\queue-proposer.ps1', 'SelfTest'),
              @('.\scripts\queue-control.ps1', 'SelfTest'),
              @('.\scripts\check-fixture-freeze.ps1', 'SelfTest'),
              @('.\scripts\pr-state.ps1', 'SelfTest'))) {
            $params = @{ $command[1] = $true }
            & $command[0] @params
            if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
          }
      - name: PSScriptAnalyzer
        shell: pwsh
        run: |
          $findings = @(Invoke-ScriptAnalyzer -Path scripts -Recurse `
            -Severity Error,Warning -Settings scripts/PSScriptAnalyzerSettings.psd1)
          if ($findings.Count -gt 0) {
            $findings | Format-Table -AutoSize | Out-String | Write-Host
            exit 1
          }
```

The discovery parses the `queue-runner.ps1` param block and runs every
`-SelfTest*` switch; the required list guards against a renamed or dropped
switch. The explicit extra commands cover `test.ps1`, `queue-proposer.ps1`,
`queue-control.ps1`, `check-fixture-freeze.ps1`, and `pr-state.ps1`.
PowerShell does not bind a string variable whose value starts with `-` as a
named switch (it becomes a positional argument), so the job uses hashtable
splatting (`@{ <name> = $true }` with `@params`).

**`scripts/PSScriptAnalyzerSettings.psd1`.** New file:

```powershell
@{
    Severity = @('Error', 'Warning')
    ExcludeRules = @(
        # <RuleName>: <reason this repository's scripts legitimately trigger it>
    )
}
```

The coder runs
`Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity Error,Warning` against
the current tree, records the baseline findings, and for each rule either fixes
the finding or adds the rule to `ExcludeRules` with a comment naming the reason.
Prefer reasoned exclusions over rewriting the runner. Acceptance criterion:
`Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity Error,Warning -Settings scripts/PSScriptAnalyzerSettings.psd1`
returns no findings. Do not exclude a rule that hides a real defect; fix it or
record the reason in the settings file.

**Operator step.** `scripts_selftest` becomes a required check after its first
green run. Record in the PR body:

```text
Operator step: add "Script self-tests" (scripts_selftest) to the required status checks on main after its first green run.
```

### 4. `scripts/pr-state.ps1`

New offline/read-only script. Parameters:

```powershell
param(
    [int]$PrNumber = 0,
    [int]$BudgetSeconds = 300,
    [int]$IntervalSeconds = 15,
    [string]$GhPath = 'gh',
    [switch]$SelfTest
)
```

`$ErrorActionPreference = 'Stop'`. `-PrNumber` must be a positive integer;
`-BudgetSeconds` and `-IntervalSeconds` must be positive; otherwise usage error,
exit 2, message on stderr. `-GhPath` is the `gh` executable (default `gh`; the
self-test points it at a fixture script).

**Behavior.**

- Loop until a terminal state or the budget expires:
  1. Run `& $GhPath pr checks $PrNumber --watch --interval $IntervalSeconds` as
     a child process with a deadline of the remaining budget. If it exits, or
     the deadline expires (kill the child), continue.
  2. Run `& $GhPath pr view $PrNumber --json state,mergeable,mergeStateStatus,statusCheckRollup,url`.
     Non-zero exit or unparseable JSON → print an error to stderr, exit 1, no
     JSON on stdout.
  3. Compute the state (below). If terminal (`green`, `failed`, `conflict`,
     `closed`, `merged`), print the JSON and exit 0.
  4. If `pending` and budget remains, sleep `IntervalSeconds` and repeat.
  5. If `pending` and the budget is exhausted, print the JSON and exit 3.
- The `gh pr checks --watch` exit code is not the verdict; the `gh pr view`
  rollup decides.

**State computation.** Precedence: `merged` > `closed` > `conflict` > `failed`
> `pending` > `green`.

- `merged`: `state == "MERGED"`.
- `closed`: `state == "CLOSED"` (and not merged).
- `conflict`: `mergeable == "CONFLICTING"` or `mergeStateStatus == "DIRTY"`.
- `failed`: any check in `statusCheckRollup` is completed with a conclusion
  other than `SUCCESS`, `SKIPPED`, `NEUTRAL` (`FAILURE`, `TIMED_OUT`,
  `CANCELLED`, `ACTION_REQUIRED`, `STARTUP_FAILURE`, `STALE`), or a
  StatusContext with `state` in `ERROR`/`FAILURE`. `failing` lists the names.
- `pending`: any check is `IN_PROGRESS`, `QUEUED`, `PENDING`, `EXPECTED`, or a
  StatusContext `PENDING`. `pending` lists the names.
- `green`: every check is completed with `SUCCESS`, `SKIPPED`, or `NEUTRAL`
  (and no failing/pending).
- `mergeable`: `MERGEABLE`, `CONFLICTING`, or `UNKNOWN` from `gh pr view`;
  default `UNKNOWN` when absent.
- `failing` and `pending`: arrays of check names, sorted ordinal, unique.
- `url`: the `url` field from `gh pr view`.

**Output.** One line of compact JSON to stdout, no prose, no code fence, keys
in this order:

```json
{"state":"green|pending|failed|conflict|closed|merged","mergeable":"MERGEABLE|CONFLICTING|UNKNOWN","failing":["check name"],"pending":["check name"],"url":"<url>"}
```

**Exit codes.** 0 = terminal state printed; 3 = budget expired with `pending`
printed; 1 = `gh` failed or output unparseable (no JSON); 2 = usage error.

**`-SelfTest`.** Hermetic with fixture `gh` output (a temp script or fixture
JSON passed to the pure parser). Cover at least:

- green: all checks SUCCESS/SKIPPED/NEUTRAL → `state` green, `mergeable`
  MERGEABLE, `failing` [], `pending` [], `url`;
- pending: one IN_PROGRESS → `state` pending, `pending` [name];
- failed: one FAILURE → `state` failed, `failing` [name];
- conflict: `mergeable` CONFLICTING → `state` conflict;
- closed: `state` CLOSED → `state` closed;
- merged: `state` MERGED → `state` merged;
- mixed failed + pending → `failed` wins, both lists populated;
- StatusContext ERROR → failed; StatusContext PENDING → pending;
- UNKNOWN mergeable with green checks → green, `mergeable` UNKNOWN;
- budget expiry with pending → exit 3, JSON `state` pending;
- `gh` failure → exit 1, no JSON;
- invalid PR number / budget / interval → exit 2;
- watch exit non-zero but rollup green → green;
- exact key order and compact JSON.

Print `PASS <case>` / `FAIL <case>`; exit 0/1. No network, no build.

**Docs.** `docs/developer/queue-lanes.md` (PR follow-up / CI check wait) documents
`scripts/pr-state.ps1`, its JSON schema, exit codes, and that `task-pr-watcher`
uses it (or the architect runs it and passes the JSON). `docs/developer/ai-assisted-development.md`
§10.2 adds `.\scripts\pr-state.ps1 -SelfTest`; §10.3 adds a PR-state row;
§4.1 notes `task-pr-watcher` may run `scripts/pr-state.ps1` read-only.

### 5. Operator-applied drafts under `docs/archive/agent-changes/`

Drafts are applyable proposals in the style of
`docs/archive/agent-changes/reviewer-duplicate-gate.md` and
`docs/archive/agent-changes/odbc-test-author-timeout-rule.md`: target files, status
open (operator-applied), contract, before/after or full proposed content, apply
steps, verification. Do not edit `.claude/**`.

**`docs/archive/agent-changes/settings-guardrails.md`** (new). Targets:
`.claude/settings.json`, new `.claude/hooks/*.mjs`, `.claude/agents/*.md`
frontmatter. Contract: G7-12, G7-13, G7-17. Content:

1. `PostToolUse` hook matcher `Edit|Write|MultiEdit` running
   `rustfmt --edition 2024 <file>` on edited `.rs` files (skip non-`.rs` and
   missing files; report rustfmt failures without blocking the edit). Full hook
   script and settings entry.
2. `Stop` hook running `cargo check -q -p <crate>` for changed crates (derive
   changed crates from `git diff --name-only`; skip when no Rust files changed;
   bounded timeout; exit 2 with the compiler output on failure so the agent
   fixes it). Full hook script and settings entry.
3. `maxTurns` on every agent frontmatter. Proposed values: `task-architect` 80,
   `task-coder` 60, `task-tester` 40, `task-reviewer` 40, `task-triage` 30,
   `task-pr-watcher` 20, `adr-griller` 20, `queue-planner` 20, cartographers
   20, evaluators 30. Table of before/after frontmatter.
4. Primary-checkout shell-write guard that fails closed: new `PreToolUse` hook
   on `Bash|PowerShell` (`block-primary-checkout-shell-writes.mjs`) blocking
   write patterns in the primary checkout: `cargo fmt` without `--check`;
   `Set-Content|Out-File|Add-Content|New-Item|Remove-Item|Move-Item|Copy-Item`;
   `git (checkout|restore|stash|commit|add|switch)`; `>` redirection; and
   `git push` targeting `main` (`git push origin main`,
   `git push origin HEAD:main`, `git push --force ... main`). Both hooks fail
   closed (exit 2) on bad input, missing git, or no repo; change
   `block-primary-checkout-edits.mjs` exits 0 → exit 2 with a message. Add a
   `SessionStart` hook checking `node` and `git` (exit 2 if missing). Full
   proposed hook scripts and settings JSON.
5. Narrowed permission deny/allow rules: deny `git push:*`, `git -C:*`,
   `git branch -D:*`, `git worktree remove --force:*`, `gh pr merge:*`,
   `gh api:*`, `Remove-Item -Recurse:*`; narrow `cargo run:*` to the harness
   and perf forms (`PowerShell(cargo run -p flex-odbc-test-harness:*)`,
   `PowerShell(cargo run --bin flex-odbc-test-harness:*)`,
   `PowerShell(cargo run -p flex-odbc-perf:*)`,
   `PowerShell(cargo run --release -p flex-odbc-perf:*)`); narrow `mvn:*` to
   `PowerShell(mvn -B -f samples/java-sample/pom.xml:*)`; narrow `dotnet run:*`
   to `PowerShell(dotnet run --project tools\\sqlserver-baseline:*)`. Before/after
   JSON.
6. Hook catches `git push` to `main` (part of the shell-write guard above).

Apply steps: edit `.claude/settings.json`, add the hook files, update agent
frontmatter; verify with `node --check` and sample payloads; restart sessions.

**`docs/archive/agent-changes/reviewer-readonly-hooks.md`** (new). Targets:
`.claude/settings.json`, new `.claude/hooks/block-reviewer-writes.mjs`,
`.claude/agents/task-reviewer.md`, `.claude/agents/task-pr-watcher.md`.
Contract: G7-22; `.claude/agents/task-reviewer.md:4`,
`.claude/agents/task-pr-watcher.md:4`, `docs/developer/ai-assisted-development.md` §4.1.
Content:

- A `PreToolUse` hook keyed on agent type (`payload.agent_type` or
  `payload.agent_name`): when the agent is `task-reviewer`, deny
  `git (add|commit|checkout|restore|stash)`, file-writing cmdlets
  (`Set-Content`, `Out-File`, `Add-Content`, `New-Item`, `Remove-Item`,
  `Move-Item`, `Copy-Item`, `Rename-Item`, `Clear-Content`, `Tee-Object`, `>`
  redirection), `Edit`/`Write`/`MultiEdit`/`NotebookEdit`, `git push`,
  `gh pr merge`, `gh pr create`, `gh pr comment`, `gh pr ready`; exit 2 with a
  message. Unknown agent types are allowed.
- Remove the shell from `task-pr-watcher`: change `tools:` from
  `Bash, PowerShell, Read, Grep` to `Read, Grep`; the architect runs
  `scripts/pr-state.ps1` (read-only) and passes the JSON to the watcher.
  Alternative if the operator prefers to keep the shell: a hook allowing only
  `gh pr view`, `gh pr checks`, and `gh pr diff`. Provide before/after
  frontmatter and body.
- Apply steps and verification.

**`docs/archive/agent-changes/odbc-test-author-timeout-rule.md`** — already present.
Verify it matches the requirement: it adds "A fix that only raises a timeout
must name the race it closes; otherwise fix the race." to
`.claude/skills/odbc-test-author/SKILL.md:103-107`. It matches G7-16; **unchanged**,
no revision needed.

### 6. Documentation updates

**`docs/developer/queue-lanes.md`.**

- Add a "Fixture freeze and reviewer tree check" section: the
  `scripts/check-fixture-freeze.ps1` modes, the `Fixture-Revision:` trailer,
  the recorded `fixture-committed` `commit` field, the `reviewer-start`
  `tip`/`status` fields, the runner's block behavior and progress events
  (`fixture-freeze-blocked`, `reviewer-tree-violation`), and the CI rule.
- Add `scripts/pr-state.ps1` under "CI check wait" / "PR follow-up": parameters,
  JSON schema, exit codes, and the `task-pr-watcher` relationship.
- Add a "Script self-tests" subsection under "Commands": the `scripts_selftest`
  CI job, `scripts/PSScriptAnalyzerSettings.psd1`, the new
  `-SelfTestFixtureFreeze` switch, and the required-check operator step.
- Add the `commit`, `tip`, and `status` checkpoint fields to the queue-control
  checkpoint docs.

**`docs/developer/ai-assisted-development.md`.**

- §10.2 commands: add `.\scripts\queue-runner.ps1 -SelfTestFixtureFreeze`,
  `.\scripts\check-fixture-freeze.ps1 -SelfTest`,
  `.\scripts\pr-state.ps1 -SelfTest`, `.\scripts\queue-proposer.ps1 -SelfTest`,
  and `.\scripts\test.ps1 -SelfTestJobTimeout`.
- §10.3 source-of-truth map: add rows for fixture freeze
  (`scripts/check-fixture-freeze.ps1`, `-SelfTest`, `docs/developer/queue-lanes.md`),
  reviewer tree check (`Test-ReviewerTreeUnchanged`, `-SelfTestFixtureFreeze`,
  `docs/developer/queue-lanes.md`), PR state (`scripts/pr-state.ps1`, `-SelfTest`,
  `docs/developer/queue-lanes.md`), and script self-tests/analyzer (`scripts_selftest`,
  `scripts/PSScriptAnalyzerSettings.psd1`, `docs/developer/queue-lanes.md`).
- §10.4 change checklist: add "A new script has a `-SelfTest` and is covered by
  `scripts_selftest`; PSScriptAnalyzer is clean."
- §4.1 boundary table: `task-pr-watcher` may run `scripts/pr-state.ps1`
  (read-only) or has no shell; `task-reviewer` is read-only via the hook.
- §8 safety rails: mention the fixture freeze and reviewer tree check.

Do not require edits to `docs/developer/queue-progress.md`, `scripts/gate.ps1`, or other
files outside the task's touches.

## Self-test additions

- `scripts/queue-runner.ps1`: new `-SelfTestFixtureFreeze` switch and
  `Invoke-FixtureFreezeSelfTests` (section 2 cases).
- `scripts/queue-control.ps1 -SelfTest`: checkpoint `commit`, `tip`, `status`
  cases (section 2).
- `scripts/check-fixture-freeze.ps1 -SelfTest`: section 1 cases.
- `scripts/pr-state.ps1 -SelfTest`: section 4 cases.
- `scripts/queue-proposer.ps1 -SelfTest` and
  `scripts/test.ps1 -SelfTestJobTimeout`: existing, run by `scripts_selftest`.

## Verification

Run from the repository root in PowerShell 7:

```powershell
.\scripts\check-fixture-freeze.ps1 -SelfTest
.\scripts\pr-state.ps1 -SelfTest
.\scripts\queue-runner.ps1 -SelfTestFixtureFreeze
.\scripts\queue-runner.ps1 -SelfTestCheckWait
.\scripts\queue-runner.ps1 -SelfTestRebalance
.\scripts\queue-runner.ps1 -SelfTestLaneWorktree
.\scripts\queue-runner.ps1 -SelfTestRepair
.\scripts\queue-runner.ps1 -SelfTestTooling
.\scripts\queue-runner.ps1 -SelfTestTriage
.\scripts\queue-runner.ps1 -SelfTestGracefulStop
.\scripts\queue-runner.ps1 -SelfTestProcessReap
.\scripts\test.ps1 -SelfTestJobTimeout
.\scripts\queue-proposer.ps1 -SelfTest
.\scripts\queue-control.ps1 -SelfTest
Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity Error,Warning -Settings scripts/PSScriptAnalyzerSettings.psd1
.\scripts\gate.ps1 -Base origin/main
```

The reviewer also checks: `check-fixture-freeze.ps1` never falls back to the
merge-base in `-FixtureCommit` mode and fails closed on a missing/unresolvable/
non-ancestor SHA; the trailer exemption requires the trailer on every offending
commit; the CI rule requires a scenario change or a `# query:` line; the runner
blocks on a fixture-freeze or reviewer-tree violation in both the post-architect
and resumed delivery-stage paths; `queue-control.ps1 -Checkpoint` records
`commit` at `fixture-committed`/`fixture_committed` and `tip`/`status` at
`reviewer-start`; `scripts_selftest` runs every `-SelfTest*` switch and the
analyzer; `pr-state.ps1` prints the exact watcher JSON and exit codes; the three
drafts are applyable and `.claude/**` is untouched.

## Conflicts / pending

- `docs/archive/agent-changes/odbc-test-author-timeout-rule.md` already exists and
  matches G7-16; unchanged.
- `docs/developer/queue-progress.md` is outside the task's touches. The new progress
  events (`fixture-freeze-blocked`, `reviewer-tree-violation`) and checkpoint
  fields (`commit`, `tip`, `status`) are documented in `docs/developer/queue-lanes.md` and
  this spec; a follow-up can add them to `docs/developer/queue-progress.md` if the
  architect expands touches.
- `scripts/gate.ps1` is outside the task's touches. The new self-tests run in
  the CI `scripts_selftest` job; the local gate does not run them unless the
  architect expands touches.
- PSScriptAnalyzer is not installed by default on `windows-latest`; the job
  installs it with `Install-Module -Scope CurrentUser -Force`. The exact
  `ExcludeRules` list depends on the analyzer baseline; the coder must run the
  analyzer and add a reason comment per excluded rule. If the analyzer cannot be
  installed in the lane, the CI job is the authority and the PR records the
  baseline.
- `scripts_selftest` becomes a required check only after its first green run;
  the operator adds it to branch protection. Record the operator step in the PR
  body.
- Existing in-flight tasks lack the `fixture-committed` `commit` field and the
  `reviewer-start` `tip`/`status` fields; the runner fails closed and blocks
  them. The operator can re-checkpoint `fixture-committed`/`reviewer-start` or
  unblock after the fields are present.
- `queue-control.ps1 -Checkpoint` captures HEAD from `-RepoRoot` (default the
  worktree containing the script). The architect must run it from the task
  worktree so the captured HEAD is the task branch tip, not the primary
  checkout's HEAD.
- The reviewer tree check compares `git status --porcelain` exactly, including
  untracked files; the reviewer must use `$env:TEMP` for scratch files or clean
  them up.
- A rebase or amend after the recorded fixture commit makes the recorded SHA no
  longer an ancestor; the runner blocks. The architect must re-checkpoint
  `fixture-committed` after a rebase/amend.
- `Fixture-Revision:` is matched as a line `^Fixture-Revision:[ \t]*\S` anywhere
  in the commit message; a trailer on a different commit does not exempt the
  path.
- The CI rule's `# query:` line is an added or removed line in the diff of
  `test-data/expected/*.csv` matching `^[+-]# query:`; a `# name:` change alone
  does not satisfy it.
- `scripts_selftest` runs on schedule (`scripts=true` on schedule) so the weekly
  sweep also runs the script self-tests and analyzer. If the architect prefers
  not to run on schedule, set `scripts=false` on schedule and add
  `github.event_name != 'schedule'` to the job condition.
- `task-pr-watcher` shell removal is a draft; the alternative is a hook allowing
  only `gh pr view`/`checks`/`diff`. The operator chooses.
- `maxTurns` values are proposals; the operator may tune them.
- `PSScriptAnalyzerSettings.psd1` exclusions must not hide a real defect; fix
  the finding or record the reason in the settings file.
