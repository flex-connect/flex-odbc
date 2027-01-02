# Persist task-reviewer / second-family-reviewer findings into the per-task
# mailbox. The reviewer stays read-only. A SubagentStop hook or a manual
# caller runs this script with the current-round finding text.
#
#   .\scripts\queue-runner\persist-reviewer-mailbox.ps1 -TaskId <id> -QueuePath <absolute tasks.json> -ReportPath <file>
#   .\scripts\queue-runner\persist-reviewer-mailbox.ps1 -TaskId <id> -QueuePath <absolute tasks.json> -Report <text>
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

. (Join-Path $PSScriptRoot 'queue-store.ps1')

if (-not $Report) {
    if ($ReportPath) {
        if (-not (Test-Path -LiteralPath $ReportPath)) { throw "report file is missing: $ReportPath" }
        $Report = [System.IO.File]::ReadAllText($ReportPath)
    }
}
if (-not $Summary) { throw 'reviewer summary is required' }
$parsedSummary = ConvertFrom-ReviewerSummary $Summary

$written = @()
if ($Report) {
    $written = @(Save-ReviewerMailboxFindings -TaskId $TaskId -Report $Report -QueueFile $QueuePath)
}
if ($parsedSummary.count -ne $written.Count) {
    throw ("finding count mismatch: summary {0}, persisted {1}" -f $parsedSummary.count, $written.Count)
}
$hasSecurity = $false
foreach ($path in $written) {
    $parsed = ConvertFrom-TaskMailboxMessage $path
    if ($parsed -and ($parsed.body -match '(?im)(^|\n)\s*security:\s*(low|medium|high|critical)\b' -or $parsed.refs -match '(?i)security:')) {
        $hasSecurity = $true
    }
}
if ($parsedSummary.security -ne 'none' -and -not $hasSecurity) {
    throw 'summary flags a security finding but no persisted finding uses security: <severity>'
}
if ($parsedSummary.security -eq 'none' -and $hasSecurity) {
    throw 'persisted finding is marked security but the summary says security: none'
}

$status = if ($written.Count -eq 0) { 'clean' } else { 'findings' }
[void](Write-ReviewerMailboxPersistReceipt -TaskId $TaskId -QueueFile $QueuePath -Status $status -AgentId $AgentId -AgentType $AgentType -FindingCount $written.Count)
foreach ($path in $written) {
    Write-Output $path
}
