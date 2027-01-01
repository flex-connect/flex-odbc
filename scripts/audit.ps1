<#
.SYNOPSIS
Run one flex-odbc audit with a cumulative-ledger guard.

.DESCRIPTION
Starts one `claude -p` process that invokes the document-audit,
architecture-audit, security-audit, workflow-audit, memory-audit,
performance-audit, compliance-audit, ffi-audit, design-patterns-audit,
concurrency-audit, test-quality-audit, wire-protocol-audit, or backlog-audit
skill. Before the run it snapshots the tracked deliverable;
after the run it verifies with `scripts/check-audit-deliverable.ps1` that every
prior finding ID is still present. On a timeout, a nonzero exit, or a lost
finding, it restores the snapshot and fails, so a repeated or scheduled run
cannot overwrite an unresolved finding.

The wrapper never pushes. It requires a clean working tree, then commits the
tracked deliverable and the docs the audit edited on the current branch after
the guard passes. Review the commit before handing it off.

.PARAMETER Kind
`document` writes `docs/audits/architecture/doc-code-audit.md` with `DOC` finding IDs.
`architecture` writes `docs/audits/architecture/agreed-findings.md` with `ARC` IDs.
`security` writes `docs/audits/security/agreed-findings.md` with `SEC` IDs. It is
read-only for source and policy; accepted findings follow the same `-Queue`
behavior as the other code audits.
`workflow` writes `docs/audits/workflow/agreed-findings.md` with `WFL` IDs. It is
read-only for source, tests, specs, baselines, configuration, and queue state,
so it never adds findings to the queue regardless of `-Queue`.
`memory` writes `docs/audits/memory/agreed-findings.md` with `MEM` IDs. It is read-only
for source and never builds or tests; accepted findings follow the same
`-Queue` behavior as the other code audits, and a `needs-measurement` entry is
queued as a measurement task rather than a fix.
`performance` writes `docs/audits/performance/agreed-findings.md` with `PRF` IDs. It is
read-only for tracked files except the cumulative ledger; the only other writes
are report-only benchmark artifacts under `.local/perf/`. Accepted bounded code
findings are queued with their measurement contract; tooling-only, baseline,
protocol/ADR, and `.claude/` findings are not queued.
`compliance` writes `docs/audits/compliance/agreed-findings.md` with `CMP` IDs (the
2026-12-16 Grok intake is `CMP001`–`CMP024`; new findings continue from the
next unused number). It covers
ODBC 3.5 compliance and the error/diagnostics surface.
`ffi` writes `docs/audits/ffi/agreed-findings.md` with `FFI` IDs (the 2026-12-16 Grok
intake is `FFI008`–`FFI013`, `FFI018`–`FFI039`, `CON011`). It covers FFI, ABI, and panic safety.
`design-patterns` writes
`docs/audits/design-patterns/agreed-findings.md` with `DP` IDs. It
covers module-level design: cohesion, coupling, state, dispatch, errors, and
domain placement.
`concurrency` writes `docs/audits/concurrency/agreed-findings.md` with `CON` IDs. It
covers locks, races, atomics, async tasks, and deadlocks.
`test-quality` writes `docs/audits/testing/agreed-findings.md` with `TST` IDs. It
covers test assertions, flakiness, coverage, fixtures, tiers, and isolation.
`wire-protocol` writes `docs/audits/wire/agreed-findings.md` with `WIR` IDs. It covers
proto compatibility, capabilities, version pins, and server SDK parity.
`backlog` delegates to `scripts/backlog-audit.ps1`: it runs the deterministic
backlog scan, then the backlog-audit skill, and writes a verdict (Priority,
Effort, rationale, evidence, and action) onto every non-terminal item in
`docs/tracking/items/`, then regenerates the views. It runs in the dedicated
audit worktree when the current checkout is the primary checkout or on `main`;
`-Queue`/`-NoQueue` do not apply because the audit is add-only for the queue.

