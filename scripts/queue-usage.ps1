<#
.SYNOPSIS
Summarize the model usage the queue runner logs for each attempt.

.DESCRIPTION
Reads the attempt logs under .local\queue\logs, takes the usage-total line
from each attempt (or sums its per-invocation usage lines when the attempt
ended before the total), joins the task's lane from tasks.json, and prints one
row per task. Optional `usage-model` lines add a per-model and per-label
breakdown. Token counts are the provider's; cli_cost_usd is the CLI's own
estimate and can differ from the provider invoice when a preset carries a
custom price.

The runner writes the lines itself; this script only reads them, so it adds no
overhead to a lane or a task.

.PARAMETER QueuePath
The queue file used to join a task to its lane. A missing file leaves the lane
blank; the usage rows still print.

.PARAMETER LogDirectory
The attempt log directory (default .local\queue\logs).

.PARAMETER Days
Only logs written in the last N days (default 30; 0 reads every log).

.PARAMETER Task
Only this task id. An exact id or a unique prefix is accepted.

.PARAMETER Lane
Only tasks assigned to lane 1 or lane 2.

.PARAMETER Json
Emit one JSON array instead of a table.

.PARAMETER SelfTest
Run the parser self-tests and exit.

.EXAMPLE
.\scripts\queue-usage.ps1 -Days 7

