# Persist task-reviewer / second-family-reviewer findings into the per-task
# mailbox. The reviewer stays read-only. A SubagentStop hook or a manual
# caller runs this script with the current-round finding text.
#
#   .\scripts\persist-reviewer-mailbox.ps1 -TaskId <id> -QueuePath <absolute tasks.json> -ReportPath <file>
#   .\scripts\persist-reviewer-mailbox.ps1 -TaskId <id> -QueuePath <absolute tasks.json> -Report <text>
#
# -QueuePath is required. The script never defaults to the current worktree.
param(
    [string]$TaskId = '',
    [Parameter(Mandatory = $true)][string]$QueuePath,
    [string]$ReportPath = '',
    [string]$Report = '',
    [string]$Summary = '',
    [string]$AgentId = '',
    [string]$AgentType = ''
)

$ErrorActionPreference = 'Stop'
if (-not $TaskId) { $TaskId = [string]$env:FLEX_ODBC_QUEUE_TASK }
if (-not $TaskId) { throw 'TaskId is required; set -TaskId or FLEX_ODBC_QUEUE_TASK' }
if (-not $QueuePath) { $QueuePath = [string]$env:FLEX_ODBC_QUEUE_PATH }
if (-not $QueuePath) { throw 'QueuePath is required; refusing to write a worktree mailbox' }
if (-not [System.IO.Path]::IsPathRooted($QueuePath)) {
    throw "QueuePath must be absolute: $QueuePath"
}
$QueuePath = [System.IO.Path]::GetFullPath($QueuePath)

. (Join-Path $PSScriptRoot 'queue-runner\queue-store.ps1')

if (-not $Report) {
    if ($ReportPath) {
        if (-not (Test-Path -LiteralPath $ReportPath)) { throw "report file is missing: $ReportPath" }
        $Report = [System.IO.File]::ReadAllText($ReportPath)
    }
}
if (-not $Report -and -not $Summary) { throw 'reviewer report is empty' }

$written = @()
if ($Report) {
    $written = @(Save-ReviewerMailboxFindings -TaskId $TaskId -Report $Report -QueueFile $QueuePath)
}
$summaryCount = Get-ReviewerSummaryCount $Summary
if ($null -ne $summaryCount -and $summaryCount -ne $written.Count) {
    throw ("finding count mismatch: summary {0}, persisted {1}" -f $summaryCount, $written.Count)
}
if ($Summary -match '(?i)security:\s*yes' -or $Summary -match '(?i)\bsecurity\b') {
    $hasSecurity = $false
    foreach ($path in $written) {
        $parsed = ConvertFrom-TaskMailboxMessage $path
        if ($parsed -and ($parsed.body -match '(?i)security:' -or $parsed.refs -match '(?i)security')) { $hasSecurity = $true }
    }
    if ($written.Count -gt 0 -and -not $hasSecurity -and $Summary -match '(?i)security:\s*yes') {
        throw 'summary flags a security finding but no persisted finding is marked security'
    }
}

$status = if ($written.Count -eq 0) { 'clean' } else { 'findings' }
[void](Write-ReviewerMailboxPersistReceipt -TaskId $TaskId -QueueFile $QueuePath -Status $status -AgentId $AgentId -AgentType $AgentType -FindingCount $written.Count)
foreach ($path in $written) {
    Write-Output $path
}
