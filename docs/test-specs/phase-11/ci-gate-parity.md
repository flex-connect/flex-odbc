# Phase 11 — CI and gate parity (`11-ci-gate-parity`)

Tooling task. Branch `feat/ci-gate-parity`, lane 1. No ODBC entrypoint.

## Reference

None — tooling task, no ODBC reference. The contract below and the existing
repository scripts are the authority.

## Contract

### 1. CI unit-test coverage and workspace-member guard (`.github/workflows/ci.yml`)

The `test` job (lines 210-247) currently runs `flex-odbc --lib`,
`flex-odbc-proto`, and the `schema_compat` guard. It must also run the tests of
`flex-odbc-server`, `flex-odbc-setup`, and `flex-odbc-test-support` (118 tests:
server 80, setup 22, test-support 16), with `--test-threads=1`.

Accept any form:

- **A — three steps:** add
  `cargo test -p flex-odbc-server -- --test-threads=1`,
  `cargo test -p flex-odbc-setup -- --test-threads=1`, and
  `cargo test -p flex-odbc-test-support -- --test-threads=1`; keep the existing
  `flex-odbc --lib` and `flex-odbc-proto` steps.
- **B — workspace form:** replace the `flex-odbc --lib` and `flex-odbc-proto`
  steps with
  `cargo test --workspace --exclude flex-odbc-perf --exclude flex-odbc-abi-tests --exclude flex-odbc-test-harness --exclude client-simulator --exclude flex-odbc-rust-sample -- --test-threads=1`.
- **C — shared runner (current, CI028; CI032 adds `client-simulator`):**
  `.\scripts\run-test-binaries.ps1 -Package 'flex-odbc','flex-odbc-proto','flex-odbc-server','flex-odbc-setup','flex-odbc-test-support','flex-odbc-perf','client-simulator'`
  replaces the seven sequential package test steps; each test binary still runs
  with `--test-threads=1` in its own process.

In every form keep the `Proto schema compatibility guard` step with
`PROTO_COMPAT_BASE: origin/main`. CI033: it runs as one child of the combined
concurrent `pwsh` tail step, with `PROTO_COMPAT_BASE = 'origin/main'` set in
that child process.

Add a guard step to the `test` job, before the test steps (or with
`if: ${{ !cancelled() }}`), `shell: pwsh`, that:

- parses `Cargo.toml` `[workspace] members` and each member's `[package] name`;
- declares `$tested = @('flex-odbc', 'flex-odbc-proto', 'flex-odbc-server', 'flex-odbc-setup', 'flex-odbc-test-support', 'flex-odbc-perf', 'client-simulator')`
  and `$excluded = @('flex-odbc-abi-tests', 'flex-odbc-test-harness', 'flex-odbc-rust-sample')`
  (CI032 moves `client-simulator` into the tested list; `flex-odbc-perf` was
  already tested);
- exits 1 naming every workspace member in neither list;
- exits 1 naming any name in `$tested` or `$excluded` that is not a workspace
  member, and any name in both lists.

The excluded packages are covered elsewhere: `flex-odbc-abi-tests` in
`abi_test`, `flex-odbc-test-harness` in `conformance`, `flex-odbc-rust-sample`
in `samples_rust`.

### 2. `PROTO_COMPAT_BASE` in the gate and parallel jobs

- `scripts/gate.ps1`: set `$env:PROTO_COMPAT_BASE = $mergeBase` after
  `$mergeBase = Get-MergeBase ...` (line 91) and before the `test.ps1` call
  (line 151), for both `-Parallel` and `-Sequential`. It must be set when
  `test.ps1` runs; the docs-only early return (lines 115-118) is unaffected.
- `scripts/test.ps1`: `Invoke-ParallelJobs` job hashtables accept an optional
  `Env` hashtable. In the `$runner` scriptblock (lines 144-158), before calling
  `Invoke-Process`, apply each `$Job.Env` entry to the job process environment
  (`Set-Item -Path "Env:$name" -Value ([string]$value)`). Each job runs in its
  own `Start-Job` process, so the value does not leak between jobs and the
  child started by `Invoke-Process` inherits it. Do not edit
  `scripts/harness-invocation.ps1` (outside `touches`).
- `Invoke-TestTiers` (lines 300-377): when `$env:PROTO_COMPAT_BASE` is
  non-empty, set `Env = @{ PROTO_COMPAT_BASE = $env:PROTO_COMPAT_BASE }` on the
  `flex-odbc-proto` package job. When it is unset, omit `Env` so
  `schema_compat` prints its skip note and passes as before. Setting it on all
  package jobs is acceptable.
