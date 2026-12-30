<#
.SYNOPSIS
Propose flex-odbc task-queue operations with a fresh queue-proposer agent.

.DESCRIPTION
Proposal-only: this script reads the live queue, runs one `claude -p` process
that reads the queue proposer agent brief and follows it, then reads the
proposal JSON the agent prints as its final answer (inside one ```json fenced
block). It validates that JSON through the same shape and feeder-mode
validation, writes the proposal file itself, and prints its path. The agent is
told not to write any file, so the wrapper owns the write under `proposals/`.
The brief resolves to `.claude/agents/queue-proposer.md` when it exists, else
the pre-rename `.claude/agents/queue-planner.md`; the run fails fast before any
side effect when neither exists. It never writes `tasks.json` and never takes
the queue lock. The run fails with a clear error naming the log when no fenced
JSON proposal appears on stdout. Apply the proposal with
`scripts/queue-control.ps1 -ApplyProposal`.

A missing queue file is an empty task list. The proposal directory is
`proposals/` beside the queue (normally `.local/queue/proposals/`).

Proposal schema:

  {"version":1,"created_at":"<ISO-8601 Z>","mode":"full"|"adds",
   "operations":[
     {"op":"add","task":{...}},
     {"op":"update","id":"<id>","fields":{...}},
     {"op":"remove","id":"<id>"}
   ]}

`add` carries one task record, `update` carries an id and planning fields,
and `remove` carries an id. In adds-only mode (`-AddsOnly`) the agent emits
`add` operations only and `mode` is `adds`.

Feeder mode (`-Lane 1|2` with `-Count <n>`, default `2`) implies `-AddsOnly`,
briefs the agent to top up only that lane with at most `-Count` add
operations, and refuses a proposal that names another lane, carries an update
or a remove, or exceeds the add bound. `scripts/queue-monitor.ps1` runs it this
way.

`-StrategyPath <path>` reads an operator refill strategy file (trimmed, capped
at 4000 characters) and inserts it into the prompt as an advisory section; the
lane, count, schema, and safety rules still bind. A missing or blank file adds
no section. `-StrategyText <text>` supplies the same strategy directly as a
prompt string and takes precedence over `-StrategyPath`. The `proposal written`
line names `strategy <hash>` (first 8 hex characters of the SHA-256 of the full
trimmed text) or `strategy none`.

.EXAMPLE
.\scripts\queue-proposer.ps1
.\scripts\queue-proposer.ps1 -QueuePath '.\.local\queue\tasks.json'
.\scripts\queue-proposer.ps1 -AddsOnly
.\scripts\queue-proposer.ps1 -Lane 2 -Count 2
.\scripts\queue-proposer.ps1 -SelfTest
#>
[CmdletBinding()]
param(
    [string]$QueuePath = (Join-Path (Split-Path -Parent $PSScriptRoot) '.local\queue\tasks.json'),
    [string]$ClaudePath = '',
    [switch]$AddsOnly,
    [int]$Lane = 0,
    [int]$Count = 2,
    [string]$ProposalPath = '',
    [string]$StrategyPath = '',
    [string]$StrategyText = '',
    [switch]$SelfTest
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

# Dot-sourcing the runner rebinds same-named variables from its own param
# block, so keep our own bound values first and restore them afterwards.
$proposerQueuePath = $QueuePath
$proposerClaudePath = $ClaudePath
$proposerAddsOnly = [bool]$AddsOnly
$proposerLane = $Lane
$proposerCount = $Count
$proposerCountSet = $PSBoundParameters.ContainsKey('Count')
$proposerProposalPath = $ProposalPath
$proposerStrategyPath = $StrategyPath
$proposerStrategyText = $StrategyText
$proposerSelfTest = [bool]$SelfTest

# Load the queue and IPC helpers from the runner. Its main entrypoint does not
# run when the file is dot-sourced.
. (Join-Path $PSScriptRoot 'queue-runner.ps1')

$QueuePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($proposerQueuePath)
$script:RepoRoot = (Resolve-Path -LiteralPath (Split-Path -Parent $PSScriptRoot)).Path
$script:ClaudePath = $proposerClaudePath
$AddsOnly = $proposerAddsOnly
$Lane = $proposerLane
$Count = $proposerCount
$ProposalPath = $proposerProposalPath
$StrategyPath = $proposerStrategyPath
$StrategyText = $proposerStrategyText
$SelfTest = $proposerSelfTest

if ($Lane -notin 0, 1, 2) {
    throw "-Lane must be 1 or 2 (got '$Lane')."
}
if ($proposerCountSet -and $Lane -eq 0) {
    throw '-Count requires -Lane 1 or 2.'
}
$script:FeederMode = $Lane -ne 0
if ($script:FeederMode) {
    if ($Count -lt 1) { throw "-Count must be at least 1 (got '$Count')." }
    $AddsOnly = $true
}

$script:ProposalUpdateFields = @(
    'title', 'goal', 'phase', 'reference_url', 'spec', 'branch',
    'depends_on', 'queue', 'touches', 'closes', 'notes'
)
$script:ProposerStrategyMaxChars = 4000

function Get-ProposalDirectory([string]$Path) {
    Join-Path (Split-Path -Parent $Path) 'proposals'
}

function New-ProposalPath([string]$Path) {
    $directory = Get-ProposalDirectory $Path
    $stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
    $candidate = Join-Path $directory ("{0}.json" -f $stamp)
    $suffix = 1
    while (Test-Path -LiteralPath $candidate) {
        $candidate = Join-Path $directory ("{0}-{1}.json" -f $stamp, $suffix)
        $suffix++
    }
    $candidate
}

# Resolve the agent brief the proposer hands to `claude -p`. The post-rename
# queue-proposer.md wins; the pre-rename queue-planner.md is the fallback so the
# proposer keeps working until docs/agent-changes/queue-proposer-agent.md is
# applied. Missing both is a fail-fast error naming every candidate.
function Resolve-ProposerBriefPath([string]$AgentDirectory) {
    $proposer = Join-Path $AgentDirectory 'queue-proposer.md'
    if (Test-Path -LiteralPath $proposer -PathType Leaf) {
        return (Resolve-Path -LiteralPath $proposer).Path
    }
    $planner = Join-Path $AgentDirectory 'queue-planner.md'
    if (Test-Path -LiteralPath $planner -PathType Leaf) {
        return (Resolve-Path -LiteralPath $planner).Path
    }
    throw ("No queue proposer agent brief found. Expected '{0}' (post-rename) or '{1}' (pre-rename); apply docs/agent-changes/queue-proposer-agent.md or restore the planner brief." -f `
            $proposer, $planner)
}

