# Persist task-reviewer / second-family-reviewer findings into the per-task
# mailbox. The reviewer stays read-only; a SubagentStop hook or the architect
# runs this script with the reviewer report.
#
#   .\scripts\persist-reviewer-mailbox.ps1 -TaskId <id> -QueuePath <tasks.json> -ReportPath <file>
#   Get-Content report.txt -Raw | .\scripts\persist-reviewer-mailbox.ps1 -TaskId <id> -QueuePath <tasks.json>
param(
    [Parameter(Mandatory = $true)][string]$TaskId,
    [string]$QueuePath = '',
    [string]$ReportPath = '',
    [string]$Report = ''
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot
if (-not $QueuePath) {
    $QueuePath = Join-Path $RepoRoot '.local\queue\tasks.json'
}
$QueuePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($QueuePath)

. (Join-Path $PSScriptRoot 'queue-runner\queue-store.ps1')

if (-not $Report) {
    if ($ReportPath) {
        $Report = [System.IO.File]::ReadAllText($ReportPath)
    } else {
        $Report = [Console]::In.ReadToEnd()
    }
}
if (-not $Report) { throw 'reviewer report is empty' }

$written = @(Save-ReviewerMailboxFindings -TaskId $TaskId -Report $Report -QueueFile $QueuePath)
foreach ($path in $written) {
    Write-Output $path
}
