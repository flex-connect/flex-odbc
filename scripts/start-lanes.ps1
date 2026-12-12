#requires -Version 7
<#
.SYNOPSIS
Start one or two flex-odbc queue lanes, each in its own standalone console
window.

.DESCRIPTION
A lane started as a Claude Code background shell is tracked by the harness:
its memory-pressure reaper can stop the runner and the in-flight `claude -p`
architect with it, even when physical memory is not exhausted, leaving the
task claimed. This launcher starts each lane the supported way instead: a
detached `pwsh` (or Windows Terminal) window, from the primary checkout, with
no job, runspace, or tracked background shell. Each window runs
`queue-runner.ps1 -QueueNumber <N> -QueuePath <absolute queue path>` with
`-NoExit`, so the lane output stays readable after it drains.

The script refuses to run while `$env:CLAUDECODE` is set, because a window
started from a Claude Code tool shell is still inside that session. Run it
from a normal terminal, or pass `-Force` for scripted use.

The queue file must already exist; run `/queue init`, which proposes with
`scripts/queue-proposer.ps1` and applies the proposal with
`scripts/queue-control.ps1 -ApplyProposal`.

.PARAMETER Lane
Lane numbers to start: 1, 2, or both. Defaults to both.

.PARAMETER QueuePath
Absolute path to the shared queue file. Defaults to the primary checkout's
`target\queue\tasks.json`. Every lane and every `-Checkpoint` must see the
same absolute path, so a relative path is rejected.

.PARAMETER WindowsTerminal
Open each lane in a `wt.exe -w new` tab that runs the same `pwsh` lane command,
instead of a plain `pwsh` window.

.PARAMETER Force
Override the Claude Code session check.

.PARAMETER SelfTest
Run the deterministic self-tests for the lane plans. Starts no lane process.

.EXAMPLE
.\scripts\start-lanes.ps1
Start lanes 1 and 2, one standalone pwsh window each.

.EXAMPLE
.\scripts\start-lanes.ps1 -Lane 2
Start only lane 2.

.EXAMPLE
.\scripts\start-lanes.ps1 -WindowsTerminal
Start both lanes in Windows Terminal windows.

.EXAMPLE
.\scripts\start-lanes.ps1 -WhatIf
Print each lane's command line without starting anything.

.EXAMPLE
.\scripts\start-lanes.ps1 -SelfTest
Run the plan self-tests.
#>
[CmdletBinding(SupportsShouldProcess)]
param(
    [int[]]$Lane = @(1, 2),
    [string]$QueuePath = '',
    [switch]$WindowsTerminal,
    [switch]$Force,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

function Get-PrimaryCheckout {
    # The primary checkout is the parent of the common git directory, the same
    # rule Use-LaneWorktree applies in queue-runner.ps1.
    $scriptRoot = Split-Path -Parent $PSScriptRoot
    $common = & git -C $scriptRoot rev-parse --path-format=absolute --git-common-dir 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $common) { throw "not a git worktree: $scriptRoot" }
    Split-Path -Parent ([string]$common).Trim()
}

function Quote-Argument([string]$Value) {
    # Start-Process joins -ArgumentList with spaces and does not quote elements
    # itself, so quote a path or value that contains whitespace.
    if ($Value -match '\s') { '"' + $Value + '"' } else { $Value }
}

function Resolve-LaneQueuePath {
    param(
        [string]$Path,
        [bool]$Supplied
    )
    if ($Supplied -and -not [System.IO.Path]::IsPathRooted($Path)) {
        throw ("-QueuePath must be absolute and shared by both lanes; got '{0}'. A relative path resolves inside each worktree's own target/." -f $Path)
    }
    $resolved = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
    if (-not (Test-Path -LiteralPath $resolved -PathType Leaf)) {
        throw ("queue file not found: {0}. Run /queue init first." -f $resolved)
    }
    $resolved
}

function New-LanePlan {
    param(
        [int[]]$Lanes,
        [string]$QueuePath,
        [bool]$QueuePathSupplied,
        [string]$Primary,
        [switch]$WindowsTerminal
    )
    foreach ($number in $Lanes) {
        if ($number -ne 1 -and $number -ne 2) {
            throw ("invalid -Lane value '{0}': only lanes 1 and 2 exist" -f $number)
        }
    }

    $queue = Resolve-LaneQueuePath -Path $QueuePath -Supplied $QueuePathSupplied
    $runner = Quote-Argument (Join-Path $Primary 'scripts\queue-runner.ps1')
    $queueArg = Quote-Argument $queue

    foreach ($number in ($Lanes | Sort-Object -Unique)) {
        $laneCommand = @(
            '-NoExit'
            '-File'
            $runner
            '-QueueNumber'
            [string]$number
            '-QueuePath'
            $queueArg
        )
        if ($WindowsTerminal) {
            $executable = 'wt.exe'
            $arguments = @(
                '-w'
                'new'
                'new-tab'
                '--title'
                (Quote-Argument ("flex-odbc lane {0}" -f $number))
                '-d'
                (Quote-Argument $Primary)
                'pwsh'
            ) + $laneCommand
            $windowStyle = $null
        } else {
            $executable = 'pwsh'
            $arguments = $laneCommand
            $windowStyle = 'Normal'
        }
        [pscustomobject]@{
            Lane             = $number
            Executable       = $executable
            ArgumentList     = [string[]]$arguments
            CommandLine      = ('{0} {1}' -f $executable, ($arguments -join ' '))
            WindowStyle      = $windowStyle
            WorkingDirectory = $Primary
        }
    }
}