# Read the live queue without holding the lock and without writing anything.
function Read-LiveQueue([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return @() }
    $queue = Get-Content -Raw -LiteralPath $Path | ConvertFrom-Json
    if ($null -eq $queue -or $null -eq $queue.tasks) { return @() }
    @($queue.tasks)
}

function Assert-ProposalTrue {
    param([bool]$Condition, [string]$Case, [string]$Detail)
    if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
}

function Assert-ProposalEqual {
    param($Actual, $Expected, [string]$Case, [string]$Detail)
    if ($Actual -ne $Expected) {
        throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
    }
}

function Write-ProposalJson([string]$Path, $Value) {
    [System.IO.File]::WriteAllText($Path, ($Value | ConvertTo-Json -Depth 20), [System.Text.UTF8Encoding]::new($false))
}

# The raw content of the LAST fenced code block that parses as a JSON object, or
# $null. A fence opens on a ``` line (optionally tagged `json` or another word)
# and closes on the next ``` line. Scanning from the last fence backward lets
# prose and example fences before the real proposal lose to it.
function Get-ProposalJsonFromOutput([string]$Text) {
    if (-not $Text) { return $null }
    $blocks = [System.Collections.Generic.List[string]]::new()
    $buffer = [System.Collections.Generic.List[string]]::new()
    $inFence = $false
    foreach ($line in ($Text -split "\r?\n")) {
        if (-not $inFence -and $line -match '^\s*```') {
            $inFence = $true
            $buffer.Clear()
            continue
        }
        if ($inFence -and $line -match '^\s*```\s*$') {
            $inFence = $false
            $blocks.Add(($buffer -join "`n"))
            continue
        }
        if ($inFence) { $buffer.Add($line) }
    }
    for ($i = $blocks.Count - 1; $i -ge 0; $i--) {
        $content = $blocks[$i]
        if (-not $content) { continue }
        $json = Get-JsonObjectFromText $content
        if (-not $json) { continue }
        try { $parsed = $json | ConvertFrom-Json } catch { continue }
        if ($null -eq $parsed -or $parsed -is [array] -or $parsed -isnot [pscustomobject]) { continue }
        return $content
    }
    return $null
}

