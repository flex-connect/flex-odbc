<#
.SYNOPSIS
Propose a backlog consolidation with a fresh queue-proposer agent.

.DESCRIPTION
Proposal-only: this script reads the live queue, the deferred log, the
roadmap, and the deterministic scan report (when present), runs one
`claude -p` process that proposes how to reconcile them, validates the JSON
the agent prints as its final answer (inside one ```json fenced block), and
writes two files:

  * a standard queue proposal under `.local/queue/proposals/` that
    `scripts/queue-control.ps1 -ApplyProposal` can apply, and
  * a consolidation report under `.local/queue/consolidate-reports/` with
    the deferred-log and roadmap actions for a human or follow-up agent.

It never writes `tasks.json`, never edits `docs/`, and never takes the queue
lock. The dashboard's Consolidate button runs this script and shows its
status and log; mutation stays behind `queue-control.ps1 -ApplyProposal` and
a reviewed docs change.

The agent's JSON schema:

  {"version":1,"created_at":"<ISO-8601 Z>","mode":"consolidate",
   "summary":"...",
   "queue_proposal":{"version":1,"created_at":"...","mode":"full",
     "operations":[{"op":"add","task":{...}},
                   {"op":"update","id":"...","fields":{...}},
                   {"op":"remove","id":"..."}]},
   "deferred_actions":[
     {"op":"close","id":"DEF-...","archive_state":"resolved (YYYY-MM-DD)","reason":"..."},
     {"op":"link","id":"DEF-...","task":"<task-id>","reason":"..."},
     {"op":"update","id":"DEF-...","fields":{"state":"...","title":"..."},"reason":"..."},
     {"op":"keep","id":"DEF-...","reason":"..."}],
   "roadmap_actions":[
     {"phase":"12","status":"...","branch":"...","reason":"..."}],
   "notes":"..."}

.EXAMPLE
.\scripts\backlog-consolidate.ps1
.\scripts\backlog-consolidate.ps1 -QueuePath '.\.local\queue\tasks.json'
.\scripts\backlog-consolidate.ps1 -SelfTest
#>
[CmdletBinding()]
param(
    [string]$QueuePath = (Join-Path (Split-Path -Parent $PSScriptRoot) '.local\queue\tasks.json'),
    [string]$ClaudePath = '',
    [string]$ProposalPath = '',
    [string]$ReportPath = '',
    [string]$StatusPath = '',
    [string]$LogPath = '',
    [int]$TimeoutMinutes = 90,
    [string]$MockOutputPath = '',
    [switch]$SelfTest
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

# Dot-sourcing queue-proposer rebinds same-named variables from its own param
# block, so keep our own bound values first and restore them afterwards.
$consolidateQueuePath = $QueuePath
$consolidateClaudePath = $ClaudePath
$consolidateProposalPath = $ProposalPath
$consolidateReportPath = $ReportPath
$consolidateStatusPath = $StatusPath
$consolidateLogPath = $LogPath
$consolidateTimeoutMinutes = $TimeoutMinutes
$consolidateMockOutputPath = $MockOutputPath
$consolidateSelfTest = [bool]$SelfTest

# Load the queue, IPC, and proposal helpers from the proposer. Its main
# entrypoint does not run when the file is dot-sourced.
. (Join-Path $PSScriptRoot 'queue-proposer.ps1')

$QueuePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($consolidateQueuePath)
$script:RepoRoot = (Resolve-Path -LiteralPath (Split-Path -Parent $PSScriptRoot)).Path
$script:ClaudePath = $consolidateClaudePath
$ProposalPath = $consolidateProposalPath
$ReportPath = $consolidateReportPath
$StatusPath = $consolidateStatusPath
$LogPath = $consolidateLogPath
$TimeoutMinutes = $consolidateTimeoutMinutes
$MockOutputPath = $consolidateMockOutputPath
$SelfTest = $consolidateSelfTest

$script:ConsolidateDeferredUpdateFields = @(
    'state', 'title', 'function', 'needed', 'detail', 'found_by', 'observed', 'expected', 'task'
)
$script:ConsolidateDeferredOps = @('close', 'link', 'update', 'keep')

function Get-ConsolidateDirectory([string]$Path) {
    Join-Path (Split-Path -Parent $Path) 'consolidate-reports'
}

function Get-ConsolidateDefaultStatusPath([string]$Path) {
    Join-Path (Split-Path -Parent $Path) 'backlog-consolidate-status.json'
}

function Get-ConsolidateDefaultLogPath([string]$Path) {
    Join-Path (Split-Path -Parent $Path) 'backlog-consolidate.log'
}

function Get-ConsolidateDefaultReportPath([string]$Path) {
    $directory = Get-ConsolidateDirectory $Path
    $stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
    $candidate = Join-Path $directory ("{0}.json" -f $stamp)
    $suffix = 1
    while (Test-Path -LiteralPath $candidate) {
        $candidate = Join-Path $directory ("{0}-{1}.json" -f $stamp, $suffix)
        $suffix++
    }
    $candidate
}

function Write-ConsolidateJson([string]$Path, $Value) {
    $directory = Split-Path -Parent $Path
    if ($directory -and -not (Test-Path -LiteralPath $directory)) {
        New-Item -ItemType Directory -Force -Path $directory | Out-Null
    }
    $temp = "$Path.tmp"
    [System.IO.File]::WriteAllText($temp, ($Value | ConvertTo-Json -Depth 30), [System.Text.UTF8Encoding]::new($false))
    Move-Item -LiteralPath $temp -Destination $Path -Force
}

function Write-ConsolidateStatus([string]$Path, [hashtable]$Fields) {
    $payload = [ordered]@{
        state         = [string]$Fields.state
        pid           = $PID
        started_at    = [string]$Fields.started_at
        finished_at   = if ($Fields.ContainsKey('finished_at')) { $Fields.finished_at } else { $null }
        exit_code     = if ($Fields.ContainsKey('exit_code')) { $Fields.exit_code } else { $null }
        proposal_path = if ($Fields.ContainsKey('proposal_path')) { $Fields.proposal_path } else { $null }
        report_path   = if ($Fields.ContainsKey('report_path')) { $Fields.report_path } else { $null }
        log_path      = [string]$Fields.log_path
        error         = if ($Fields.ContainsKey('error')) { $Fields.error } else { $null }
    }
    Write-ConsolidateJson $Path ([pscustomobject]$payload)
}

function Get-OpenDeferredIds([string]$Path) {
    $ids = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    if (-not (Test-Path -LiteralPath $Path)) { return $ids }
    foreach ($line in (Get-Content -LiteralPath $Path)) {
        if ($line -match '^###\s+(DEF-\d{4}-\d{2}-\d{2}-[a-z0-9]+(?:-[a-z0-9]+)*)\s+—') {
            [void]$ids.Add($Matches[1])
        }
    }
    $ids
}

function Get-RoadmapPhases([string]$Path) {
    $phases = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    if (-not (Test-Path -LiteralPath $Path)) { return $phases }
    $inLedger = $false
    foreach ($line in (Get-Content -LiteralPath $Path)) {
        if ($line -match '^##\s+Ledger') { $inLedger = $true; continue }
        if ($inLedger -and $line -match '^##\s+') { break }
        if (-not $inLedger) { continue }
        if ($line -match '^\|\s*(\d+[a-z]?)\s*\|') { [void]$phases.Add($Matches[1]) }
    }
    $phases
}

function Assert-ConsolidateTrue {
    param([bool]$Condition, [string]$Case, [string]$Detail)
    if (-not $Condition) { throw "FAIL ${Case}: ${Detail}" }
}

function Assert-ConsolidateEqual {
    param($Actual, $Expected, [string]$Case, [string]$Detail)
    if ($Actual -ne $Expected) {
        throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
    }
}

# Validate the agent's consolidation proposal. Queue operations go through the
# proposer's Read-ProposalFile; deferred and roadmap actions are checked against
# the live open.md and roadmap ledger so a hallucinated id is refused.
function Read-ConsolidateProposal {
    param(
        [string]$Text,
        [string]$QueuePath,
        [string]$RepoRoot
    )
    $extracted = Get-ProposalJsonFromOutput $Text
    if (-not $extracted) {
        throw 'The agent produced no fenced JSON proposal on stdout.'
    }
    try {
        $proposal = $extracted | ConvertFrom-Json
    } catch {
        throw "The agent's fenced JSON did not parse: $($_.Exception.Message)"
    }
    if ($null -eq $proposal -or $proposal -is [array] -or $proposal -isnot [pscustomobject]) {
        throw 'Consolidation proposal must be one JSON object.'
    }
    if (-not $proposal.PSObject.Properties['version'] -or [int]$proposal.version -ne 1) {
        throw "Consolidation proposal version must be 1 (got '$($proposal.version)')."
    }
    if (-not $proposal.PSObject.Properties['mode'] -or [string]$proposal.mode -ne 'consolidate') {
        throw "Consolidation proposal mode must be 'consolidate' (got '$($proposal.mode)')."
    }

    $queueProposal = $null
    if ($proposal.PSObject.Properties['queue_proposal'] -and $null -ne $proposal.queue_proposal) {
        $tempPath = [System.IO.Path]::GetTempFileName()
        try {
            Write-ProposalJson $tempPath $proposal.queue_proposal
            $validated = Read-ProposalFile $tempPath $false
            $queueProposal = $validated.Proposal
        } finally {
            if (Test-Path -LiteralPath $tempPath) { Remove-Item -LiteralPath $tempPath -Force }
        }
    }

    $openIds = Get-OpenDeferredIds (Join-Path $RepoRoot 'docs\deferred\open.md')
    $deferredActions = @()
    if ($proposal.PSObject.Properties['deferred_actions'] -and $null -ne $proposal.deferred_actions) {
        $index = 0
        foreach ($action in @($proposal.deferred_actions)) {
            $index++
            if ($null -eq $action -or $action -is [array] -or $action -isnot [pscustomobject]) {
                throw "Deferred action $index is not an object."
            }
            $op = if ($action.PSObject.Properties['op']) { [string]$action.op } else { '' }
            if ($op -notin $script:ConsolidateDeferredOps) {
                throw "Deferred action $index has unknown op '$op'."
            }
            $id = if ($action.PSObject.Properties['id']) { [string]$action.id } else { '' }
            if (-not $id) { throw "Deferred action $index has no id." }
            if (-not $openIds.Contains($id)) {
                throw "Deferred action $index names '$id', which is not in docs/deferred/open.md."
            }
            if ($op -eq 'link') {
                $task = if ($action.PSObject.Properties['task']) { [string]$action.task } else { '' }
                if (-not $task) { throw "Deferred action $index (link) has no task id." }
            }
            if ($op -eq 'update') {
                $fields = $action.fields
                if ($null -eq $fields -or $fields -is [array] -or $fields -isnot [pscustomobject]) {
                    throw "Deferred action $index (update) has no fields object."
                }
                foreach ($name in @($fields.PSObject.Properties.Name)) {
                    if ($name -notin $script:ConsolidateDeferredUpdateFields) {
                        throw "Deferred action $index (update) names field '$name', which is not allowed."
                    }
                }
            }
            $deferredActions += $action
        }
    }

    $roadmapPhases = Get-RoadmapPhases (Join-Path $RepoRoot 'docs\roadmap.md')
    $roadmapActions = @()
    if ($proposal.PSObject.Properties['roadmap_actions'] -and $null -ne $proposal.roadmap_actions) {
        $index = 0
        foreach ($action in @($proposal.roadmap_actions)) {
            $index++
            if ($null -eq $action -or $action -is [array] -or $action -isnot [pscustomobject]) {
                throw "Roadmap action $index is not an object."
            }
            $phase = if ($action.PSObject.Properties['phase']) { [string]$action.phase } else { '' }
            if (-not $phase) { throw "Roadmap action $index has no phase." }
            if ($roadmapPhases.Count -gt 0 -and -not $roadmapPhases.Contains($phase)) {
                throw "Roadmap action $index names phase '$phase', which is not in the roadmap ledger."
            }
            $status = if ($action.PSObject.Properties['status']) { [string]$action.status } else { '' }
            if (-not $status) { throw "Roadmap action $index has no status." }
            $roadmapActions += $action
        }
    }

    [pscustomobject]@{
        Proposal       = $proposal
        QueueProposal  = $queueProposal
        DeferredActions = $deferredActions
        RoadmapActions = $roadmapActions
    }
}

function Get-ConsolidateBrief {
    param(
        [string]$QueuePath,
        [string]$RepoRoot,
        [string]$ScanReportPath
    )
    $liveCount = @(Read-LiveQueue $QueuePath).Count
    $scanLine = if (Test-Path -LiteralPath $ScanReportPath) {
        "Read the deterministic scan report at $ScanReportPath (it lists covered, stale, and unlinked DEFs and other findings)."
    } else {
        'No deterministic scan report exists yet; derive the links from the files yourself.'
    }
    @"
You are consolidating the flex-odbc backlog. Read these files read-only:
- docs/deferred/open.md (open deferred items)
- docs/deferred.md (index without a hand-maintained counter)
- docs/deferred/archive/*.md (closed items)
- docs/roadmap.md (ledger)
- $QueuePath (live queue; it currently holds $liveCount task(s))
- docs/queue-lanes.md and docs/ai-assisted-development.md for queue rules
$scanLine

Goal: propose a consolidation that makes the backlog accurate.
1. For each open DEF entry, decide whether it is covered by an open or claimed queue task (link it with `- Task: <id>`), stale because its linked task is done (close it), or genuinely unlinked (keep it, or propose a new queue task).
2. Propose queue operations only when needed to cover unlinked DEFs or fix stale queue entries. Follow the queue rules: add only pending tasks; update accepts only title, goal, phase, reference_url, spec, branch, depends_on, queue, touches, and notes; branches must be feat/ or fix/; every task needs accurate touches; never schedule a .claude/ change.
3. Propose roadmap ledger updates only when the ledger is stale (for example, a branch is merged into main but the row still says in progress).
4. Do not invent DEF ids or task ids. Do not close a DEF unless the evidence is clear (its linked task is done, or the archive/code shows it resolved). When unsure, use op "keep" with a reason.
5. Do NOT write any file: no proposal file, no tasks.json, nothing under docs/ or .claude/. Print one JSON object as your FINAL answer inside a single fenced code block: a line of three backticks followed by the word json, then the JSON object, then a closing line of three backticks.

Schema:
{"version":1,"created_at":"<ISO-8601 Z>","mode":"consolidate","summary":"...","queue_proposal":{"version":1,"created_at":"<ISO-8601 Z>","mode":"full","operations":[{"op":"add","task":{...}},{"op":"update","id":"<id>","fields":{...}},{"op":"remove","id":"<id>"}]},"deferred_actions":[{"op":"close","id":"DEF-...","archive_state":"resolved (YYYY-MM-DD)","reason":"..."},{"op":"link","id":"DEF-...","task":"<task-id>","reason":"..."},{"op":"update","id":"DEF-...","fields":{"state":"...","title":"..."},"reason":"..."},{"op":"keep","id":"DEF-...","reason":"..."}],"roadmap_actions":[{"phase":"12","status":"...","branch":"...","reason":"..."}],"notes":"..."}
"@
}

function Invoke-ConsolidateMain {
    param(
        [string]$QueuePath,
        [string]$ProposalPath,
        [string]$ReportPath,
        [string]$StatusPath,
        [string]$LogPath,
        [int]$TimeoutMinutes,
        [string]$MockOutputPath,
        [string]$RepoRoot = $script:RepoRoot
    )
    $queueDir = Split-Path -Parent $QueuePath
    if (-not $StatusPath) { $StatusPath = Get-ConsolidateDefaultStatusPath $QueuePath }
    if (-not $LogPath) { $LogPath = Get-ConsolidateDefaultLogPath $QueuePath }
    if (-not $ReportPath) { $ReportPath = Get-ConsolidateDefaultReportPath $QueuePath }
    $startedAt = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')

    $script:LogPath = $LogPath
    $logDir = Split-Path -Parent $LogPath
    if ($logDir -and -not (Test-Path -LiteralPath $logDir)) {
        New-Item -ItemType Directory -Force -Path $logDir | Out-Null
    }
    Write-ConsolidateStatus $StatusPath @{
        state = 'running'; started_at = $startedAt; log_path = $LogPath
    }
    Write-RunnerLog '==> consolidating backlog' 'consolidate' 'start'

    try {
        $scanReportPath = Join-Path $queueDir 'backlog-scan.json'
        $brief = Get-ConsolidateBrief -QueuePath $QueuePath -RepoRoot $RepoRoot -ScanReportPath $scanReportPath
        if ($MockOutputPath) {
            $stdout = Get-Content -LiteralPath $MockOutputPath -Raw
            $timedOut = $false
            $exitCode = 0
        } else {
            $result = Invoke-Claude $brief $TimeoutMinutes '' 0 'plan'
            Write-ProcessOutput $result
            Write-Tail $result.Stdout
            $stdout = $result.Stdout
            $timedOut = [bool]$result.TimedOut
            $exitCode = [int]$result.ExitCode
        }
        if ($timedOut) { throw "backlog-consolidate timed out after $TimeoutMinutes minutes. Log: $LogPath" }
        if ($exitCode -ne 0) { throw "backlog-consolidate failed (exit $exitCode). Log: $LogPath" }

        $validated = Read-ConsolidateProposal -Text $stdout -QueuePath $QueuePath -RepoRoot $RepoRoot

        $writtenProposal = $null
        if ($null -ne $validated.QueueProposal) {
            $writtenProposal = if ($ProposalPath) {
                $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($ProposalPath)
            } else {
                New-ProposalPath $QueuePath
            }
            $proposalDir = Split-Path -Parent $writtenProposal
            if ($proposalDir -and -not (Test-Path -LiteralPath $proposalDir)) {
                New-Item -ItemType Directory -Force -Path $proposalDir | Out-Null
            }
            Write-ProposalJson $writtenProposal $validated.QueueProposal
        }

        $report = [pscustomobject]@{
            version          = 1
            generated_at     = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
            mode             = 'consolidate'
            summary          = if ($validated.Proposal.PSObject.Properties['summary']) { [string]$validated.Proposal.summary } else { '' }
            notes            = if ($validated.Proposal.PSObject.Properties['notes']) { [string]$validated.Proposal.notes } else { '' }
            queue_path       = $QueuePath
            proposal_path    = $writtenProposal
            scan_report_path = if (Test-Path -LiteralPath $scanReportPath) { $scanReportPath } else { $null }
            deferred_actions = @($validated.DeferredActions)
            roadmap_actions  = @($validated.RoadmapActions)
            queue_operations = if ($null -ne $validated.QueueProposal) { @($validated.QueueProposal.operations) } else { @() }
        }
        Write-ConsolidateJson $ReportPath $report

        $finishedAt = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        Write-ConsolidateStatus $StatusPath @{
            state = 'done'; started_at = $startedAt; finished_at = $finishedAt; exit_code = 0
            proposal_path = $writtenProposal; report_path = $ReportPath; log_path = $LogPath
        }
        $proposalNote = if ($writtenProposal) { $writtenProposal } else { '(no queue operations proposed)' }
        Write-RunnerLog ("consolidation written: report {0}; queue proposal {1}" -f $ReportPath, $proposalNote) 'consolidate' 'done'
        [pscustomobject]@{
            ProposalPath = $writtenProposal
            ReportPath   = $ReportPath
            StatusPath   = $StatusPath
            LogPath      = $LogPath
        }
    } catch {
        $message = $_.Exception.Message
        $finishedAt = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        try {
            Write-ConsolidateStatus $StatusPath @{
                state = 'failed'; started_at = $startedAt; finished_at = $finishedAt; exit_code = 1
                log_path = $LogPath; error = $message
            }
        } catch { }
        Write-RunnerLog ("consolidation failed: {0}" -f $message) 'consolidate' 'failed'
        throw
    }
}

function Invoke-ConsolidateSelfTests {
    $testDir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-consolidate-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $testDir -Force | Out-Null
    try {
        $repo = Join-Path $testDir 'repo'
        $queueDir = Join-Path $repo '.local\queue'
        $docsDir = Join-Path $repo 'docs'
        New-Item -ItemType Directory -Path $queueDir -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $docsDir 'deferred') -Force | Out-Null
        $queuePath = Join-Path $queueDir 'tasks.json'
        Write-ProposalJson $queuePath ([pscustomobject]@{
                version = 1; tasks = @(
                    [pscustomobject]@{ id = 'open-task'; title = 'Open'; status = 'pending'; queue = 1; touches = @('sdk/') }
                )
            })
        [System.IO.File]::WriteAllText((Join-Path $docsDir 'deferred\open.md'), @"
# Deferred

### DEF-2026-12-01-alpha-issue — Alpha — open
- Function: SQLAlpha

### DEF-2026-12-01-beta-issue — Beta — open
- Function: SQLBeta
"@, [System.Text.UTF8Encoding]::new($false))
        [System.IO.File]::WriteAllText((Join-Path $docsDir 'roadmap.md'), @"
## Ledger

| Phase | Status | Branch | Deferred |
| --- | --- | --- | --- |
| 12 | in progress (`feat/x`) | `feat/x` | none |
"@, [System.Text.UTF8Encoding]::new($false))

        # --- paths ----------------------------------------------------------
        Assert-ConsolidateEqual (Get-ConsolidateDirectory $queuePath) (Join-Path $queueDir 'consolidate-reports') 'paths' 'the report directory sits beside the queue'
        Assert-ConsolidateEqual (Get-ConsolidateDefaultStatusPath $queuePath) (Join-Path $queueDir 'backlog-consolidate-status.json') 'paths' 'the status file sits beside the queue'
        Assert-ConsolidateEqual (Get-ConsolidateDefaultLogPath $queuePath) (Join-Path $queueDir 'backlog-consolidate.log') 'paths' 'the log file sits beside the queue'
        Write-Host 'PASS paths'

        # --- proposal-validation -------------------------------------------
        $good = @'
```json
{"version":1,"created_at":"2026-12-21T00:00:00Z","mode":"consolidate","summary":"ok","queue_proposal":{"version":1,"created_at":"2026-12-21T00:00:00Z","mode":"full","operations":[{"op":"update","id":"open-task","fields":{"notes":"linked"}}]},"deferred_actions":[{"op":"link","id":"DEF-2026-12-01-alpha-issue","task":"open-task","reason":"covered"},{"op":"close","id":"DEF-2026-12-01-beta-issue","archive_state":"resolved (2026-12-21)","reason":"done"}],"roadmap_actions":[{"phase":"12","status":"done","reason":"merged"}],"notes":"n"}
```
'@
        $validated = Read-ConsolidateProposal -Text $good -QueuePath $queuePath -RepoRoot $repo
        Assert-ConsolidateEqual @($validated.DeferredActions).Count 2 'proposal-validation' 'two deferred actions pass'
        Assert-ConsolidateEqual @($validated.RoadmapActions).Count 1 'proposal-validation' 'one roadmap action passes'
        Assert-ConsolidateTrue ($null -ne $validated.QueueProposal) 'proposal-validation' 'the queue proposal is validated'

        foreach ($case in @(
                @{ Name = 'no-fence'; Text = 'just prose' },
                @{ Name = 'bad-version'; Text = '```json
{"version":2,"mode":"consolidate","deferred_actions":[]}
```' },
                @{ Name = 'bad-mode'; Text = '```json
{"version":1,"mode":"full","deferred_actions":[]}
```' },
                @{ Name = 'unknown-def'; Text = '```json
{"version":1,"mode":"consolidate","deferred_actions":[{"op":"keep","id":"DEF-2026-12-01-ghost","reason":"x"}]}
```' },
                @{ Name = 'unknown-op'; Text = '```json
{"version":1,"mode":"consolidate","deferred_actions":[{"op":"delete","id":"DEF-2026-12-01-alpha-issue","reason":"x"}]}
```' },
                @{ Name = 'link-without-task'; Text = '```json
{"version":1,"mode":"consolidate","deferred_actions":[{"op":"link","id":"DEF-2026-12-01-alpha-issue","reason":"x"}]}
```' },
                @{ Name = 'bad-update-field'; Text = '```json
{"version":1,"mode":"consolidate","deferred_actions":[{"op":"update","id":"DEF-2026-12-01-alpha-issue","fields":{"status":"done"},"reason":"x"}]}
```' },
                @{ Name = 'bad-queue-proposal'; Text = '```json
{"version":1,"mode":"consolidate","queue_proposal":{"version":1,"operations":[{"op":"update","id":"open-task","fields":{"status":"done"}}]}}
```' },
                @{ Name = 'unknown-phase'; Text = '```json
{"version":1,"mode":"consolidate","roadmap_actions":[{"phase":"99","status":"done","reason":"x"}]}
```' })) {
            $threw = $false
            try { Read-ConsolidateProposal -Text $case.Text -QueuePath $queuePath -RepoRoot $repo | Out-Null } catch { $threw = $true }
            Assert-ConsolidateTrue $threw 'proposal-validation' ("a bad proposal is refused: " + $case.Name)
        }
        Write-Host 'PASS proposal-validation'

        # --- brief ----------------------------------------------------------
        $brief = Get-ConsolidateBrief -QueuePath $queuePath -RepoRoot $repo -ScanReportPath (Join-Path $queueDir 'backlog-scan.json')
        Assert-ConsolidateTrue ($brief.Contains($queuePath)) 'brief' 'the brief names the live queue'
        Assert-ConsolidateTrue ($brief.Contains('mode') -and $brief.Contains('consolidate')) 'brief' 'the brief names the schema mode'
        Write-Host 'PASS brief'

        # --- end-to-end with mock output -----------------------------------
        $mockPath = Join-Path $testDir 'mock.txt'
        [System.IO.File]::WriteAllText($mockPath, $good, [System.Text.UTF8Encoding]::new($false))
        $proposalPath = Join-Path $queueDir 'proposals\test.json'
        $reportPath = Join-Path $queueDir 'consolidate-reports\test.json'
        $statusPath = Join-Path $queueDir 'backlog-consolidate-status.json'
        $logPath = Join-Path $queueDir 'backlog-consolidate.log'
        $result = Invoke-ConsolidateMain -QueuePath $queuePath -ProposalPath $proposalPath -ReportPath $reportPath -StatusPath $statusPath -LogPath $logPath -TimeoutMinutes 1 -MockOutputPath $mockPath -RepoRoot $repo
        Assert-ConsolidateEqual $result.ProposalPath $proposalPath 'end-to-end' 'the queue proposal is written'
        Assert-ConsolidateTrue (Test-Path -LiteralPath $proposalPath) 'end-to-end' 'the queue proposal file exists'
        Assert-ConsolidateTrue (Test-Path -LiteralPath $reportPath) 'end-to-end' 'the report file exists'
        $status = Get-Content -LiteralPath $statusPath -Raw | ConvertFrom-Json
        Assert-ConsolidateEqual $status.state 'done' 'end-to-end' 'the status file records done'
        Assert-ConsolidateEqual $status.proposal_path $proposalPath 'end-to-end' 'the status file records the proposal path'
        $report = Get-Content -LiteralPath $reportPath -Raw | ConvertFrom-Json
        Assert-ConsolidateEqual @($report.deferred_actions).Count 2 'end-to-end' 'the report carries the deferred actions'
        Assert-ConsolidateEqual @($report.queue_operations).Count 1 'end-to-end' 'the report carries the queue operations'
        Write-Host 'PASS end-to-end'

        # --- failure records failed status ---------------------------------
        $badMock = Join-Path $testDir 'bad-mock.txt'
        [System.IO.File]::WriteAllText($badMock, 'no fence here', [System.Text.UTF8Encoding]::new($false))
        $threw = $false
        try {
            Invoke-ConsolidateMain -QueuePath $queuePath -ProposalPath (Join-Path $queueDir 'proposals\bad.json') -ReportPath (Join-Path $queueDir 'consolidate-reports\bad.json') -StatusPath $statusPath -LogPath $logPath -TimeoutMinutes 1 -MockOutputPath $badMock -RepoRoot $repo | Out-Null
        } catch { $threw = $true }
        Assert-ConsolidateTrue $threw 'failure-status' 'a bad agent output throws'
        $status = Get-Content -LiteralPath $statusPath -Raw | ConvertFrom-Json
        Assert-ConsolidateEqual $status.state 'failed' 'failure-status' 'the status file records failed'
        Assert-ConsolidateTrue ([bool]$status.error) 'failure-status' 'the status file records the error'
        Write-Host 'PASS failure-status'
    } finally {
        if (Test-Path -LiteralPath $testDir) { Remove-Item -Recurse -Force $testDir }
    }
    Write-Host 'all backlog-consolidate self-tests passed'
}

if ($MyInvocation.InvocationName -eq '.') { return }

if ($SelfTest) {
    try {
        Invoke-ConsolidateSelfTests
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

try {
    [void](Invoke-ConsolidateMain -QueuePath $QueuePath -ProposalPath $ProposalPath -ReportPath $ReportPath -StatusPath $StatusPath -LogPath $LogPath -TimeoutMinutes $TimeoutMinutes -MockOutputPath $MockOutputPath)
    exit 0
} catch {
    Write-Host $_.Exception.Message
    exit 1
}
