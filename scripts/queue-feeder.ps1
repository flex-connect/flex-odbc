<#
.SYNOPSIS
Top up a drained flex-odbc queue lane through the proposal path.

.DESCRIPTION
A lane's depth is the number of its `pending` tasks that the runner's
`Test-TaskRunnable` accepts, so claimed, blocked, done, and dependency-blocked
records do not count. When a managed lane's depth is at or below `-Threshold`
(default `2`), the feeder asks `scripts/queue-proposer.ps1 -Lane <n> -Count
<count>` for an add-only proposal and applies it with
`scripts/queue-control.ps1 -ApplyProposal <proposal> -AddsOnly` under the queue
lock. It detects and applies; it never plans.

Safety:

- The feeder reads `tasks.json` without the lock and never writes it. Its only
  write is `scripts/queue-control.ps1 -ApplyProposal -AddsOnly`.
- It never updates, removes, or re-lanes an existing record, and never edits a
  spec, baseline, shadow file, or `.claude/`.
- One pass runs at a time. A failed proposer or apply is logged in that pass's
  line, recorded against that lane's cooldown, and retried on a later pass only
  after `-CooldownMinutes`.
- After a successful apply the feeder re-reads the queue and compares the lane's
  runnable depth with the depth before the attempt. A top-up that gains no
  runnable work (its adds are all dependency-blocked) doubles the lane's next
  cooldown per consecutive zero-gain top-up, up to `-MaxCooldownMinutes`
  (`15 -> 30 -> 60 -> 120 -> 240`), so it does not rerun the proposer every base
  cooldown. A runnable gain, or a depth change since the last attempt, resets
  the cooldown to `-CooldownMinutes`.

Each pass appends one timestamped line to `logs/feeder.log` beside the queue
and prints it. The line names every managed lane's depth and the action taken;
a pass with nothing to do still logs its depths.

The stop sentinel lives beside the queue. `feeder.stop` stops every feeder
instance. `feeder<N>.stop` stops only an instance started with `-Lane <N>`;
a both-lane instance ignores it and leaves it in place for the lane
instance. The feeder checks before each pass, logs `stop sentinel detected;
exiting`, removes the sentinel it consumed, and exits; a pass already in
progress finishes first.