# Validate the proposal shape and return its operations. `-AddsOnlyMode` refuses
# every operation that is not an add. Feeder mode adds two rules: every add
# names the feeder's lane, and the proposal carries at most MaxAdds adds. Branch
# and touches are warned about by the caller; lane and structure are errors.
function Read-ProposalFile([string]$Path, [bool]$AddsOnlyMode = $false, [int]$FeederLane = 0, [int]$MaxAdds = 0) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "Proposal not found: $Path" }
    try {
        $proposal = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
    } catch {
        throw "Could not read proposal JSON from '$Path': $($_.Exception.Message)"
    }
    if ($null -eq $proposal -or $proposal -is [array]) {
        throw 'Proposal must be one JSON object.'
    }
    if (-not $proposal.PSObject.Properties['version']) {
        throw 'Proposal has no version.'
    }
    if ([int]$proposal.version -ne 1) {
        throw "Proposal version must be 1 (got '$($proposal.version)')."
    }
    if (-not $proposal.PSObject.Properties['operations']) {
        throw 'Proposal has no operations array.'
    }
    $operations = @($proposal.operations)
    $index = 0
    foreach ($op in $operations) {
        $index++
        if ($null -eq $op -or $op -is [array] -or $op -isnot [pscustomobject]) {
            throw "Operation $index is not an object."
        }
        $kind = if ($op.PSObject.Properties['op']) { [string]$op.op } else { '' }
        if ($kind -notin @('add', 'update', 'remove')) {
            throw "Operation $index has unknown op '$kind'."
        }
        if ($AddsOnlyMode -and $kind -ne 'add') {
            throw "Adds-only mode refuses operation $index ('$kind'); the proposal must contain add operations only."
        }
        if ($kind -eq 'add') {
            $task = $op.task
            if ($null -eq $task -or $task -is [array] -or $task -isnot [pscustomobject]) {
                throw "Operation $index (add) has no task object."
            }
            $id = if ($task.PSObject.Properties['id']) { [string]$task.id } else { '' }
            if (-not $id) { throw "Operation $index (add) task record has no id." }
            [void](Get-TaskLane $task)
            $status = if ($task.PSObject.Properties['status']) { [string]$task.status } else { 'pending' }
            if ($status -ne 'pending') {
                throw "Operation $index (add) adds a pending task (got '$status')."
            }
        } elseif ($kind -eq 'update') {
            $id = if ($op.PSObject.Properties['id']) { [string]$op.id } else { '' }
            if (-not $id) { throw "Operation $index (update) has no id." }
            $fields = $op.fields
            if ($null -eq $fields -or $fields -is [array] -or $fields -isnot [pscustomobject]) {
                throw "Operation $index (update) has no fields object."
            }
            foreach ($name in @($fields.PSObject.Properties.Name)) {
                if ($name -notin $script:ProposalUpdateFields) {
                    throw "Operation $index (update) names field '$name', which is not a planning field."
                }
            }
        } else {
            $id = if ($op.PSObject.Properties['id']) { [string]$op.id } else { '' }
            if (-not $id) { throw "Operation $index (remove) has no id." }
        }
    }
    if ($FeederLane -ne 0) {
        $adds = @($operations | Where-Object { $_.op -eq 'add' })
        foreach ($add in $adds) {
            $addLane = Get-TaskLane $add.task
            if ($addLane -ne $FeederLane) {
                throw ("Feeder mode for lane {0} refuses task '{1}' on lane {2}." -f `
                        $FeederLane, $add.task.id, $addLane)
            }
        }
        if ($MaxAdds -gt 0 -and $adds.Count -gt $MaxAdds) {
            throw ("Feeder mode for lane {0} accepts at most {1} add operation(s) (got {2})." -f `
                    $FeederLane, $MaxAdds, $adds.Count)
        }
    }
    [pscustomobject]@{ Proposal = $proposal; Operations = $operations }
}