.PARAMETER Queue
The default: accepted code findings are added with
`scripts/queue-control.ps1 -AddTask` under `.local/audit-queue/`. Kept for
explicitness; `-NoQueue` suppresses it. Disputed findings are never queued.

.PARAMETER NoQueue
Print the ready-to-run `-AddTask` commands and task JSON instead of changing
the queue.

.NOTES
`-WhatIf` prints the brief the wrapper would send to `claude -p` and exits. No
audit runs, and no document, log, snapshot, or queue changes.

.EXAMPLE
.\scripts\audit.ps1 -Kind document
.\scripts\audit.ps1 -Kind architecture -TimeoutMinutes 180
.\scripts\audit.ps1 -Kind security -TimeoutMinutes 180
.\scripts\audit.ps1 -Kind document -NoQueue
.\scripts\audit.ps1 -Kind workflow -WhatIf
.\scripts\audit.ps1 -Kind memory -WhatIf
.\scripts\audit.ps1 -Kind performance -TimeoutMinutes 180
.\scripts\audit.ps1 -Kind performance -WhatIf
.\scripts\audit.ps1 -Kind backlog
.\scripts\audit.ps1 -Kind backlog -WhatIf
.\scripts\audit.ps1 -Kind compliance -WhatIf
.\scripts\audit.ps1 -Kind ffi -WhatIf
.\scripts\audit.ps1 -Kind design-patterns -WhatIf
.\scripts\audit.ps1 -Kind concurrency -WhatIf
.\scripts\audit.ps1 -Kind test-quality -WhatIf
.\scripts\audit.ps1 -Kind wire-protocol -WhatIf
.\scripts\audit.ps1 -Kind document -WhatIf
#>
[CmdletBinding(SupportsShouldProcess)]
param(
    [ValidateSet('document', 'architecture', 'security', 'workflow', 'memory', 'performance', 'compliance', 'ffi', 'design-patterns', 'concurrency', 'test-quality', 'wire-protocol', 'backlog')][string]$Kind = 'document',
    [string]$ClaudePath = '',
    [int]$TimeoutMinutes = 120,
    [switch]$Queue,
    [switch]$NoQueue
)

#requires -Version 7

$ErrorActionPreference = 'Stop'
$auditKind = $Kind
$auditClaudePath = $ClaudePath
# The performance audit builds the benchmark crate and runs the required modes
# (up to three runs each); give it a longer default unless the operator names a
# timeout.
$auditTimeoutMinutes = if ($Kind -eq 'performance' -and -not $PSBoundParameters.ContainsKey('TimeoutMinutes')) {
    180
} else {
    $TimeoutMinutes
}
$auditQueue = -not [bool]$NoQueue

if ($Kind -eq 'backlog') {
    $forward = @{}
    if ($ClaudePath) { $forward.ClaudePath = $ClaudePath }
    if ($PSBoundParameters.ContainsKey('TimeoutMinutes')) { $forward.TimeoutMinutes = $TimeoutMinutes }
    if ($WhatIfPreference) { $forward.WhatIf = $true }
    & (Join-Path $PSScriptRoot 'backlog-audit.ps1') @forward
    exit $LASTEXITCODE
}

# The runner's entrypoint does not run when the file is dot-sourced. Its
# functions are the shared process/logging helpers.
. (Join-Path $PSScriptRoot 'queue-runner.ps1')

$script:RepoRoot = (Resolve-Path -LiteralPath (Split-Path -Parent $PSScriptRoot)).Path
$script:ClaudePath = $auditClaudePath