.EXAMPLE
.\scripts\queue-usage.ps1 -Lane 2 -Json | ConvertFrom-Json
#>
param(
    [string]$QueuePath = (Join-Path (Split-Path -Parent $PSScriptRoot) '.local\queue\tasks.json'),
    [string]$LogDirectory = (Join-Path (Split-Path -Parent $PSScriptRoot) '.local\queue\logs'),
    [int]$Days = 30,
    [string]$Task = '',
    [ValidateSet(0, 1, 2)][int]$Lane = 0,
    [switch]$Json,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

$totalPattern = [regex]'usage total: calls=(\d+) in=(\d+) cache_read=(\d+) cache_write=(\d+) out=(\d+) thinking=(\d+) cli_cost_usd=([0-9.]+)'
$callPattern = [regex]'usage ([A-Za-z0-9._-]+): in=(\d+) cache_read=(\d+) cache_write=(\d+) out=(\d+) thinking=(\d+) cli_cost_usd=([0-9.]+)'
$modelPattern = [regex]'usage-model ([A-Za-z0-9._-]+) model=(\S+) in=(\d+) cache_read=(\d+) cache_write=(\d+) out=(\d+)(?: thinking=(\d+))? cli_cost_usd=([0-9.]+)'
$metaPattern = [regex]'usage-meta ([A-Za-z0-9._-]+) turns=(\d+) duration_ms=(\d+)'
$logNamePattern = [regex]'^(?<id>.+)-attempt(?<attempt>\d+)-\d{8}-\d{6}\.log$'

function New-UsageRow {
    # InputTokens, not Input: $input is the automatic pipeline enumerator, and
    # a parameter with that name cannot be bound.
    param([string]$Task, [int]$Lane, [int]$Attempts, [long]$Calls, [long]$InputTokens, [long]$CacheRead,
        [long]$CacheWrite, [long]$Output, [long]$Thinking, [double]$Cost)
    [pscustomobject]@{
        Task       = $Task
        Lane       = $Lane
        Attempts   = $Attempts
        Calls      = $Calls
        Input      = $InputTokens
        CacheRead  = $CacheRead
        CacheWrite = $CacheWrite
        Output     = $Output
        Thinking   = $Thinking
        CliCost    = [Math]::Round($Cost, 6)
    }
}

function ConvertFrom-UsageTotalLine([string]$Line) {
    $match = $totalPattern.Match([string]$Line)
    if (-not $match.Success) { return $null }
    $groups = $match.Groups
    New-UsageRow -Task '' -Lane 0 -Attempts 1 -Calls ([long]$groups[1].Value) -InputTokens ([long]$groups[2].Value) `
        -CacheRead ([long]$groups[3].Value) -CacheWrite ([long]$groups[4].Value) -Output ([long]$groups[5].Value) `
        -Thinking ([long]$groups[6].Value) -Cost ([double]::Parse($groups[7].Value, [System.Globalization.CultureInfo]::InvariantCulture))
}

function ConvertFrom-UsageCallLine([string]$Line) {
    $match = $callPattern.Match([string]$Line)
    if (-not $match.Success) { return $null }
    $groups = $match.Groups
    $row = New-UsageRow -Task '' -Lane 0 -Attempts 0 -Calls 1 -InputTokens ([long]$groups[2].Value) `
        -CacheRead ([long]$groups[3].Value) -CacheWrite ([long]$groups[4].Value) -Output ([long]$groups[5].Value) `
        -Thinking ([long]$groups[6].Value) -Cost ([double]::Parse($groups[7].Value, [System.Globalization.CultureInfo]::InvariantCulture))
    $row | Add-Member -NotePropertyName Label -NotePropertyValue $groups[1].Value
    $row
}

function ConvertFrom-UsageModelLine([string]$Line) {
    $match = $modelPattern.Match([string]$Line)
    if (-not $match.Success) { return $null }
    $groups = $match.Groups
    $thinking = [long]0
    if ($groups[7].Success -and $groups[7].Value) { $thinking = [long]$groups[7].Value }
    [pscustomobject]@{
        Label      = $groups[1].Value
        Model      = $groups[2].Value
        Calls      = [long]1
        Input      = [long]$groups[3].Value
        CacheRead  = [long]$groups[4].Value
        CacheWrite = [long]$groups[5].Value
        Output     = [long]$groups[6].Value
        Thinking   = $thinking
        CliCost    = [double]::Parse($groups[8].Value, [System.Globalization.CultureInfo]::InvariantCulture)
    }
}

function ConvertFrom-UsageMetaLine([string]$Line) {
    $match = $metaPattern.Match([string]$Line)
    if (-not $match.Success) { return $null }
    [pscustomobject]@{
        Label      = $match.Groups[1].Value
        Turns      = [long]$match.Groups[2].Value
        DurationMs = [long]$match.Groups[3].Value
    }
}

function Add-UsageBucket([hashtable]$Table, [string]$Key, [object]$Row) {
    if (-not $Table.ContainsKey($Key)) {
        $Table[$Key] = [pscustomobject]@{
            Name       = $Key
            Calls      = [long]0
            Input      = [long]0
            CacheRead  = [long]0
            CacheWrite = [long]0
            Output     = [long]0
            Thinking   = [long]0
            CliCost    = 0.0
        }
    }
    $sum = $Table[$Key]
    $sum.Calls += $Row.Calls
    $sum.Input += $Row.Input
    $sum.CacheRead += $Row.CacheRead
    $sum.CacheWrite += $Row.CacheWrite
    $sum.Output += $Row.Output
    if ($Row.PSObject.Properties['Thinking']) { $sum.Thinking += $Row.Thinking }
    $sum.CliCost += $Row.CliCost
}

function Get-TaskIdFromLogName([string]$Name) {
    $match = $logNamePattern.Match([string]$Name)
    if (-not $match.Success) { return '' }
    $match.Groups['id'].Value
}

function Read-UsageLog([string]$Path) {
    # The total is written at the end of an attempt. An attempt killed before
    # that point has only per-invocation lines, so sum those instead.
    # Per-model and per-label lines are collected separately so the task row
    # stays compatible with logs written before model capture.
    $total = $null
    $calls = $null
    $labels = @{}
    $models = @{}
    $modelCalls = $null
    $metaCalls = 0
    foreach ($line in Get-Content -LiteralPath $Path) {
        $call = ConvertFrom-UsageCallLine $line
        if ($call) {
            if (-not $calls) { $calls = $call }
            else {
                $calls.Calls += $call.Calls
                $calls.Input += $call.Input
                $calls.CacheRead += $call.CacheRead
                $calls.CacheWrite += $call.CacheWrite
                $calls.Output += $call.Output
                $calls.Thinking += $call.Thinking
                $calls.CliCost += $call.CliCost
            }
            if ($call.Label) { Add-UsageBucket $labels $call.Label $call }
        }
        $model = ConvertFrom-UsageModelLine $line
        if ($model) {
            Add-UsageBucket $models $model.Model $model
            if (-not $modelCalls) {
                $modelCalls = New-UsageRow -Task '' -Lane 0 -Attempts 0 -Calls 0 -InputTokens 0 -CacheRead 0 -CacheWrite 0 -Output 0 -Thinking 0 -Cost 0
            }
            $modelCalls.Calls += $model.Calls
            $modelCalls.Input += $model.Input
            $modelCalls.CacheRead += $model.CacheRead
            $modelCalls.CacheWrite += $model.CacheWrite
            $modelCalls.Output += $model.Output
            $modelCalls.Thinking += $model.Thinking
            $modelCalls.CliCost += $model.CliCost
        }
        $found = ConvertFrom-UsageTotalLine $line
        if ($found) { $total = $found }
        if (ConvertFrom-UsageMetaLine $line) { $metaCalls++ }
    }
    $row = $null
    if ($total) { $total.Attempts = 1; $row = $total }
    elseif ($calls) { $calls.Attempts = 1; $row = $calls }
    elseif ($modelCalls) {
        $modelCalls.Attempts = 1
        # One usage-meta line is written per invocation, so it gives the call
        # count when a main+subagent invocation emits several usage-model lines.
        if ($metaCalls -gt 0) { $modelCalls.Calls = $metaCalls }
        $row = $modelCalls
    }
    if (-not $row) { return $null }
    $row | Add-Member -NotePropertyName Labels -NotePropertyValue $labels
    $row | Add-Member -NotePropertyName Models -NotePropertyValue $models
    $row
}

function Get-LaneMap([string]$Path) {
    $map = @{}
    if (-not (Test-Path -LiteralPath $Path)) { return $map }
    try {
        $queue = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
        foreach ($entry in @($queue.tasks)) {
            if (-not $entry -or -not $entry.id) { continue }
            $lane = 0
            if ($entry.PSObject.Properties['queue'] -and $null -ne $entry.queue) { $lane = [int]$entry.queue }
            $map[[string]$entry.id] = $lane
        }
    } catch { }
    $map
}

function Invoke-SelfTest {
    $total = ConvertFrom-UsageTotalLine '12:37:30 runner   : usage-total - usage total: calls=2 in=5020 cache_read=223000 cache_write=900 out=820 thinking=210 cli_cost_usd=0.050000'
    if (-not $total -or $total.Calls -ne 2 -or $total.Input -ne 5020 -or $total.CacheRead -ne 223000 -or
        $total.Output -ne 820 -or $total.Thinking -ne 210 -or [Math]::Abs($total.CliCost - 0.05) -gt 1e-9) {
        throw 'self-test: a usage-total line does not parse'
    }
    if (ConvertFrom-UsageCallLine '12:37:30 runner   : usage-total - usage total: calls=2 in=5020 cache_read=223000 cache_write=900 out=820 thinking=210 cli_cost_usd=0.050000') {
        throw 'self-test: a usage-total line must not parse as an invocation'
    }
    $call = ConvertFrom-UsageCallLine '12:04:31 runner   : usage - usage architect: in=4120 cache_read=182000 cache_write=900 out=640 thinking=210 cli_cost_usd=0.041000'
    if (-not $call -or $call.Calls -ne 1 -or $call.Input -ne 4120 -or $call.Output -ne 640) {
        throw 'self-test: a usage line does not parse'
    }
    if (ConvertFrom-UsageTotalLine 'no usage here') { throw 'self-test: a plain line must not parse' }
    if (ConvertFrom-UsageCallLine '12:04:31 runner   : usage-model architect model=deepseek-standard in=10 cache_read=20 cache_write=3 out=4 cli_cost_usd=0.001000') {
        throw 'self-test: a usage-model line must not parse as an invocation'
    }
    $model = ConvertFrom-UsageModelLine '12:04:31 runner   : usage - usage-model architect model=deepseek-standard in=10 cache_read=20 cache_write=3 out=4 thinking=2 cli_cost_usd=0.001000'
    if (-not $model -or $model.Label -ne 'architect' -or $model.Model -ne 'deepseek-standard' -or
        $model.Input -ne 10 -or $model.CacheRead -ne 20 -or $model.Output -ne 4 -or $model.Thinking -ne 2) {
        throw 'self-test: a usage-model line does not parse'
    }
    $legacyModel = ConvertFrom-UsageModelLine '12:04:31 runner   : usage - usage-model architect model=deepseek-standard in=10 cache_read=20 cache_write=3 out=4 cli_cost_usd=0.001000'
    if (-not $legacyModel -or $legacyModel.Output -ne 4) {
        throw 'self-test: a usage-model line without thinking does not parse'
    }
    $meta = ConvertFrom-UsageMetaLine '12:04:31 runner   : usage - usage-meta architect turns=12 duration_ms=84000'
    if (-not $meta -or $meta.Turns -ne 12 -or $meta.DurationMs -ne 84000) {
        throw 'self-test: a usage-meta line does not parse'
    }
    $fallbackLog = Join-Path ([System.IO.Path]::GetTempPath()) ("flex-odbc-usage-fallback-" + [guid]::NewGuid().ToString() + '.log')
    try {
        Set-Content -LiteralPath $fallbackLog -Encoding utf8 -Value @(
            '12:04:31 runner   : usage - usage-model architect model=deepseek-standard in=10 cache_read=20 cache_write=3 out=4 thinking=2 cli_cost_usd=0.001000'
            '12:04:31 runner   : usage - usage-model architect model=deepseek-quick in=20 cache_read=0 cache_write=0 out=5 thinking=0 cli_cost_usd=0.002000'
            '12:04:31 runner   : usage - usage-meta architect turns=12 duration_ms=84000'
        )
        $fallback = Read-UsageLog $fallbackLog
        if (-not $fallback -or $fallback.Calls -ne 1 -or $fallback.Input -ne 30 -or $fallback.Output -ne 9) {
            throw 'self-test: a model-only log does not count one call per usage-meta line'
        }
        Set-Content -LiteralPath $fallbackLog -Encoding utf8 -Value @(
            '12:04:31 runner   : usage - usage-model architect model=deepseek-standard in=10 cache_read=20 cache_write=3 out=4 thinking=2 cli_cost_usd=0.001000'
            '12:04:31 runner   : usage - usage-meta architect turns=12 duration_ms=84000'
            '12:09:31 runner   : usage - usage-model architect model=deepseek-standard in=5 cache_read=0 cache_write=0 out=1 thinking=0 cli_cost_usd=0.001000'
            '12:09:31 runner   : usage - usage-meta architect turns=3 duration_ms=12000'
        )
        $twoCalls = Read-UsageLog $fallbackLog
        if (-not $twoCalls -or $twoCalls.Calls -ne 2 -or $twoCalls.Input -ne 15 -or $twoCalls.Output -ne 5) {
            throw 'self-test: a model-only log with two invocations counts two calls'
        }
    } finally {
        Remove-Item -LiteralPath $fallbackLog -Force -ErrorAction SilentlyContinue
    }
    if ((Get-TaskIdFromLogName '10-secrets-auth-attempt2-20261217-103756.log') -ne '10-secrets-auth') {
        throw 'self-test: the task id is not read from the log name'
    }
    if ((Get-TaskIdFromLogName 'notes.txt') -ne '') { throw 'self-test: a non-log name must not yield a task id' }
    Write-Host 'PASS usage-parsing'
    Write-Host 'PASS task-id'
    Write-Host 'all queue-usage self-tests passed'
}

if ($SelfTest) {
    Invoke-SelfTest
    exit 0
}

if (-not (Test-Path -LiteralPath $LogDirectory)) {
    Write-Host "no attempt logs under $LogDirectory"
    exit 0
}

$laneMap = Get-LaneMap $QueuePath
$logs = @(Get-ChildItem -LiteralPath $LogDirectory -Filter '*.log' -File -ErrorAction SilentlyContinue)
if ($Days -gt 0) {
    $cutoff = (Get-Date).AddDays(-$Days)
    $logs = @($logs | Where-Object { $_.LastWriteTime -ge $cutoff })
}

$byTask = @{}
foreach ($log in $logs) {
    $taskId = Get-TaskIdFromLogName $log.Name
    if (-not $taskId) { continue }
    if ($Task) {
        $exact = $taskId -eq $Task
        $prefix = $taskId.StartsWith($Task, [System.StringComparison]::OrdinalIgnoreCase)
        if (-not ($exact -or $prefix)) { continue }
    }
    # PowerShell variable names are case-insensitive: a local $lane would
    # overwrite the -Lane parameter and make the filter compare it to itself.
    $taskLane = 0
    if ($laneMap.ContainsKey($taskId)) { $taskLane = [int]$laneMap[$taskId] }
    if ($Lane -gt 0 -and $taskLane -ne $Lane) { continue }

    $row = Read-UsageLog $log.FullName
    if (-not $row) { continue }
    if (-not $byTask.ContainsKey($taskId)) { $byTask[$taskId] = $row }
    else {
        $sum = $byTask[$taskId]
        $sum.Attempts += 1
        $sum.Calls += $row.Calls
        $sum.Input += $row.Input
        $sum.CacheRead += $row.CacheRead
        $sum.CacheWrite += $row.CacheWrite
        $sum.Output += $row.Output
        $sum.Thinking += $row.Thinking
        $sum.CliCost += $row.CliCost
        if ($row.Labels) {
            foreach ($key in @($row.Labels.Keys)) { Add-UsageBucket $sum.Labels $key $row.Labels[$key] }
        }
        if ($row.Models) {
            foreach ($key in @($row.Models.Keys)) { Add-UsageBucket $sum.Models $key $row.Models[$key] }
        }
    }
    $byTask[$taskId].Lane = $taskLane
    $byTask[$taskId].Task = $taskId
}

function Add-UsageTo([object]$Total, [object]$Row) {
    $Total.Attempts += $Row.Attempts
    $Total.Calls += $Row.Calls
    $Total.Input += $Row.Input
    $Total.CacheRead += $Row.CacheRead
    $Total.CacheWrite += $Row.CacheWrite
    $Total.Output += $Row.Output
    $Total.Thinking += $Row.Thinking
    $Total.CliCost += $Row.CliCost
}

$rows = @($byTask.Values | Sort-Object Lane, Task)
if ($Json) {
    # Keep the historical task-row shape for existing consumers.
    $jsonRows = @($rows | ForEach-Object {
            [pscustomobject]@{
                Task       = $_.Task
                Lane       = $_.Lane
                Attempts   = $_.Attempts
                Calls      = $_.Calls
                Input      = $_.Input
                CacheRead  = $_.CacheRead
                CacheWrite = $_.CacheWrite
                Output     = $_.Output
                Thinking   = $_.Thinking
                CliCost    = [Math]::Round($_.CliCost, 6)
            }
        })
    $jsonRows | ConvertTo-Json -Depth 4
    exit 0
}

if ($rows.Count -eq 0) {
    Write-Host 'no usage lines in the selected logs (a lane started before the usage capture does not write them)'
    exit 0
}

Write-Host 'Per task:'
$rows | Format-Table Task, Lane, Attempts, Calls, Input, CacheRead, CacheWrite, Output, Thinking, CliCost -AutoSize

Write-Host 'Per lane:'
$laneRows = @($rows | Group-Object Lane | Sort-Object { [int]$_.Name } | ForEach-Object {
        $label = if ([int]$_.Name -gt 0) { '(lane {0})' -f $_.Name } else { '(no lane)' }
        $sum = New-UsageRow -Task $label -Lane ([int]$_.Name) -Attempts 0 -Calls 0 -InputTokens 0 -CacheRead 0 -CacheWrite 0 -Output 0 -Thinking 0 -Cost 0
        foreach ($row in $_.Group) { Add-UsageTo $sum $row }
        $sum.CliCost = [Math]::Round($sum.CliCost, 6)
        $sum
    })
$laneRows | Format-Table Task, Attempts, Calls, Input, CacheRead, CacheWrite, Output, Thinking, CliCost -AutoSize

Write-Host 'Total:'
$total = New-UsageRow -Task '(total)' -Lane 0 -Attempts 0 -Calls 0 -InputTokens 0 -CacheRead 0 -CacheWrite 0 -Output 0 -Thinking 0 -Cost 0
foreach ($row in $rows) { Add-UsageTo $total $row }
$total.CliCost = [Math]::Round($total.CliCost, 6)
$total | Format-Table Task, Attempts, Calls, Input, CacheRead, CacheWrite, Output, Thinking, CliCost -AutoSize

$labelTotals = @{}
$modelTotals = @{}
foreach ($row in $rows) {
    if ($row.Labels) {
        foreach ($key in @($row.Labels.Keys)) {
            # Per-label rows come from `usage <label>:` lines.
            Add-UsageBucket $labelTotals $key $row.Labels[$key]
        }
    }
    if ($row.Models) {
        foreach ($key in @($row.Models.Keys)) { Add-UsageBucket $modelTotals $key $row.Models[$key] }
    }
}

if ($labelTotals.Count -gt 0) {
    Write-Host 'Per label:'
    @($labelTotals.Values | Sort-Object Name | ForEach-Object {
            $_.CliCost = [Math]::Round($_.CliCost, 6)
            $_
        }) | Format-Table Name, Calls, Input, CacheRead, CacheWrite, Output, Thinking, CliCost -AutoSize
}

if ($modelTotals.Count -gt 0) {
    Write-Host 'Per model:'
    @($modelTotals.Values | Sort-Object Name | ForEach-Object {
            [pscustomobject]@{
                Name       = $_.Name
                Calls      = $_.Calls
                Input      = $_.Input
                CacheRead  = $_.CacheRead
                CacheWrite = $_.CacheWrite
                Output     = $_.Output
                Thinking   = $_.Thinking
                CliCost    = ('{0:F6}' -f $_.CliCost)
            }
        }) | Format-Table Name, Calls, Input, CacheRead, CacheWrite, Output, Thinking, CliCost -AutoSize
}