function Invoke-ProposerSelfTests {
    $testDir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-proposer-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $testDir -Force | Out-Null
    try {
        # --- proposal-path --------------------------------------------------
        $queuePath = Join-Path $testDir '.local\queue\tasks.json'
        $expected = Join-Path (Join-Path $testDir '.local\queue') 'proposals'
        Assert-ProposalEqual (Get-ProposalDirectory $queuePath) $expected 'proposal-path' 'the proposal directory sits beside the queue'
        $candidate = New-ProposalPath $queuePath
        Assert-ProposalTrue ($candidate.StartsWith($expected, [StringComparison]::OrdinalIgnoreCase)) 'proposal-path' 'the proposal path is under the proposal directory'
        Assert-ProposalTrue ($candidate.EndsWith('.json', [StringComparison]::OrdinalIgnoreCase)) 'proposal-path' 'the proposal path is a JSON file'
        Write-Host 'PASS proposal-path'

        # --- brief-resolution ----------------------------------------------
        $agentRoot = Join-Path $testDir 'agents'
        $plannerOnly = Join-Path $agentRoot 'planner-only'
        $bothPresent = Join-Path $agentRoot 'both'
        $proposerOnly = Join-Path $agentRoot 'proposer-only'
        $neitherPresent = Join-Path $agentRoot 'neither'
        foreach ($dir in @($plannerOnly, $bothPresent, $proposerOnly, $neitherPresent)) {
            New-Item -ItemType Directory -Path $dir -Force | Out-Null
        }
        New-Item -ItemType File -Path (Join-Path $plannerOnly 'queue-planner.md') -Force | Out-Null
        New-Item -ItemType File -Path (Join-Path $bothPresent 'queue-planner.md') -Force | Out-Null
        New-Item -ItemType File -Path (Join-Path $bothPresent 'queue-proposer.md') -Force | Out-Null
        New-Item -ItemType File -Path (Join-Path $proposerOnly 'queue-proposer.md') -Force | Out-Null
        $resolved = Resolve-ProposerBriefPath $plannerOnly
        Assert-ProposalEqual ([System.IO.Path]::GetFileName($resolved)) 'queue-planner.md' 'brief-resolution' 'the pre-rename planner brief resolves when it is the only candidate'
        Assert-ProposalTrue ([System.IO.Path]::IsPathRooted($resolved)) 'brief-resolution' 'the resolved brief path is absolute'
        $resolved = Resolve-ProposerBriefPath $bothPresent
        Assert-ProposalEqual ([System.IO.Path]::GetFileName($resolved)) 'queue-proposer.md' 'brief-resolution' 'the post-rename proposer brief wins when both exist'
        $resolved = Resolve-ProposerBriefPath $proposerOnly
        Assert-ProposalEqual ([System.IO.Path]::GetFileName($resolved)) 'queue-proposer.md' 'brief-resolution' 'the post-rename proposer brief resolves alone'
        $threw = $false
        try { Resolve-ProposerBriefPath $neitherPresent | Out-Null } catch { $threw = $true }
        Assert-ProposalTrue $threw 'brief-resolution' 'a missing brief throws'
        Write-Host 'PASS brief-resolution'

        # --- strategy --------------------------------------------------------
        $strategyMissing = Join-Path $testDir 'no-strategy.md'
        Assert-ProposalTrue ($null -eq (Read-ProposerStrategy $strategyMissing)) 'strategy' 'a missing strategy file reads as none'
        Assert-ProposalTrue ($null -eq (Read-ProposerStrategy '')) 'strategy' 'an empty strategy path reads as none'
        $strategyBlank = Join-Path $testDir 'blank-strategy.md'
        Set-Content -LiteralPath $strategyBlank -Value "  `n`t`n" -Encoding utf8NoBOM -NoNewline
        Assert-ProposalTrue ($null -eq (Read-ProposerStrategy $strategyBlank)) 'strategy' 'a blank strategy file reads as none'
        $strategyFile = Join-Path $testDir 'refill-strategy.md'
        Set-Content -LiteralPath $strategyFile -Value "Prefer docs tasks.`nAvoid touching sdk/." -Encoding utf8NoBOM
        $strategy = Read-ProposerStrategy $strategyFile
        Assert-ProposalTrue ($null -ne $strategy) 'strategy' 'a strategy file reads'
        Assert-ProposalEqual $strategy.Text "Prefer docs tasks.`nAvoid touching sdk/." 'strategy' 'the strategy text is trimmed'
        Assert-ProposalTrue (-not $strategy.Truncated) 'strategy' 'a short strategy is not truncated'
        Assert-ProposalEqual $strategy.Hash (Get-TextShortHash $strategy.Text) 'strategy' 'the hash covers the strategy text'
        $section = Get-ProposerStrategySection $strategy $strategyFile
        Assert-ProposalTrue ($section -match 'Operator refill strategy') 'strategy' 'the prompt section names the strategy'
        Assert-ProposalTrue ($section -match 'Prefer docs tasks') 'strategy' 'the prompt section carries the strategy text'
        Assert-ProposalTrue ($section -match [regex]::Escape($strategyFile)) 'strategy' 'the prompt section names the strategy file'
        Assert-ProposalEqual (Get-ProposerStrategySection $null $strategyFile) '' 'strategy' 'no strategy yields no prompt section'
        $longFile = Join-Path $testDir 'long-strategy.md'
        $longText = 'x' * ($script:ProposerStrategyMaxChars + 50)
        Set-Content -LiteralPath $longFile -Value $longText -Encoding utf8NoBOM -NoNewline
        $long = Read-ProposerStrategy $longFile
        Assert-ProposalTrue $long.Truncated 'strategy' 'a strategy over the cap is truncated'
        Assert-ProposalEqual $long.Text.Length $script:ProposerStrategyMaxChars 'strategy' 'the truncated strategy stops at the cap'
        Assert-ProposalEqual $long.Hash (Get-TextShortHash $longText) 'strategy' 'the hash covers the full strategy text'
        Assert-ProposalTrue ((Get-ProposerStrategySection $long $longFile) -match '\(truncated\)') 'strategy' 'the prompt section marks a truncated strategy'
        Assert-ProposalTrue ($null -eq (Read-ProposerStrategyText '')) 'strategy' 'an empty strategy text reads as none'
        Assert-ProposalTrue ($null -eq (Read-ProposerStrategyText "  `n`t")) 'strategy' 'a blank strategy text reads as none'
        $textStrategy = Read-ProposerStrategyText "  Prefer docs tasks.`nAvoid sdk/.  "
        Assert-ProposalTrue ($null -ne $textStrategy) 'strategy' 'a strategy text reads'
        Assert-ProposalEqual $textStrategy.Text "Prefer docs tasks.`nAvoid sdk/." 'strategy' 'the strategy text is trimmed'
        Assert-ProposalEqual $textStrategy.Hash (Get-TextShortHash $textStrategy.Text) 'strategy' 'the text hash covers the strategy text'
        $textSection = Get-ProposerStrategySection $textStrategy 'the operator strategy text'
        Assert-ProposalTrue ($textSection -match 'from the operator strategy text') 'strategy' 'the prompt section names the text source'
        Assert-ProposalTrue ($textSection -match 'Prefer docs tasks') 'strategy' 'the text prompt section carries the strategy text'
        $both = Resolve-ProposerStrategy 'Prefer docs tasks.' $strategyFile
        Assert-ProposalEqual $both.Strategy.Text 'Prefer docs tasks.' 'strategy' '-StrategyText wins over -StrategyPath'
        Assert-ProposalEqual $both.Source 'the operator strategy text' 'strategy' 'the text source wins over the path'
        $pathOnly = Resolve-ProposerStrategy '' $strategyFile
        Assert-ProposalEqual $pathOnly.Strategy.Text "Prefer docs tasks.`nAvoid touching sdk/." 'strategy' 'a path alone reads the file'
        Assert-ProposalEqual $pathOnly.Source $strategyFile 'strategy' 'a path alone names the file'
        $neither = Resolve-ProposerStrategy '' ''
        Assert-ProposalTrue ($null -eq $neither.Strategy) 'strategy' 'no text and no path reads as none'
        Assert-ProposalEqual $neither.Source '' 'strategy' 'no text and no path has no source'
        $longTextStrategy = Read-ProposerStrategyText $longText
        Assert-ProposalTrue $longTextStrategy.Truncated 'strategy' 'a strategy text over the cap is truncated'
        Assert-ProposalEqual $longTextStrategy.Text.Length $script:ProposerStrategyMaxChars 'strategy' 'the truncated strategy text stops at the cap'
        Assert-ProposalEqual $longTextStrategy.Hash (Get-TextShortHash $longText) 'strategy' 'the text hash covers the full strategy text'
        Write-Host 'PASS strategy'

        # --- shape-validation ----------------------------------------------
        $goodPath = Join-Path $testDir 'good.json'
        Write-ProposalJson $goodPath ([pscustomobject]@{
                version = 1; created_at = '2026-12-12T00:00:00Z'; mode = 'full'; operations = @(
                    [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'a'; title = 'A'; branch = 'feat/a'; queue = 1; touches = @('sdk/') } },
                    [pscustomobject]@{ op = 'update'; id = 'b'; fields = [pscustomobject]@{ title = 'B'; queue = 2 } },
                    [pscustomobject]@{ op = 'remove'; id = 'c' }
                )
            })
        $validated = Read-ProposalFile $goodPath $false
        Assert-ProposalEqual (@($validated.Operations).Count) 3 'shape-validation' 'all three operations pass'
        foreach ($case in @(
                @{ Name = 'missing-operations'; Body = [pscustomobject]@{ version = 1 } },
                @{ Name = 'unknown-op'; Body = [pscustomobject]@{ version = 1; operations = @([pscustomobject]@{ op = 'merge' }) } },
                @{ Name = 'bad-lane'; Body = [pscustomobject]@{ version = 1; operations = @([pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'x'; queue = 3 } }) } },
                @{ Name = 'disallowed-update-field'; Body = [pscustomobject]@{ version = 1; operations = @([pscustomobject]@{ op = 'update'; id = 'x'; fields = [pscustomobject]@{ status = 'done' } }) } })) {
            $badPath = Join-Path $testDir ("bad-$($case.Name).json")
            Write-ProposalJson $badPath $case.Body
            $threw = $false
            try { Read-ProposalFile $badPath $false | Out-Null } catch { $threw = $true }
            Assert-ProposalTrue $threw 'shape-validation' ("a bad proposal is refused: " + $case.Name)
        }
        Write-Host 'PASS shape-validation'

        # --- adds-only ------------------------------------------------------
        $addsPath = Join-Path $testDir 'adds.json'
        Write-ProposalJson $addsPath ([pscustomobject]@{
                version = 1; created_at = '2026-12-12T00:00:00Z'; mode = 'adds'; operations = @(
                    [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'a'; title = 'A'; queue = 1; touches = @('sdk/') } }
                )
            })
        $validated = Read-ProposalFile $addsPath $true
        Assert-ProposalEqual (@($validated.Operations).Count) 1 'adds-only' 'an add-only proposal passes in adds-only mode'
        $threw = $false
        try { Read-ProposalFile $goodPath $true | Out-Null } catch { $threw = $true }
        Assert-ProposalTrue $threw 'adds-only' 'a non-add operation is refused in adds-only mode'
        Write-Host 'PASS adds-only'

        # --- feeder-mode -----------------------------------------------------
        $feederPath = Join-Path $testDir 'feeder.json'
        Write-ProposalJson $feederPath ([pscustomobject]@{
                version = 1; created_at = '2026-12-12T00:00:00Z'; mode = 'adds'; operations = @(
                    [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'f1'; title = 'F1'; queue = 2; touches = @('sdk/') } },
                    [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'f2'; title = 'F2'; queue = 2; touches = @('docs/') } }
                )
            })
        $validated = Read-ProposalFile $feederPath $true 2 2
        Assert-ProposalEqual (@($validated.Operations).Count) 2 'feeder-mode' 'two lane-2 adds fit the feeder bound'
        foreach ($case in @(
                @{ Name = 'wrong-lane'; Lane = 1; Max = 2; Operations = @(
                        [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'w'; title = 'W'; queue = 2 } }
                    ) },
                @{ Name = 'too-many'; Lane = 2; Max = 2; Operations = @(
                        [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'm1'; title = 'M1'; queue = 2 } },
                        [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'm2'; title = 'M2'; queue = 2 } },
                        [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'm3'; title = 'M3'; queue = 2 } }
                    ) },
                @{ Name = 'update'; Lane = 2; Max = 2; Operations = @(
                        [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'u1'; title = 'U1'; queue = 2 } },
                        [pscustomobject]@{ op = 'update'; id = 'u1'; fields = [pscustomobject]@{ title = 'U2' } }
                    ) },
                @{ Name = 'remove'; Lane = 2; Max = 2; Operations = @(
                        [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'r1'; title = 'R1'; queue = 2 } },
                        [pscustomobject]@{ op = 'remove'; id = 'r1' }
                    ) })) {
            $badPath = Join-Path $testDir ("feeder-$($case.Name).json")
            Write-ProposalJson $badPath ([pscustomobject]@{
                    version = 1; created_at = '2026-12-12T00:00:00Z'; mode = 'adds'; operations = $case.Operations
                })
            $threw = $false
            try { Read-ProposalFile $badPath $true $case.Lane $case.Max | Out-Null } catch { $threw = $true }
            Assert-ProposalTrue $threw 'feeder-mode' ("feeder mode refuses: " + $case.Name)
        }
        Write-Host 'PASS feeder-mode'

        # --- live-queue-read-only ------------------------------------------
        $livePath = Join-Path $testDir 'live.json'
        Write-ProposalJson $livePath ([pscustomobject]@{
                version = 1; tasks = @(
                    [pscustomobject]@{ id = 'live'; title = 'live'; status = 'pending'; stage = 'new'; attempts = 0; queue = 1 }
                )
            })
        $before = [System.IO.File]::ReadAllBytes($livePath)
        $tasks = @(Read-LiveQueue $livePath)
        Assert-ProposalEqual $tasks.Count 1 'live-queue-read-only' 'the live queue is read'
        $after = [System.IO.File]::ReadAllBytes($livePath)
        Assert-ProposalTrue ($before.Length -eq $after.Length) 'live-queue-read-only' 'the live queue keeps its length'
        for ($i = 0; $i -lt $before.Length; $i++) {
            if ($before[$i] -ne $after[$i]) { throw 'FAIL live-queue-read-only: the live queue changed' }
        }
        $missing = @(Read-LiveQueue (Join-Path $testDir 'missing.json'))
        Assert-ProposalEqual $missing.Count 0 'live-queue-read-only' 'a missing queue is an empty task list'
        Assert-ProposalTrue (-not (Test-Path -LiteralPath (Join-Path $testDir 'missing.json'))) 'live-queue-read-only' 'a missing queue is not created'
        Write-Host 'PASS live-queue-read-only'

        # --- proposal-extraction -------------------------------------------
        $proseJson = @'