switch ($auditKind) {
    'document' { $deliverable = 'docs\audits\architecture\doc-code-audit.md'; $prefix = 'DOC' }
    'architecture' { $deliverable = 'docs\audits\architecture\agreed-findings.md'; $prefix = 'ARC' }
    'security' { $deliverable = 'docs\audits\security\agreed-findings.md'; $prefix = 'SEC' }
    'workflow' { $deliverable = 'docs\audits\workflow\agreed-findings.md'; $prefix = 'WFL' }
    'memory' { $deliverable = 'docs\audits\memory\agreed-findings.md'; $prefix = 'MEM' }
    'performance' { $deliverable = 'docs\audits\performance\agreed-findings.md'; $prefix = 'PRF' }
    'compliance' { $deliverable = 'docs\audits\compliance\agreed-findings.md'; $prefix = 'CMP' }
    'ffi' { $deliverable = 'docs\audits\ffi\agreed-findings.md'; $prefix = 'FFI' }
    'design-patterns' { $deliverable = 'docs\audits\design-patterns\agreed-findings.md'; $prefix = 'DP' }
    'concurrency' { $deliverable = 'docs\audits\concurrency\agreed-findings.md'; $prefix = 'CON' }
    'test-quality' { $deliverable = 'docs\audits\testing\agreed-findings.md'; $prefix = 'TST' }
    'wire-protocol' { $deliverable = 'docs\audits\wire\agreed-findings.md'; $prefix = 'WIR' }
}
$skill = "$auditKind-audit"
$deliverablePath = Join-Path $script:RepoRoot $deliverable

$base = (& git -C $script:RepoRoot rev-parse --short origin/main 2>$null)
if ($LASTEXITCODE -ne 0 -or -not $base) { $base = 'origin/main' }
$base = ($base | Select-Object -First 1).Trim()

$queueLine = if ($auditKind -eq 'workflow') {
    'This audit is read-only: do not change source, tests, specs, baselines, configuration, or queue state, and do not add tasks to the queue. Each accepted finding maps to one reviewable PR the operator opens later.'
} elseif ($auditKind -eq 'memory') {
    'Add accepted code findings with a code-path or existing-instrumentation proof to the local queue with scripts/queue-control.ps1 -AddTask, under .local/audit-queue/. Queue each needs-measurement entry as a task that runs its exact command and threshold; never queue a fix for an unproven finding, and never queue a disputed finding. If the process is denied that command, print the JSON and command instead of failing.'
} elseif ($auditKind -eq 'performance' -and $auditQueue) {
    'Queue only an accepted bounded code finding whose task goal carries the before number, the machine tag, and the exact after command. Never queue a disputed finding, a baseline refresh, a protocol/ADR change, a tooling-only change, or a finding that touches .claude/. If the process is denied that command, print the JSON and command instead of failing.'
} elseif ($auditQueue) {
    'Add accepted code findings to the local queue with scripts/queue-control.ps1 -AddTask, under .local/audit-queue/. Never queue a disputed finding. If the process is denied that command, print the JSON and command instead of failing.'
} else {
    'Do not modify .local/queue/tasks.json. Print the ready-to-run -AddTask commands and task JSON for accepted code findings instead.'
}

$brief = @"
Use the $skill skill and follow it exactly.
Base: $base. Deliverable: $deliverable. Finding prefix: $prefix.
The deliverable is cumulative. Before writing it, read the committed deliverable,
re-verify every prior finding, and carry forward every unresolved one with its
ID and status. Never delete, renumber, or reuse an ID. Add this run's new
findings with the next unused IDs. If the existing deliverable cannot be parsed,
stop and report; do not overwrite it.
$queueLine
Do not commit or push; this wrapper runs the guard and commits the deliverable
and doc edits when it passes. It snapshots the deliverable and runs
scripts/check-audit-deliverable.ps1 after you finish; a lost prior finding
restores the snapshot and fails the run.
"@

if ($WhatIfPreference) {
    Write-Host $brief
    exit 0
}

$preStatus = @(& git -C $script:RepoRoot status --porcelain)
if ($preStatus.Count -gt 0) {
    throw "the working tree is dirty; run the audit from a clean worktree or commit/stash first"
}

$historyDir = Join-Path $script:RepoRoot '.local\audit\history'
$logDir = Join-Path $script:RepoRoot '.local\audit\logs'
New-Item -ItemType Directory -Force -Path $historyDir, $logDir | Out-Null
$stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
$script:LogPath = Join-Path $logDir ("{0}-{1}.log" -f $auditKind, $stamp)
$snapshot = Join-Path $historyDir ("{0}-{1}.md" -f $auditKind, $stamp)
$hadDeliverable = Test-Path -LiteralPath $deliverablePath
if ($hadDeliverable) {
    Copy-Item -LiteralPath $deliverablePath -Destination $snapshot
}