- The sequential path (line 572) inherits `$env:PROTO_COMPAT_BASE` directly;
  `test.ps1` must not clear it.
- Add a hermetic self-test case (under `-SelfTestJobTimeout` or a new switch)
  proving `Invoke-ParallelJobs` passes a job's `Env` entry to the child process
  and that a job without `Env` still inherits the parent environment. No build
  or network.

### 3. Required `docs_checks` job (`.github/workflows/ci.yml`)

Add a job with id `docs_checks`:

- `runs-on: windows-latest`, `timeout-minutes: 10`.
- `if: ${{ !cancelled() && github.event_name != 'schedule' }}` — no
  `docs_only` condition. It must run on every pull request and push, including
  docs-only diffs. Do not add `needs: changes` (or, if added, do not use
  `docs_only`).
- Checkout with `fetch-depth: 0` so `origin/main` exists.
- Steps, each `shell: pwsh`:
  - the six audit ledger checks against `origin/main` (one loop step or six
    steps), with these exact pairs:
    - `docs/audits/architecture/doc-code-audit.md` / `D`
    - `docs/audits/architecture/agreed-findings.md` / `F`
    - `docs/audits/security/agreed-findings.md` / `S`
    - `docs/audits/workflow/agreed-findings.md` / `W`
    - `docs/audits/memory/agreed-findings.md` / `M`
    - `docs/audits/performance/agreed-findings.md` / `P`
    Command: `.\scripts\check-audit-deliverable.ps1 -Deliverable <path> -Prefix <P> -BaselineRef origin/main`.
  - `.\scripts\check-docs-export-surface.ps1`
  - `.\scripts\check-agent-docs.ps1`
- Any non-zero exit fails the job.

The job id `docs_checks` is the contract; adding it to branch protection as a
required check is an operator step outside the repository.

### 4. `scripts/check-agent-docs.ps1`

New offline script. Parameters: `[string]$RepoRoot = (Split-Path -Parent $PSScriptRoot)`
and `[switch]$SelfTest`. `$ErrorActionPreference = 'Stop'`.

**Scan set** (repo-relative, top-level only):

- `CLAUDE.md`
- `.claude/agents/*.md`
- `.claude/rules/*.md`
- `docs/developer/ai-assisted-development.md`
- `docs/queue-*.md` (currently `docs/developer/queue-lanes.md`, `docs/developer/queue-progress.md`)

Not scanned: `docs/archive/agent-changes/**`, `.claude/commands/**`,
`.claude/skills/**`, `docs/test-specs/**`, `docs/archive/deferred.md`,
`docs/audits/workflow/agreed-findings.md`, `deny.toml`,
`docs/claude-code-token-tuning.md`.

**Rule 1 — script paths.** Match `(?:\.\\)?scripts[\\/][A-Za-z0-9_.-]+\.ps1`
anywhere in a line (inline code, code fence, prose). Normalize `\` to `/` and
strip a leading `./`. Skip tokens containing `<`, `>`, `*`, `$`, `{`, `}`, or
`...`. If the file does not exist under `$RepoRoot`, report
`path:line: script not found: scripts/<name>.ps1`. If the script is missing,
skip flag checks for that occurrence.

**Rule 2 — `-FlagName` parameters.** For each script path occurrence, check
`-FlagName` tokens on the same line after the script path, and — inside fenced
code blocks — on continuation lines while the previous line ends with a
backtick after trimming trailing whitespace. Match
`(?<![\w-])-[A-Za-z][A-Za-z0-9]*`. Skip lines whose first non-whitespace
character is `#`. Extract declared parameter names with
`[System.Management.Automation.Language.Parser]::ParseFile($scriptPath, [ref]$tokens, [ref]$errors)`
from `$ast.ParamBlock.Parameters` (strip `$`); match case-insensitively. Also
accept PowerShell common parameters when the script declares `[CmdletBinding()]`:
`Verbose`, `Debug`, `ErrorAction`, `WarningAction`, `InformationAction`,
`ProgressAction`, `ErrorVariable`, `WarningVariable`, `InformationVariable`,
`OutVariable`, `OutBuffer`, `PipelineVariable`; and `WhatIf`, `Confirm` only
when the `CmdletBinding` attribute sets `SupportsShouldProcess`. Report
`path:line: unknown parameter -<Flag> for scripts/<name>.ps1`.

**Rule 3 — backticked repo-relative paths.** Extract inline single-backtick
spans. A token is a candidate when:

- it starts with `sdk/`, `crates/`, `setup/`, `test-harness/`, `samples/`,
  `tools/`, `docs/`, `scripts/`, `proto/`, `config/`, `test-data/`,
  `.github/`, `.claude/`, or `fuzz/`, or is one of `CLAUDE.md`,
  `DEVELOPMENT.md`, `BUILD.md`, `README.md`, `Cargo.toml`, `deny.toml`,
  `rust-toolchain.toml`;
- it contains none of `<`, `>`, `*`, `$`, `{`, `}`, `...`, `..`;
- it is not under `.local/`, `target/`, or `.worktrees/`;
- it is not git-ignored: `git -C $RepoRoot check-ignore -q -- <path>` exits 0
  means skip (if git fails, treat as not ignored);
- it has a path shape: the last segment contains `.`, or the token ends with
  `/`, or the token has at most two path segments.

Strip a trailing `:<digits>` or `:<digits>-<digits>` citation, normalize `\`
to `/`, strip a leading `./`. If `Test-Path (Join-Path $RepoRoot $normalized)`
is false, report `path:line: path not found: <token>`.

**Rule 4 — quoted CI job names.** Match `` `([^`]+)`\s+jobs?\b ``. Collect job
ids and `name:` values from every `.github/workflows/*.yml` (at minimum
`ci.yml`; include `codeql.yml` so `Analyze Rust` is accepted). If the name is
not a job id or `name:` value in any workflow, report
`path:line: unknown CI job: <name>`. Historical ids followed by "job ids" or
"contexts" are not matched.

**Pending operator allowlist.** `$PendingOperatorChanges` entries are
`File` + `Token` + `Draft`:

- `.claude/agents/task-coder.md` / `-Checkpoint` / `docs/archive/agent-changes/queue-checkpoint-command.md`
- `.claude/agents/architecture-evaluator.md` / `sdk/src/setup/dialog.rs` / `docs/archive/agent-changes/architecture-evaluator-setup-path.md`
- `docs/developer/queue-lanes.md` / `.claude/agents/queue-proposer.md` / `docs/archive/agent-changes/queue-proposer-agent.md`
- `docs/developer/queue-progress.md` / `.claude/agents/queue-proposer.md` / `docs/archive/agent-changes/queue-proposer-agent.md`

An entry suppresses a finding only when the scanned file and token match and
the draft file exists under `$RepoRoot`. If the draft is missing, the finding
is reported. Unused entries are ignored.

**Output and exit.** Print `path:line: message` (repo-relative, `/`), sorted by
path then line, unique. Exit 1 on any finding; exit 0 with a one-line summary
(`agent docs check passed (N files)`).

**`-SelfTest`.** Hermetic temp directory (with `git init -q` and a `.gitignore`
for the ignored-path case). Cover at least: missing script; invalid flag;
declared flag; common parameter on `[CmdletBinding()]`; `-WhatIf` on
`SupportsShouldProcess`; `-WhatIf` on a script without `SupportsShouldProcess`;
case-insensitive flag; missing backticked path; existing path; ignored path;
placeholder path; missing job name; `ci.yml` job name; `codeql.yml` job name;
allowlisted finding with draft present; allowlisted finding with draft missing;
non-candidate relative fragment (`convert/parameter.rs`); slash-separated stage
list (`setup/fixture/coder/review/delivery`); flag in prose with no script path;
flag on a fenced continuation line; flag in a backticked span with the script
path. Print `PASS <case>` / `FAIL <case>`; exit 0/1. No network, no build.

### 5. Stale items

- `deny.toml:2`: change `security` to `dependency_scan`:
  `# \`.\scripts\gate.ps1 -Security\`; CI runs the \`dependency_scan\` job.`
- `docs/audits/workflow/agreed-findings.md` W1 (line 75): change
  `- Status: open (new, W1).` to
  `- Status: resolved (fixed; \`scripts/queue-runner.ps1:8871\` passes \`@(Get-BaseDeniedTools)\`, defined at \`:3894\`, with self-test \`normal-mode-denylist\` at \`:7691\`).`
  Keep the `Queued as:` line. The task record's `:8640` is stale; the current
  normal-mode call is `:8871`.
- `scripts/test.ps1` header (lines 7-10): state that this script defaults to
  the sequential run and `gate.ps1` passes `-Parallel` by default, e.g.:
  `# -Parallel runs the independent test tiers, each harness test target, and the`
  `# harness tiers in separate processes, throttled to -Throttle at a time. This`
  `# script defaults to the sequential run; gate.ps1 passes -Parallel by default.`
  `# The parallel mode covers the same tiers and is for local iteration.`
- `docs/claude-code-token-tuning.md`:
  - line 9: replace "One model only ... Every role runs on the same model." with
    the current tiering: `task-tester`, `task-coder`, `task-triage` = `sonnet`;
    `task-architect`, `task-reviewer`, the six `*-evaluator` agents = `opus`;
    the six `*-cartographer` agents, `task-pr-watcher`, `queue-planner` =
    `haiku`. Note the Dec 7 log showed one model only; the frontmatter is now
    tiered and the aliases map to the operator's presets.
  - line 23: update the "items 3 and 10 do nothing today" claim to say the
    frontmatter now tiers the roles; the items are addressed subject to the
    operator's alias mapping.
  - line 38: update to the current tiering (tester = sonnet, coder = sonnet,
    reviewer = opus, architect = opus, cartographers = haiku, evaluators =
    opus, queue-planner = haiku, task-pr-watcher = haiku, task-triage =
    sonnet).
  - lines 80-84: `task-architect` has `model: opus`; replace "has no `model:`
    line" and keep "does not need Opus" only as a tuning suggestion.

### 6. CI-only tiers in `CLAUDE.md`

Add one bullet to the `Test tiers:` list (after line 70) naming both CI-only
tiers and the local command for each, matching `ci.yml`:

`- CI-only tiers: Driver Manager — \`.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup\`; E2E replay — \`.\scripts\replay-scenarios.ps1 -Parallel\` (DM-backed: \`.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup -ClientSimulator\`).`

### 7. Operator-applied drafts under `docs/archive/agent-changes/`

Do not edit `.claude/**`. Record the drafts only.

- **`docs/archive/agent-changes/queue-checkpoint-command.md`** — refresh anchors and
  before/after blocks against the current tree:
  - opening paragraph `:5-10`: before block uses `.local/queue/tasks.json` and
    `.local/queue/logs/` (not `target/queue/...`); after block keeps
    `.local/queue/...` and adds the proposal-only sentence;
  - §1 `task-coder.md:38-41`: before block matches lines 38-41; after block
    uses `queue-control.ps1 -Checkpoint`;
  - §2 `task-architect.md:20-32` (was `:19-31`): already applied; `reviewed`
    reference is `:71-80` (was `:70-79`);
  - §2b `task-architect.md:83-86` (was `:82-85`): before/after anchors updated;
  - §3 `queue.md:14-22`: before block matches; after block adds
    `queue-proposer.ps1` and `queue-control.ps1 -ApplyProposal`/`-Unblock`;
  - §4 `document-audit/SKILL.md:151-154` (was `:149-152`): before block uses
    `.\.local\audit-queue\<id>.json`; after block uses
    `.\scripts\queue-control.ps1 -AddTask .\.local\audit-queue\<id>.json`;
  - §4b `document-audit/SKILL.md:155-156` (was `:153-154`): before block
    matches lines 155-156;
  - update the verification note date to 2026-12-18 and state the anchors were
    re-checked against the current tree. Status stays open.
- **`docs/archive/agent-changes/queue-proposer-agent.md`** — refresh:
  - in the new `queue-proposer.md` content, change `target/queue/proposals/` to
    `.local/queue/proposals/`;
  - replace the "Write exactly one proposal file at the path the wrapper gives"
    bullet with the wrapper contract: the wrapper writes the proposal file; the
    agent prints the proposal JSON as its final answer in one fenced `json`
    block and writes no file (`scripts/queue-proposer.ps1` overrides any
    instruction to write a file);
  - update the status/verification note with the 2026-12-18 refresh. Keep the
    apply step (create `queue-proposer.md`, delete `queue-planner.md`, apply
    `queue-checkpoint-command.md` in the same change).
- **New `docs/archive/agent-changes/wire-protocol-proto-guard.md`** — target
  `.claude/rules/wire-protocol.md`; status open (operator-applied); contract
  `crates/flex-odbc-proto/tests/schema_compat.rs`, `scripts/gate.ps1`,
  `.github/workflows/ci.yml`. Before/after verbatim blocks add one bullet after
  the schema bullet (line 168) with the exact command
  `PROTO_COMPAT_BASE=main; cargo test -q -p flex-odbc-proto --test schema_compat`
  and a note that the gate sets `PROTO_COMPAT_BASE` to the merge base and CI
  sets `origin/main`; without the variable the test prints a skip note and
  passes.
- **New `docs/archive/agent-changes/odbc-test-author-timeout-rule.md`** — target
  `.claude/skills/odbc-test-author/SKILL.md`; status open (operator-applied);
  contract `.claude/skills/odbc-test-author/SKILL.md:103-107`. Before/after
  verbatim blocks add the rule "A fix that only raises a timeout must name the
  race it closes; otherwise fix the race." to the "Bound every wait" bullet (or
  as a new bullet immediately after it).

## Verification

Run from the repository root in PowerShell 7:

```powershell
.\scripts\check-agent-docs.ps1 -SelfTest
.\scripts\check-agent-docs.ps1
.\scripts\check-docs-export-surface.ps1
foreach ($c in @(
    @{ D = 'docs/audits/architecture/doc-code-audit.md'; P = 'D' },
    @{ D = 'docs/audits/architecture/agreed-findings.md'; P = 'F' },
    @{ D = 'docs/audits/security/agreed-findings.md'; P = 'S' },
    @{ D = 'docs/audits/workflow/agreed-findings.md'; P = 'W' },
    @{ D = 'docs/audits/memory/agreed-findings.md'; P = 'M' },
    @{ D = 'docs/audits/performance/agreed-findings.md'; P = 'P' })) {
    .\scripts\check-audit-deliverable.ps1 -Deliverable $c.D -Prefix $c.P -BaselineRef origin/main
}
.\scripts\test.ps1 -SelfTestJobTimeout
$env:PROTO_COMPAT_BASE = (git merge-base main HEAD)
cargo test -q -p flex-odbc-proto --test schema_compat
.\scripts\gate.ps1 -Base origin/main
```

The reviewer also checks: `ci.yml` `test` job runs the three packages and the
guard; `docs_checks` has no `docs_only` condition and runs the six ledgers,
`check-docs-export-surface.ps1`, and `check-agent-docs.ps1`; `gate.ps1` sets
`PROTO_COMPAT_BASE`; the parallel `flex-odbc-proto` job carries `Env`; the
drafts match the current anchors and the wrapper contract.

## Conflicts / pending

- `.claude/**` cannot be edited by the lane. The three current stale references
  in the scan set are allowlisted in `check-agent-docs.ps1` with their drafts:
  `task-coder.md:40` `-Checkpoint` (`queue-checkpoint-command.md`),
  `architecture-evaluator.md:61` `sdk/src/setup/dialog.rs`
  (`architecture-evaluator-setup-path.md`), and the missing
  `.claude/agents/queue-proposer.md` (`queue-proposer-agent.md`). When the
  operator applies the drafts, the entries become unused and can be removed.
- `docs/developer/queue-lanes.md:709` `Analyze Rust` is a job in `codeql.yml`, not
  `ci.yml`. The check accepts job ids/names from all `.github/workflows/*.yml`
  to avoid a false positive. If strict `ci.yml`-only is required, allowlist
  `Analyze Rust` or reword the sentence.
- `docs/developer/queue-progress.md:247` `setup/fixture/coder/review/delivery` is a
  slash-separated stage list, not a path; the path-shape rule skips it.
- `docs/developer/queue-progress.md:358-361,400` historical job ids (`build-test`,
  `rust-sample`, `csharp-sample`, `java-sample`) are followed by "job ids" or
  "contexts", not "job"/"jobs", so the job-name rule does not match them.
- `docs/developer/ai-assisted-development.md` is in the scan set but has no current
  findings. Its W5-related stale items (`queue-planner` at line 114,
  `/queue next` at line 371) are tied to the pending operator drafts and are
  not changed here. If the architect wants `/queue next <lane>` fixed in this
  task, it is a one-line edit in a touched file.
- `docs/claude-code-token-tuning.md` and `deny.toml` are not in the scan set;
  their fixes are manual.
- `docs/audits/workflow/agreed-findings.md` W1's task-record line `:8640` is stale;
  current anchors are `scripts/queue-runner.ps1:8871` (normal-mode call),
  `:3894` (`Get-BaseDeniedTools`), `:7691` (self-test).
- `docs_checks` must be added to branch protection as a required check by the
  operator; the repository change only defines the job id.
- `scripts/harness-invocation.ps1` is outside `touches`; `Env` propagation is
  implemented in `scripts/test.ps1`'s `Invoke-ParallelJobs` `$runner`
  scriptblock. If the coder prefers an `-Env` parameter on `Invoke-Process`,
  the architect must expand `touches`.
- `docs/archive/agent-changes/queue-checkpoint-command.md` §2 is already applied; the
  draft keeps it as a no-op note with corrected anchors.
- `docs/archive/agent-changes/queue-proposer-agent.md`'s new `queue-proposer.md`
  content contradicts `scripts/queue-proposer.ps1`'s "Do NOT write any file"
  brief; the spec requires aligning it to the wrapper contract.