Prose before the proposal.
```json
{"version":1,"created_at":"2026-12-12T00:00:00Z","mode":"adds","operations":[{"op":"add","task":{"id":"x","title":"X","queue":1}}]}
```
Prose after it.
'@
        $extracted = Get-ProposalJsonFromOutput $proseJson
        Assert-ProposalTrue ($null -ne $extracted) 'proposal-extraction' 'a fenced JSON block is extracted from surrounding prose'
        Assert-ProposalEqual (@(($extracted | ConvertFrom-Json).operations).Count) 1 'proposal-extraction' 'the extracted block parses to the proposal'

        $multiFence = @'
```json
{"version":1,"operations":[{"op":"remove","id":"first"}]}
```
```json
{"version":1,"operations":[{"op":"add","task":{"id":"last"}},{"op":"add","task":{"id":"last2"}}]}
```
'@
        $extracted = Get-ProposalJsonFromOutput $multiFence
        Assert-ProposalEqual (@((($extracted | ConvertFrom-Json)).operations).Count) 2 'proposal-extraction' 'the last fenced block wins over an earlier one'

        Assert-ProposalTrue ($null -eq (Get-ProposalJsonFromOutput 'no fence, just prose')) 'proposal-extraction' 'prose with no fence returns null'

        $invalidFence = @'