.EXAMPLE
.\scripts\queue-feeder.ps1 -Once
.\scripts\queue-feeder.ps1 -Lane 2 -Once -DryRun
.\scripts\queue-feeder.ps1
.\scripts\queue-feeder.ps1 -SelfTest
#>
[CmdletBinding()]
param(
    [string]$QueuePath = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\queue\tasks.json'),
    [int]$Lane = 0,
    [int]$Count = 2,
    [int]$Threshold = 2,
    [int]$CooldownMinutes = 15,
    [int]$MaxCooldownMinutes = 240,
    [int]$IntervalSeconds = 60,
    [switch]$Once,
    [switch]$DryRun,
    [switch]$SelfTest
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

# Dot-sourcing the runner rebinds same-named variables from its own param
# block ($QueuePath and $Once here), so keep our own bound values first and
# restore them afterwards.
$feederQueuePath = $QueuePath
$feederLane = $Lane
$feederCount = $Count
$feederThreshold = $Threshold
$feederCooldownMinutes = $CooldownMinutes
$feederMaxCooldownMinutes = $MaxCooldownMinutes
$feederIntervalSeconds = $IntervalSeconds
$feederOnce = [bool]$Once
$feederDryRun = [bool]$DryRun
$feederSelfTest = [bool]$SelfTest
$feederScriptRoot = $PSScriptRoot

# Load the queue helpers from the runner. Its main entrypoint does not run when
# the file is dot-sourced.
. (Join-Path $PSScriptRoot 'queue-runner.ps1')

$QueuePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($feederQueuePath)
$Lane = $feederLane
$Count = $feederCount
$Threshold = $feederThreshold
$CooldownMinutes = $feederCooldownMinutes
$MaxCooldownMinutes = $feederMaxCooldownMinutes
$IntervalSeconds = $feederIntervalSeconds
$Once = $feederOnce
$DryRun = $feederDryRun
$SelfTest = $feederSelfTest
$script:FeederScriptRoot = $feederScriptRoot
$script:FeederLastAttempt = @{}
$script:FeederBackoff = @{}

if ($Lane -notin 0, 1, 2) {
    throw "-Lane must be 1 or 2, or omitted to check both (got '$Lane')."
}
if ($Count -lt 1) { throw "-Count must be at least 1 (got '$Count')." }
if ($Threshold -lt 0) { throw "-Threshold must be zero or more (got '$Threshold')." }
if ($CooldownMinutes -lt 0) { throw "-CooldownMinutes must be zero or more (got '$CooldownMinutes')." }
if ($MaxCooldownMinutes -lt $CooldownMinutes) {
    throw "-MaxCooldownMinutes must be at least -CooldownMinutes (got '$MaxCooldownMinutes' with -CooldownMinutes '$CooldownMinutes')."
}
if ($IntervalSeconds -lt 1) { throw "-IntervalSeconds must be at least 1 (got '$IntervalSeconds')." }

function Get-FeederTimestamp {
    (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ', [System.Globalization.CultureInfo]::InvariantCulture)
}

function Get-FeederManagedLanes([int]$Lane) {
    if ($Lane -eq 0) { return @(1, 2) }
    @($Lane)
}

# Read the live queue without holding the lock and without writing anything. A
# missing queue file is an empty task list, as for the proposer.
function Read-FeederQueue([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) {
        return [pscustomobject]@{ version = 1; tasks = @() }
    }
    $queue = Get-Content -Raw -LiteralPath $Path | ConvertFrom-Json
    if ($null -eq $queue) {
        return [pscustomobject]@{ version = 1; tasks = @() }
    }
    if ($null -eq $queue.PSObject.Properties['tasks'] -or $null -eq $queue.tasks) {
        $queue | Add-Member -NotePropertyName tasks -NotePropertyValue @() -Force
    } elseif ($queue.tasks -isnot [System.Array]) {
        $queue.tasks = @($queue.tasks)
    }
    $queue
}

# A lane's depth is its runnable pending tasks: the runner's shared
# Test-TaskRunnable decides, so a claimed, blocked, done, or
# dependency-blocked record does not count.
function Get-FeederLaneDepth($Queue, [int]$Lane) {
    $depth = 0
    foreach ($task in @($Queue.tasks)) {
        if ((Get-TaskLane $task) -ne $Lane) { continue }
        if (Test-TaskRunnable $Queue $task) { $depth++ }
    }
    $depth
}

function Get-FeederCooldownRemaining([hashtable]$Attempts, [int]$Lane, [double]$CooldownMinutes) {
    if (-not $Attempts.ContainsKey($Lane)) { return $null }
    $elapsed = ([DateTime]::UtcNow - [DateTime]$Attempts[$Lane]).TotalMinutes
    $remaining = $CooldownMinutes - $elapsed
    if ($remaining -gt 0) { return $remaining }
    $null
}

# The lane's zero-gain streak state, or a fresh default. Does not store it: the
# caller decides whether a reset or an update belongs in the table.
function Get-FeederBackoffState([hashtable]$Backoff, [int]$Lane) {
    if ($Backoff.ContainsKey($Lane)) { return $Backoff[$Lane] }
    [pscustomobject]@{ Count = 0; Depth = $null }
}

# A top-up that grows the runnable depth resets the streak; one that adds only
# dependency-blocked work grows it.
function Get-FeederNextZeroGain([int]$ZeroGainCount, [int]$BeforeDepth, [int]$AfterDepth) {
    if ($AfterDepth -gt $BeforeDepth) { return 0 }
    $ZeroGainCount + 1
}

# The cooldown for a lane with the given zero-gain streak: the base doubled per
# consecutive zero-gain top-up, capped. The cap never shrinks below the base.
function Get-FeederEffectiveCooldown([double]$CooldownMinutes, [int]$ZeroGainCount, [int]$MaxCooldownMinutes) {
    if ($ZeroGainCount -le 0) { return $CooldownMinutes }
    $cap = [Math]::Max($CooldownMinutes, [double]$MaxCooldownMinutes)
    [Math]::Min($CooldownMinutes * [Math]::Pow(2, $ZeroGainCount), $cap)
}

# Decide what one lane needs without touching the queue or spawning anything.
# Attempt is $true only when the caller should run the proposer and apply.
function Get-FeederLaneDecision {
    param(
        $Queue,
        [int]$Lane,
        [int]$Threshold,
        [int]$Count,
        [double]$CooldownMinutes,
        [bool]$DryRun,
        [hashtable]$Attempts,
        [hashtable]$Backoff,
        [int]$MaxCooldownMinutes = 240
    )
    if ($null -eq $Backoff) { $Backoff = @{} }
    $depth = Get-FeederLaneDepth $Queue $Lane
    # A depth change since the last attempt resets the zero-gain streak.
    $state = Get-FeederBackoffState $Backoff $Lane
    if ($null -ne $state.Depth -and [int]$state.Depth -ne $depth) {
        $state = [pscustomobject]@{ Count = 0; Depth = $depth }
        $Backoff[$Lane] = $state
    }
    if ($depth -gt $Threshold) {
        return [pscustomobject]@{
            Lane = $Lane; Depth = $depth; Action = 'none'; Attempt = $false
            Text = "none (above threshold $Threshold)"
        }
    }
    $effectiveCooldown = Get-FeederEffectiveCooldown $CooldownMinutes $state.Count $MaxCooldownMinutes
    $remaining = Get-FeederCooldownRemaining $Attempts $Lane $effectiveCooldown
    if ($null -ne $remaining) {
        $minutes = [int][Math]::Ceiling($remaining)
        return [pscustomobject]@{
            Lane = $Lane; Depth = $depth; Action = 'cooldown'; Attempt = $false
            Text = "cooldown ($minutes min remaining)"
        }
    }
    if ($DryRun) {
        return [pscustomobject]@{
            Lane = $Lane; Depth = $depth; Action = 'dry-run'; Attempt = $false
            Text = "dry-run: would run queue-proposer -Lane $Lane -Count $Count"
        }
    }
    [pscustomobject]@{
        Lane = $Lane; Depth = $depth; Action = 'top-up'; Attempt = $true
        Text = 'topping up'
    }
}

function Write-FeederPassLine([string]$Path, [string]$Text) {
    $directory = Join-Path (Split-Path -Parent $Path) 'logs'
    if (-not (Test-Path -LiteralPath $directory)) {
        New-Item -ItemType Directory -Force -Path $directory | Out-Null
    }
    Add-Content -LiteralPath (Join-Path $directory 'feeder.log') -Value $Text -Encoding utf8
    Write-Host $Text
}

function Invoke-FeederProposer([string]$Path, [int]$Lane, [int]$Count) {
    $stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMdd-HHmmss-fff', [System.Globalization.CultureInfo]::InvariantCulture)
    $proposalPath = Join-Path (Join-Path (Split-Path -Parent $Path) 'proposals') ('feeder-lane{0}-{1}.json' -f $Lane, $stamp)
    $proposer = Join-Path $script:FeederScriptRoot 'queue-proposer.ps1'
    # Out-Host keeps the child's success-stream output out of this pass line
    # while still showing it to the operator.
    & $proposer -QueuePath $Path -Lane $Lane -Count $Count -ProposalPath $proposalPath | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "queue-proposer exited with code $LASTEXITCODE" }
    if (-not (Test-Path -LiteralPath $proposalPath)) {
        throw "queue-proposer wrote no proposal at $proposalPath"
    }
    $proposalPath
}

function Invoke-FeederApply([string]$Path, [string]$ProposalPath) {
    $control = Join-Path $script:FeederScriptRoot 'queue-control.ps1'
    # queue-control takes the queue lock itself; a failure is a terminating
    # error under $ErrorActionPreference = 'Stop' and propagates to the caller.
    & $control -QueuePath $Path -ApplyProposal $ProposalPath -AddsOnly | Out-Host
}

# One pass: read the queue once, decide every managed lane, then run at most one
# top-up per lane whose decision says to attempt. Always writes one log line.
function Invoke-FeederPass {
    param(
        [string]$Path,
        [int[]]$Lanes,
        [int]$Threshold,
        [int]$Count,
        [double]$CooldownMinutes,
        [bool]$DryRun,
        [int]$MaxCooldownMinutes = 240
    )
    $queue = Read-FeederQueue $Path
    $decisions = foreach ($managedLane in $Lanes) {
        Get-FeederLaneDecision -Queue $queue -Lane $managedLane -Threshold $Threshold `
            -Count $Count -CooldownMinutes $CooldownMinutes -DryRun $DryRun `
            -Attempts $script:FeederLastAttempt `
            -Backoff $script:FeederBackoff -MaxCooldownMinutes $MaxCooldownMinutes
    }
    $parts = [System.Collections.Generic.List[string]]::new()
    foreach ($decision in @($decisions)) {
        $text = $decision.Text
        if ($decision.Attempt) {
            # The cooldown starts when the top-up is attempted, including a
            # failed one, so a persistent failure is not retried every pass.
            $script:FeederLastAttempt[[int]$decision.Lane] = [DateTime]::UtcNow
            try {
                $proposalPath = Invoke-FeederProposer -Path $Path -Lane ([int]$decision.Lane) -Count $Count
                Invoke-FeederApply -Path $Path -ProposalPath $proposalPath
                # Re-read and measure the runnable gain so a top-up that adds
                # only dependency-blocked work backs off instead of rerunning
                # the proposer every base cooldown.
                $afterQueue = Read-FeederQueue $Path
                $afterDepth = Get-FeederLaneDepth $afterQueue ([int]$decision.Lane)
                $state = Get-FeederBackoffState $script:FeederBackoff ([int]$decision.Lane)
                $next = Get-FeederNextZeroGain $state.Count ([int]$decision.Depth) $afterDepth
                $script:FeederBackoff[[int]$decision.Lane] = [pscustomobject]@{ Count = $next; Depth = $afterDepth }
                if ($next -eq 0) {
                    $text = 'topped up (proposal {0}; depth {1}->{2})' -f `
                        (Split-Path -Leaf $proposalPath), $decision.Depth, $afterDepth
                } else {
                    $effective = [int](Get-FeederEffectiveCooldown $CooldownMinutes $next $MaxCooldownMinutes)
                    $text = 'topped up (proposal {0}; no runnable gain, depth {1}; backoff {2} min)' -f `
                        (Split-Path -Leaf $proposalPath), $afterDepth, $effective
                }
            } catch {
                $message = ($_.Exception.Message -replace '\s+', ' ').Trim()
                $text = "top-up failed: $message"
            }
        }
        $parts.Add(('lane {0} depth {1}: {2}' -f $decision.Lane, $decision.Depth, $text))
    }
    $line = '{0} {1}' -f (Get-FeederTimestamp), ($parts -join '; ')
    Write-FeederPassLine $Path $line
    $line
}

function Get-FeederStopPath([string]$Path, [int]$Lane) {
    $directory = Split-Path -Parent $Path
    if ($Lane -eq 0) { return (Join-Path $directory 'feeder.stop') }
    Join-Path $directory ('feeder{0}.stop' -f $Lane)
}

# Every sentinel that stops this instance: the global file always, plus the
# per-lane file only when the instance was started for that explicit lane. A
# both-lane instance leaves `feeder<N>.stop` in place for the lane instance.
function Find-FeederStopSentinel([string]$Path, [int]$Lane) {
    $found = [System.Collections.Generic.List[string]]::new()
    $global = Get-FeederStopPath $Path 0
    if (Test-Path -LiteralPath $global) { $found.Add($global) }
    if ($Lane -ne 0) {
        $lanePath = Get-FeederStopPath $Path $Lane
        if (Test-Path -LiteralPath $lanePath) { $found.Add($lanePath) }
    }
    @($found)
}

function Remove-FeederStopSentinel([string[]]$Paths) {
    foreach ($sentinel in @($Paths)) {
        if (Test-Path -LiteralPath $sentinel) {
            Remove-Item -LiteralPath $sentinel -Force
        }
    }
}

function Invoke-FeederMain {
    $lanes = @(Get-FeederManagedLanes $Lane)
    while ($true) {
        $sentinels = @(Find-FeederStopSentinel $QueuePath $Lane)
        if ($sentinels.Count -gt 0) {
            $line = '{0} stop sentinel detected; exiting' -f (Get-FeederTimestamp)
            Write-FeederPassLine $QueuePath $line
            Remove-FeederStopSentinel $sentinels
            return
        }
        [void](Invoke-FeederPass -Path $QueuePath -Lanes $lanes -Threshold $Threshold `
                -Count $Count -CooldownMinutes $CooldownMinutes -DryRun ([bool]$DryRun) `
                -MaxCooldownMinutes $MaxCooldownMinutes)
        if ($Once) { return }
        Start-Sleep -Seconds $IntervalSeconds
    }
}

function Assert-FeederTrue {
    param([bool]$Condition, [string]$Case, [string]$Detail)
    if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
}

function Assert-FeederEqual {
    param($Actual, $Expected, [string]$Case, [string]$Detail)
    if ($Actual -ne $Expected) {
        throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
    }
}

function Write-FeederJson([string]$Path, $Value) {
    [System.IO.File]::WriteAllText($Path, ($Value | ConvertTo-Json -Depth 20),
        [System.Text.UTF8Encoding]::new($false))
}

function Read-FeederBytes([string]$Path) { [System.IO.File]::ReadAllBytes($Path) }

function Test-FeederBytesEqual([byte[]]$Left, [byte[]]$Right) {
    if ($Left.Length -ne $Right.Length) { return $false }
    for ($i = 0; $i -lt $Left.Length; $i++) {
        if ($Left[$i] -ne $Right[$i]) { return $false }
    }
    $true
}

function New-FeederFixtureQueue([string]$Path) {
    Write-FeederJson $Path ([pscustomobject]@{
            version = 1
            tasks   = @(
                [pscustomobject]@{ id = 'l1-ready'; status = 'pending'; queue = 1 },
                [pscustomobject]@{ id = 'l1-dep-pending'; status = 'pending'; queue = 1; depends_on = @('l1-ready') },
                [pscustomobject]@{ id = 'l1-dep-done'; status = 'pending'; queue = 1; depends_on = @('l1-done') },
                [pscustomobject]@{ id = 'l1-done'; status = 'done'; queue = 1 },
                [pscustomobject]@{ id = 'l1-claimed'; status = 'claimed'; queue = 1 },
                [pscustomobject]@{ id = 'l1-blocked'; status = 'blocked'; queue = 1 },
                [pscustomobject]@{ id = 'l1-absent-lane'; status = 'pending' },
                [pscustomobject]@{ id = 'l2-ready'; status = 'pending'; queue = 2 }
            )
        })
}

function Invoke-FeederSelfTests {
    $testDir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-feeder-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $testDir -Force | Out-Null
    $script:FeederLastAttempt = @{}
    try {
        # --- managed-lanes ---------------------------------------------------
        $both = @(Get-FeederManagedLanes 0)
        Assert-FeederEqual $both.Count 2 'managed-lanes' 'no -Lane manages both lanes'
        Assert-FeederEqual ($both -join ',') '1,2' 'managed-lanes' 'both lanes are managed in order'
        $one = @(Get-FeederManagedLanes 2)
        Assert-FeederEqual $one.Count 1 'managed-lanes' '-Lane 2 manages one lane'
        Assert-FeederEqual $one[0] 2 'managed-lanes' '-Lane 2 manages lane 2'
        Write-Host 'PASS managed-lanes'

        # --- depth -----------------------------------------------------------
        $queueDir = Join-Path $testDir 'target\queue'
        New-Item -ItemType Directory -Force -Path $queueDir | Out-Null
        $queuePath = Join-Path $queueDir 'tasks.json'
        New-FeederFixtureQueue $queuePath
        $queue = Read-FeederQueue $queuePath
        Assert-FeederEqual (Get-FeederLaneDepth $queue 1) 3 'depth' 'only runnable pending lane-1 tasks count'
        Assert-FeederEqual (Get-FeederLaneDepth $queue 2) 1 'depth' 'lane 2 counts its runnable pending task'
        $missing = Read-FeederQueue (Join-Path $testDir 'missing\tasks.json')
        Assert-FeederEqual (Get-FeederLaneDepth $missing 1) 0 'depth' 'a missing queue is empty'
        Assert-FeederTrue (-not (Test-Path -LiteralPath (Join-Path $testDir 'missing\tasks.json'))) 'depth' 'a missing queue is not created'
        Write-Host 'PASS depth'

        # --- threshold -------------------------------------------------------
        $upper = Get-FeederLaneDecision -Queue $queue -Lane 1 -Threshold 2 -Count 2 `
            -CooldownMinutes 15 -DryRun $true -Attempts @{} `
            -Backoff @{} -MaxCooldownMinutes 240
        Assert-FeederEqual $upper.Action 'none' 'threshold' 'a lane above the threshold is left alone'
        Assert-FeederEqual $upper.Depth 3 'threshold' 'the decision carries the depth'
        Assert-FeederTrue (-not $upper.Attempt) 'threshold' 'a lane above the threshold attempts nothing'
        $lower = Get-FeederLaneDecision -Queue $queue -Lane 2 -Threshold 2 -Count 2 `
            -CooldownMinutes 15 -DryRun $true -Attempts @{} `
            -Backoff @{} -MaxCooldownMinutes 240
        Assert-FeederEqual $lower.Action 'dry-run' 'threshold' 'a lane at or below the threshold would top up'
        Assert-FeederTrue (-not $lower.Attempt) 'threshold' 'a dry run attempts nothing'
        Write-Host 'PASS threshold'

        # --- dry-run-read-only ----------------------------------------------
        $before = Read-FeederBytes $queuePath
        $line = Invoke-FeederPass -Path $queuePath -Lanes @(1, 2) -Threshold 2 -Count 2 `
            -CooldownMinutes 15 -DryRun $true
        $after = Read-FeederBytes $queuePath
        Assert-FeederTrue (Test-FeederBytesEqual $before $after) 'dry-run-read-only' 'a dry run leaves tasks.json unchanged'
        Assert-FeederTrue (-not (Test-Path -LiteralPath (Join-Path $queueDir 'proposals'))) 'dry-run-read-only' 'a dry run writes no proposal'
        Assert-FeederTrue ($line -match '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z lane 1 depth 3: ') 'dry-run-read-only' 'the pass line is timestamped and names the depth'
        Assert-FeederTrue ($line -match 'lane 2 depth 1: dry-run: would run queue-proposer -Lane 2 -Count 2') 'dry-run-read-only' 'the pass line names the decision'
        $logPath = Join-Path $queueDir 'logs\feeder.log'
        Assert-FeederTrue (Test-Path -LiteralPath $logPath) 'dry-run-read-only' 'the pass line is logged beside the queue'
        $logged = @(Get-Content -LiteralPath $logPath)
        Assert-FeederEqual $logged.Count 1 'dry-run-read-only' 'one pass appends one log line'
        Assert-FeederEqual $logged[0] $line 'dry-run-read-only' 'the logged line matches the printed line'
        Write-Host 'PASS dry-run-read-only'

        # --- cooldown --------------------------------------------------------
        $attempts = @{}
        $attempts[1] = [DateTime]::UtcNow
        $cooled = Get-FeederLaneDecision -Queue $queue -Lane 1 -Threshold 10 -Count 2 `
            -CooldownMinutes 15 -DryRun $false -Attempts $attempts `
            -Backoff @{} -MaxCooldownMinutes 240
        Assert-FeederEqual $cooled.Action 'cooldown' 'cooldown' 'an attempted lane waits for the cooldown'
        Assert-FeederTrue (-not $cooled.Attempt) 'cooldown' 'a cooled lane attempts nothing'
        $other = Get-FeederLaneDecision -Queue $queue -Lane 2 -Threshold 10 -Count 2 `
            -CooldownMinutes 15 -DryRun $false -Attempts $attempts `
            -Backoff @{} -MaxCooldownMinutes 240
        Assert-FeederEqual $other.Action 'top-up' 'cooldown' 'the other lane is unaffected'
        Assert-FeederTrue $other.Attempt 'cooldown' 'the other lane may attempt'
        $attempts[1] = [DateTime]::UtcNow.AddMinutes(-16)
        $elapsed = Get-FeederLaneDecision -Queue $queue -Lane 1 -Threshold 10 -Count 2 `
            -CooldownMinutes 15 -DryRun $false -Attempts $attempts `
            -Backoff @{} -MaxCooldownMinutes 240
        Assert-FeederEqual $elapsed.Action 'top-up' 'cooldown' 'an elapsed cooldown may attempt again'
        Write-Host 'PASS cooldown'

        # --- backoff ---------------------------------------------------------
        Assert-FeederEqual (Get-FeederEffectiveCooldown 15 0 240) 15 'backoff' 'the base cooldown applies with no zero-gain streak'
        Assert-FeederEqual (Get-FeederEffectiveCooldown 15 1 240) 30 'backoff' 'one zero-gain top-up doubles the cooldown'
        Assert-FeederEqual (Get-FeederEffectiveCooldown 15 2 240) 60 'backoff' 'two zero-gain top-ups quadruple the cooldown'
        Assert-FeederEqual (Get-FeederEffectiveCooldown 15 5 240) 240 'backoff' 'the zero-gain cooldown is capped'
        Assert-FeederEqual (Get-FeederEffectiveCooldown 15 1 10) 15 'backoff' 'a cap below the base never shrinks the cooldown'
        Assert-FeederEqual (Get-FeederNextZeroGain 0 1 1) 1 'backoff' 'a zero-gain top-up starts a streak'
        Assert-FeederEqual (Get-FeederNextZeroGain 2 1 1) 3 'backoff' 'consecutive zero-gain top-ups grow the streak'
        Assert-FeederEqual (Get-FeederNextZeroGain 1 1 2) 0 'backoff' 'a runnable gain resets the streak'

        $backoffAttempts = @{}
        $backoffAttempts[1] = [DateTime]::UtcNow
        $backoff = @{ 1 = [pscustomobject]@{ Count = 2; Depth = 3 } }
        $backedOff = Get-FeederLaneDecision -Queue $queue -Lane 1 -Threshold 10 -Count 2 `
            -CooldownMinutes 15 -DryRun $false -Attempts $backoffAttempts `
            -Backoff $backoff -MaxCooldownMinutes 240
        Assert-FeederEqual $backedOff.Action 'cooldown' 'backoff' 'a zero-gain streak keeps the lane in cooldown'
        Assert-FeederTrue ($backedOff.Text -match '60 min remaining') 'backoff' 'the doubled cooldown sets the wait'
        $resetBackoff = @{ 1 = [pscustomobject]@{ Count = 2; Depth = 9 } }
        $reset = Get-FeederLaneDecision -Queue $queue -Lane 1 -Threshold 10 -Count 2 `
            -CooldownMinutes 15 -DryRun $false -Attempts $backoffAttempts `
            -Backoff $resetBackoff -MaxCooldownMinutes 240
        Assert-FeederEqual $reset.Action 'cooldown' 'backoff' 'a changed depth resets the streak but keeps the cooldown'
        Assert-FeederTrue ($reset.Text -match '15 min remaining') 'backoff' 'a reset streak uses the base cooldown'
        Assert-FeederEqual $resetBackoff[1].Count 0 'backoff' 'a changed depth resets the stored streak'
        Assert-FeederEqual $resetBackoff[1].Depth 3 'backoff' 'the reset stores the current depth'
        Write-Host 'PASS backoff'

        # --- stop-sentinel ---------------------------------------------------
        $sentinelDir = Join-Path $testDir 'sentinel'
        New-Item -ItemType Directory -Force -Path $sentinelDir | Out-Null
        $sentinelQueue = Join-Path $sentinelDir 'tasks.json'
        Write-FeederJson $sentinelQueue ([pscustomobject]@{ version = 1; tasks = @() })
        $lane1Stop = Get-FeederStopPath $sentinelQueue 1
        $lane2Stop = Get-FeederStopPath $sentinelQueue 2
        New-Item -ItemType File -Path $lane1Stop, $lane2Stop | Out-Null
        Assert-FeederEqual (@(Find-FeederStopSentinel $sentinelQueue 0)).Count 0 `
            'stop-sentinel' 'a both-lane watcher ignores per-lane sentinels'
        Assert-FeederTrue ((Test-Path -LiteralPath $lane1Stop) -and (Test-Path -LiteralPath $lane2Stop)) `
            'stop-sentinel' 'a both-lane watcher leaves per-lane sentinels in place'
        $found = @(Find-FeederStopSentinel $sentinelQueue 2)
        Assert-FeederEqual $found.Count 1 'stop-sentinel' 'a lane-2 watcher finds its own sentinel'
        Assert-FeederEqual $found[0] $lane2Stop 'stop-sentinel' 'the lane-2 sentinel path sits beside the queue'
        Remove-FeederStopSentinel $found
        Assert-FeederTrue (-not (Test-Path -LiteralPath $lane2Stop)) `
            'stop-sentinel' 'a lane-2 watcher removes its own sentinel'
        Assert-FeederTrue (Test-Path -LiteralPath $lane1Stop) `
            'stop-sentinel' 'a lane-2 watcher leaves the other lane sentinel in place'
        Assert-FeederEqual (@(Find-FeederStopSentinel $sentinelQueue 1)).Count 1 `
            'stop-sentinel' 'a lane-1 watcher finds its own sentinel'
        $globalStop = Get-FeederStopPath $sentinelQueue 0
        New-Item -ItemType File -Path $globalStop | Out-Null
        $bothGlobal = @(Find-FeederStopSentinel $sentinelQueue 0)
        Assert-FeederEqual $bothGlobal.Count 1 'stop-sentinel' 'a both-lane watcher finds the global sentinel'
        Assert-FeederEqual $bothGlobal[0] $globalStop 'stop-sentinel' 'the global sentinel sits beside the queue'
        $lane1Both = @(Find-FeederStopSentinel $sentinelQueue 1)
        Assert-FeederEqual $lane1Both.Count 2 'stop-sentinel' 'a lane watcher finds the global and its own sentinel'
        Remove-FeederStopSentinel $lane1Both
        Assert-FeederEqual (@(Find-FeederStopSentinel $sentinelQueue 1)).Count 0 `
            'stop-sentinel' 'detected sentinels are removed'
        Assert-FeederTrue (-not (Test-Path -LiteralPath $globalStop)) `
            'stop-sentinel' 'the global sentinel is removed by any instance'
        Write-Host 'PASS stop-sentinel'
    } finally {
        $script:FeederLastAttempt = @{}
        $script:FeederBackoff = @{}
        if (Test-Path -LiteralPath $testDir) { Remove-Item -Recurse -Force $testDir }
    }
    Write-Host 'all queue-feeder self-tests passed'
}

if ($MyInvocation.InvocationName -eq '.') { return }

if ($SelfTest) {
    try {
        Invoke-FeederSelfTests
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

try {
    Invoke-FeederMain
    exit 0
} catch {
    Write-Host $_.Exception.Message
    exit 1
}