function Restore-Deliverable {
    if ($hadDeliverable) {
        Copy-Item -LiteralPath $snapshot -Destination $deliverablePath -Force
        Write-RunnerLog ("restored {0} from {1}" -f $deliverable, $snapshot)
    } elseif (Test-Path -LiteralPath $deliverablePath) {
        Remove-Item -LiteralPath $deliverablePath -Force
        Write-RunnerLog ("removed {0}; it did not exist before the run" -f $deliverable)
    }
}

Write-RunnerLog ("==> {0} audit started (deliverable: {1})" -f $auditKind, $deliverable)
$timer = [System.Diagnostics.Stopwatch]::StartNew()
$result = Invoke-Claude $brief $auditTimeoutMinutes
Write-ProcessOutput $result
Write-Tail $result.Stdout
$timer.Stop()

if ($result.TimedOut) {
    Restore-Deliverable
    throw ("{0} audit timed out after {1} minutes. Log: {2}" -f $auditKind, $auditTimeoutMinutes, $script:LogPath)
}
if ($result.ExitCode -ne 0) {
    Restore-Deliverable
    throw ("{0} audit failed (exit {1}). Log: {2}" -f $auditKind, $result.ExitCode, $script:LogPath)
}
if (-not (Test-Path -LiteralPath $deliverablePath)) {
    Restore-Deliverable
    throw ("{0} audit finished without writing {1}. Log: {2}" -f $auditKind, $deliverable, $script:LogPath)
}

$guardArgs = @{
    Deliverable = $deliverable
    Prefix      = $prefix
    RepoRoot    = $script:RepoRoot
}
if ($hadDeliverable) {
    $guardArgs.BaselinePath = $snapshot
} else {
    $guardArgs.BaselineRef = 'HEAD'
}
& (Join-Path $PSScriptRoot 'check-audit-deliverable.ps1') @guardArgs
if ($LASTEXITCODE -ne 0) {
    Restore-Deliverable
    throw ("{0} audit lost a prior finding; the deliverable was restored. Log: {1}" -f $auditKind, $script:LogPath)
}

$postStatus = @(& git -C $script:RepoRoot status --porcelain -uall)
if ($auditKind -eq 'performance') {
    # The performance audit may change only the cumulative ledger and the
    # tracking items it files. A baseline, code, or configuration edit is a
    # failure, not something to commit.
    $allowed = @(($deliverable -replace '\\', '/'))
    $unexpected = @($postStatus | ForEach-Object { $_.Substring(3).Trim('"') } |
        Where-Object {
            $_ -and $_ -notin $allowed -and
            $_ -ne 'docs/tracking/items.csv' -and
            $_ -notmatch '^docs/tracking/items/[^/]+/[^/]+\.md$'
        })
    if ($unexpected.Count -gt 0) {
        Restore-Deliverable
        throw ("performance audit changed unexpected path(s): {0}. Nothing was committed. Log: {1}" -f ($unexpected -join ', '), $script:LogPath)
    }
}
if ($postStatus.Count -gt 0) {
    & git -C $script:RepoRoot add -A
    if ($LASTEXITCODE -ne 0) { throw 'git add failed after the audit' }
    $message = '{0} audit {1}: update deliverable and docs' -f $auditKind, (Get-Date -Format 'yyyy-MM-dd')
    & git -C $script:RepoRoot commit -m $message
    if ($LASTEXITCODE -ne 0) { throw 'git commit failed after the audit' }
    Write-RunnerLog ("committed {0} changed path(s): {1}" -f $postStatus.Count, $message)
} else {
    Write-RunnerLog 'the audit produced no working-tree changes'
}

Write-RunnerLog ("==> {0} audit finished in {1}" -f $auditKind, $timer.Elapsed.ToString('hh\:mm\:ss'))