```json
{not valid json}
```
'@
        Assert-ProposalTrue ($null -eq (Get-ProposalJsonFromOutput $invalidFence)) 'proposal-extraction' 'a fence that is not valid JSON returns null'

        $sampleThenProposal = @'
```text
example sample text, not a proposal
```
```json
{"version":1,"operations":[]}
```
'@
        $extracted = Get-ProposalJsonFromOutput $sampleThenProposal
        Assert-ProposalTrue ($null -ne $extracted) 'proposal-extraction' 'a non-JSON sample fence before the proposal is skipped'
        Assert-ProposalEqual (@((($extracted | ConvertFrom-Json)).operations).Count) 0 'proposal-extraction' 'the trailing proposal block is chosen'
        Write-Host 'PASS proposal-extraction'
    } finally {
        if (Test-Path -LiteralPath $testDir) { Remove-Item -Recurse -Force $testDir }
    }
    Write-Host 'all queue-proposer self-tests passed'
}

# Read the operator refill strategy file. Returns $null when the path is empty,
# missing, or blank; otherwise the trimmed text, a short hash of the full text
# for logging, and whether the prompt text was truncated to the cap.
function Read-ProposerStrategy([string]$Path) {
    if (-not $Path) { return $null }
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
    $full = ([System.IO.File]::ReadAllText($Path)).Trim()
    if (-not $full) { return $null }
    New-ProposerStrategy $full
}