function Invoke-StartLanesSelfTests {
    param(
        [int[]]$Lanes = @(1, 2),
        [bool]$LanesBound = $false
    )
    function Assert-LaneTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    function Get-ArgumentAfter([string[]]$ArgumentList, [string]$Name) {
        $index = -1
        for ($i = 0; $i -lt $ArgumentList.Count; $i++) {
            if ($ArgumentList[$i] -eq $Name) { $index = $i }
        }
        if ($index -lt 0 -or $index + 1 -ge $ArgumentList.Count) { return $null }
        $ArgumentList[$index + 1]
    }

    $primary = Split-Path -Parent $PSScriptRoot
    $runner = Quote-Argument (Join-Path $primary 'scripts\queue-runner.ps1')
    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-start-lanes-' + [guid]::NewGuid().ToString('N'))
    # A space in the directory name exercises Quote-Argument on the queue path.
    $queueDir = Join-Path $temp 'queue dir'
    New-Item -ItemType Directory -Path $queueDir -Force | Out-Null
    try {
        $queueFile = Join-Path $queueDir 'tasks.json'
        $quotedQueue = Quote-Argument $queueFile
        Set-Content -LiteralPath $queueFile -Value '{"tasks":[]}' -Encoding utf8

        $plans = @(New-LanePlan -Lanes $Lanes -QueuePath $queueFile -QueuePathSupplied $true -Primary $primary)
        $expectedLanes = (@($Lanes) | Sort-Object -Unique) -join ','
        Assert-LaneTrue ((($plans | ForEach-Object { $_.Lane }) -join ',') -eq $expectedLanes) 'lane-parameter' 'the planned lanes match the -Lane value'
        if ($LanesBound) {
            Write-Host 'PASS bound-lane'
        } else {
            Assert-LaneTrue ((@($Lanes) -join ',') -eq '1,2') 'default-lanes' 'the -Lane parameter default is 1,2'
            Write-Host 'PASS default-lanes'
        }

        $plans = @(New-LanePlan -Lanes @(2) -QueuePath $queueFile -QueuePathSupplied $true -Primary $primary)
        Assert-LaneTrue ($plans.Count -eq 1) 'single-lane' '-Lane 2 yields one plan'
        Assert-LaneTrue ($plans[0].Lane -eq 2) 'single-lane' 'the plan is for lane 2'
        Write-Host 'PASS single-lane'

        $message = ''
        try {
            New-LanePlan -Lanes @(1) -QueuePath 'target\queue\tasks.json' -QueuePathSupplied $true -Primary $primary | Out-Null
        } catch {
            $message = $_.Exception.Message
        }
        Assert-LaneTrue ($message -like '*must be absolute*') 'relative-queue-path' ("expected 'must be absolute', got '{0}'" -f $message)
        Write-Host 'PASS relative-queue-path'

        $message = ''
        try {
            New-LanePlan -Lanes @(1) -QueuePath (Join-Path $temp 'missing.json') -QueuePathSupplied $true -Primary $primary | Out-Null
        } catch {
            $message = $_.Exception.Message
        }
        Assert-LaneTrue ($message -like '*queue file not found*') 'missing-queue-file' ("expected 'queue file not found', got '{0}'" -f $message)
        Write-Host 'PASS missing-queue-file'

        $message = ''
        try {
            New-LanePlan -Lanes @(3) -QueuePath $queueFile -QueuePathSupplied $true -Primary $primary | Out-Null
        } catch {
            $message = $_.Exception.Message
        }
        Assert-LaneTrue ($message -like '*invalid -Lane*') 'invalid-lane' ("expected 'invalid -Lane', got '{0}'" -f $message)
        Write-Host 'PASS invalid-lane'

        $plans = @(New-LanePlan -Lanes @(1, 2) -QueuePath $queueFile -QueuePathSupplied $true -Primary $primary)
        Assert-LaneTrue ($quotedQueue -eq ('"' + $queueFile + '"')) 'lane-arguments' 'the space-containing queue path is quoted'
        foreach ($plan in $plans) {
            $joined = $plan.ArgumentList -join ' '
            Assert-LaneTrue ($joined.Contains(('-QueueNumber {0}' -f $plan.Lane))) 'lane-arguments' ('lane {0} passes -QueueNumber {0}' -f $plan.Lane)
            Assert-LaneTrue ((Get-ArgumentAfter $plan.ArgumentList '-QueuePath') -eq $quotedQueue) 'lane-arguments' ('lane {0} passes the quoted absolute -QueuePath' -f $plan.Lane)
            Assert-LaneTrue ($plan.CommandLine.Contains($quotedQueue)) 'lane-arguments' ('lane {0} shows the quoted queue path in its command line' -f $plan.Lane)
        }
        Write-Host 'PASS lane-arguments'

        foreach ($plan in $plans) {
            Assert-LaneTrue ($plan.Executable -eq 'pwsh') 'new-window-pwsh' 'the default launch is pwsh'
            Assert-LaneTrue ($plan.WindowStyle -eq 'Normal') 'new-window-pwsh' 'the default launch uses WindowStyle Normal'
            Assert-LaneTrue (-not ($plan.ArgumentList -contains '-NoNewWindow')) 'new-window-pwsh' 'the default launch is a new window, not -NoNewWindow'
            Assert-LaneTrue ($plan.ArgumentList -contains '-NoExit') 'new-window-pwsh' 'the lane window keeps its output with -NoExit'
        }
        Write-Host 'PASS new-window-pwsh'

        $wtPlans = @(New-LanePlan -Lanes @(1, 2) -QueuePath $queueFile -QueuePathSupplied $true -Primary $primary -WindowsTerminal)
        foreach ($plan in $wtPlans) {
            Assert-LaneTrue ($plan.Executable -eq 'wt.exe') 'windows-terminal' '-WindowsTerminal launches wt.exe'
            Assert-LaneTrue ($plan.ArgumentList[0] -eq '-w' -and $plan.ArgumentList[1] -eq 'new') 'windows-terminal' 'wt.exe opens a new window with -w new'
            $noExit = -1
            for ($i = 0; $i -lt $plan.ArgumentList.Count; $i++) {
                if ($plan.ArgumentList[$i] -eq '-NoExit') { $noExit = $i }
            }
            Assert-LaneTrue ($noExit -ge 1 -and $plan.ArgumentList[$noExit - 1] -eq 'pwsh') 'windows-terminal' 'the tab commandline starts with pwsh before -NoExit'
            Assert-LaneTrue ((Get-ArgumentAfter $plan.ArgumentList '-File') -eq $runner) 'windows-terminal' 'the tab runs the quoted runner path'
            Assert-LaneTrue (($plan.ArgumentList -join ' ').Contains(('-QueueNumber {0}' -f $plan.Lane))) 'windows-terminal' 'the wt.exe tab runs the lane command'
        }
        Write-Host 'PASS windows-terminal'
    } finally {
        Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($SelfTest) {
    try {
        Invoke-StartLanesSelfTests -Lanes $Lane -LanesBound ($PSBoundParameters.ContainsKey('Lane'))
        Write-Host 'all start-lanes self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

if (-not $Force -and $env:CLAUDECODE) {
    throw 'start-lanes must run from a normal terminal, not a Claude Code session: a window it starts is still inside this session, and the background-shell reaper can kill the lane and its architect, leaving the task claimed. Pass -Force to override.'
}

$primary = Get-PrimaryCheckout
$supplied = $PSBoundParameters.ContainsKey('QueuePath')
if (-not $supplied) {
    $QueuePath = Join-Path $primary 'target\queue\tasks.json'
}
$plans = @(New-LanePlan -Lanes $Lane -QueuePath $QueuePath -QueuePathSupplied $supplied -Primary $primary -WindowsTerminal:$WindowsTerminal)

foreach ($plan in $plans) {
    $kind = if ($plan.Executable -eq 'wt.exe') { 'Windows Terminal' } else { 'pwsh' }
    if ($PSCmdlet.ShouldProcess(("lane {0}" -f $plan.Lane), ("start {0} in a standalone window: {1}" -f $plan.Executable, $plan.CommandLine))) {
        $startArgs = @{
            FilePath         = $plan.Executable
            ArgumentList     = $plan.ArgumentList
            WorkingDirectory = $plan.WorkingDirectory
            PassThru         = $true
        }
        if ($plan.WindowStyle) { $startArgs.WindowStyle = $plan.WindowStyle }
        $process = Start-Process @startArgs
        Write-Host ("lane {0} started in a standalone {1} window (pid {2}): {3}" -f $plan.Lane, $kind, $process.Id, $plan.CommandLine)
    } else {
        Write-Host ("[WhatIf] lane {0}: {1}" -f $plan.Lane, $plan.CommandLine)
    }
}
