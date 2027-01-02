# SubagentStop hook: persist reviewer findings from the subagent transcript.
# Reads hook JSON on stdin. Ignores unrelated agent types. Never writes to a
# worktree mailbox when queue context is missing.
$ErrorActionPreference = 'Stop'

function Write-HookAlert([string]$Message) {
    [Console]::Error.WriteLine($Message)
    $payload = @{
        hookSpecificOutput = @{
            hookEventName = 'SubagentStop'
            additionalContext = $Message
        }
    } | ConvertTo-Json -Compress
    [Console]::Out.WriteLine($payload)
}

$raw = [Console]::In.ReadToEnd()
if (-not $raw) {
    Write-HookAlert 'mailbox persist failed: SubagentStop hook received no input'
    exit 1
}

try {
    $hook = $raw | ConvertFrom-Json
} catch {
    Write-HookAlert 'mailbox persist failed: SubagentStop hook input is not JSON'
    exit 1
}

$agentType = [string]$hook.agent_type
if ($agentType -ne 'task-reviewer' -and $agentType -ne 'second-family-reviewer') {
    exit 0
}

$taskId = [string]$env:FLEX_ODBC_QUEUE_TASK
$queuePath = [string]$env:FLEX_ODBC_QUEUE_PATH
if (-not $taskId -or -not $queuePath) {
    Write-HookAlert 'mailbox persist failed: FLEX_ODBC_QUEUE_TASK or FLEX_ODBC_QUEUE_PATH is missing'
    exit 1
}
if (-not [System.IO.Path]::IsPathRooted($queuePath)) {
    Write-HookAlert "mailbox persist failed: FLEX_ODBC_QUEUE_PATH is not absolute: $queuePath"
    exit 1
}

$transcript = [string]$hook.agent_transcript_path
if (-not $transcript) {
    Write-HookAlert 'mailbox persist failed: agent_transcript_path is missing; transcript_path is the parent session and is not used'
    exit 1
}

. (Join-Path $PSScriptRoot 'queue-runner\queue-store.ps1')

$summary = [string]$hook.last_assistant_message
$texts = @()
$lastError = ''
for ($attempt = 1; $attempt -le 10; $attempt++) {
    try {
        $texts = @(Get-SubagentTranscriptAssistantTexts $transcript)
        $joined = ($texts -join "`n")
        if ($summary -and $joined -and $joined.Contains($summary.Trim())) { break }
        if (-not $summary -and $texts.Count -gt 0) { break }
    } catch {
        $lastError = $_.Exception.Message
    }
    Start-Sleep -Milliseconds 200
}
if ($texts.Count -eq 0) {
    $detail = if ($lastError) { $lastError } else { 'subagent transcript has no assistant text for this round' }
    try {
        [void](Write-ReviewerMailboxPersistReceipt -TaskId $taskId -QueueFile $queuePath -Status 'failed' -AgentId ([string]$hook.agent_id) -AgentType $agentType -Detail $detail)
    } catch { }
    Write-HookAlert ("mailbox persist failed: {0}" -f $detail)
    exit 1
}

$earlier = @()
if ($texts.Count -gt 1) { $earlier = $texts[0..($texts.Count - 2)] }
$report = ($earlier -join "`n")
if (-not $summary -and $texts.Count -gt 0) { $summary = [string]$texts[-1] }

try {
    $persist = Join-Path $PSScriptRoot 'persist-reviewer-mailbox.ps1'
    $persistArgs = @{
        TaskId = $taskId
        QueuePath = $queuePath
        Report = $report
        Summary = $summary
        AgentId = [string]$hook.agent_id
        AgentType = $agentType
    }
    & $persist @persistArgs | Out-Null
    exit 0
} catch {
    try {
        [void](Write-ReviewerMailboxPersistReceipt -TaskId $taskId -QueueFile $queuePath -Status 'failed' -AgentId ([string]$hook.agent_id) -AgentType $agentType -Detail $_.Exception.Message)
    } catch { }
    Write-HookAlert ("mailbox persist failed: {0}" -f $_.Exception.Message)
    exit 1
}