# Build the strategy object from the full trimmed text: the prompt text capped
# at the limit, a short hash of the full text, and whether it was truncated.
function New-ProposerStrategy([string]$Full) {
    $text = $Full
    $truncated = $false
    if ($text.Length -gt $script:ProposerStrategyMaxChars) {
        $text = $text.Substring(0, $script:ProposerStrategyMaxChars).TrimEnd()
        $truncated = $true
    }
    [pscustomobject]@{
        Text = $text
        Hash = (Get-TextShortHash $Full)
        Truncated = $truncated
    }
}

# Read the operator refill strategy supplied directly as a prompt string.
# Returns $null when the text is blank.
function Read-ProposerStrategyText([string]$Text) {
    if (-not $Text) { return $null }
    $full = $Text.Trim()
    if (-not $full) { return $null }
    New-ProposerStrategy $full
}

# Resolve the strategy from -StrategyText or -StrategyPath. A non-empty
# -StrategyText takes precedence over -StrategyPath. Returns the strategy
# object (or $null) and the source label for the prompt section.
function Resolve-ProposerStrategy([string]$Text, [string]$Path) {
    if ($Text) {
        return [pscustomobject]@{
            Strategy = (Read-ProposerStrategyText $Text)
            Source = 'the operator strategy text'
        }
    }
    if ($Path) {
        $resolvedPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
        return [pscustomobject]@{
            Strategy = (Read-ProposerStrategy $resolvedPath)
            Source = $resolvedPath
        }
    }
    [pscustomobject]@{ Strategy = $null; Source = '' }
}

# The prompt section that carries the operator refill strategy, or '' when no
# strategy applies. The strategy is advisory: the lane, count, schema, and
# safety rules in the rest of the brief still bind.
function Get-ProposerStrategySection($Strategy, [string]$Source) {
    if (-not $Strategy) { return '' }
    $note = if ($Strategy.Truncated) { ' (truncated)' } else { '' }
    @"
Operator refill strategy (from $Source$note; follow it when choosing which tasks to add, within the lane, count, schema, and safety rules above):
$($Strategy.Text)
"@
}

function Invoke-ProposerMain {
    $agentDirectory = Join-Path $script:RepoRoot '.claude\agents'
    $briefFile = Resolve-ProposerBriefPath $agentDirectory
    $briefRelative = ([System.IO.Path]::GetRelativePath($script:RepoRoot, $briefFile)) -replace '\\', '/'
    $proposalPath = if ($ProposalPath) {
        $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($ProposalPath)
    } else {
        New-ProposalPath $QueuePath
    }
    $proposalDirectory = Split-Path -Parent $proposalPath
    if ($proposalDirectory -and -not (Test-Path -LiteralPath $proposalDirectory)) {
        New-Item -ItemType Directory -Force -Path $proposalDirectory | Out-Null
    }
    Ensure-LogDirectory
    $script:LogPath = Join-Path (Get-LogDirectory) ("propose-{0}.log" -f (Get-Date).ToString('yyyyMMdd-HHmmss'))

    $liveCount = @(Read-LiveQueue $QueuePath).Count
    $modeLine = if ($AddsOnly) {
        'Mode: set "mode": "adds" and emit add operations only.'
    } else {
        'Mode: set "mode": "full"; emit add, update, and remove operations as the live queue requires.'
    }
    $laneLine = if ($script:FeederMode) {
        "Feeder top-up: emit at most $Count add operation(s), every add with `"queue`": $Lane, and no update or remove operation. A proposal that names another lane is refused."
    } else {
        ''
    }
    $resolved = Resolve-ProposerStrategy $StrategyText $StrategyPath
    $strategy = $resolved.Strategy
    $strategyLine = Get-ProposerStrategySection $strategy $resolved.Source
    $timeout = 20
    $timeLine = "Time limit: $timeout minutes. Do not search for the best possible proposal; emit the best valid proposal you can within the limit. If no item qualifies, emit an empty operations list."
    $brief = @"
Read $briefRelative and follow it exactly.
Read the live queue at $QueuePath read-only. It currently holds $liveCount task(s).
$modeLine
$laneLine
$strategyLine
$timeLine
"@
    Write-RunnerLog '==> proposing'
    $result = Invoke-Claude $brief $timeout
    Write-ProcessOutput $result
    Write-Tail $result.Stdout
    if ($result.TimedOut) { throw "queue-proposer timed out after $timeout minutes. Log: $script:LogPath" }
    if ($result.ExitCode -ne 0) { throw "queue-proposer failed (exit $($result.ExitCode)). Log: $script:LogPath" }
    $extracted = Get-ProposalJsonFromOutput $result.Stdout
    if (-not $extracted) {
        throw "queue-proposer produced no fenced proposal JSON on stdout. Log: $script:LogPath"
    }
    # Validate before writing the final proposal so a refused proposal never
    # lingers in proposals/.
    $tempPath = [System.IO.Path]::GetTempFileName()
    try {
        Set-Content -LiteralPath $tempPath -Value $extracted -Encoding utf8NoBOM -NoNewline
        $validated = Read-ProposalFile $tempPath $AddsOnly $Lane $Count
    } finally {
        if (Test-Path -LiteralPath $tempPath) { Remove-Item -LiteralPath $tempPath -Force }
    }
    Set-Content -LiteralPath $proposalPath -Value $extracted -Encoding utf8NoBOM -NoNewline
    $operations = @($validated.Operations)
    $adds = @($operations | Where-Object { $_.op -eq 'add' })
    $bad = @($adds | Where-Object { $_.task.branch -and (Get-TaskBranchError ([string]$_.task.branch)) })
    if ($bad) {
        Write-Warning "Proposal emitted branches that are neither feat/ nor fix/: $($bad.task.id -join ', ')"
    }
    $untouched = @($adds | Where-Object { @(Get-TaskTouches $_.task).Count -eq 0 })
    if ($untouched) {
        Write-Warning "Proposal emitted tasks without touches (they will not be rebalanced): $($untouched.task.id -join ', ')"
    }
    $updateCount = @($operations | Where-Object { $_.op -eq 'update' }).Count
    $removeCount = @($operations | Where-Object { $_.op -eq 'remove' }).Count
    $strategyNote = if ($strategy) { 'strategy {0}' -f $strategy.Hash } elseif ($StrategyPath -or $StrategyText) { 'strategy none' } else { '' }
    $strategySuffix = if ($strategyNote) { "; $strategyNote" } else { '' }
    Write-Stamped ("proposal written: {0} ({1} add, {2} update, {3} remove; log: {4}{5})" -f `
            $proposalPath, $adds.Count, $updateCount, $removeCount, $script:LogPath, $strategySuffix)
}

if ($MyInvocation.InvocationName -eq '.') { return }

if ($SelfTest) {
    try {
        Invoke-ProposerSelfTests
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

try {
    Invoke-ProposerMain
    exit 0
} catch {
    Write-Host $_.Exception.Message
    exit 1
}
