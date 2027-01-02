# Reviewer mailbox hook. SubagentStart writes a pending receipt for this
# agent. SubagentStop reads agent_transcript_path and persists findings.
# additionalContext from SubagentStop goes to the subagent, not the parent
# architect. Failures are recorded on the receipt; the parent Agent
# PostToolUse hook reports them to the architect.
$ErrorActionPreference = 'Stop'

function Write-HookFailure([string]$Message) {
    [Console]::Error.WriteLine($Message)
}

function Get-QueueHookContext {
    $taskId = [string]$env:FLEX_ODBC_QUEUE_TASK
    $queuePath = [string]$env:FLEX_ODBC_QUEUE_PATH
    if (-not $taskId -and -not $queuePath) {
        return [pscustomobject]@{ Skip = $true; TaskId = ''; QueuePath = '' }
    }
    if (-not $taskId -or -not $queuePath) {
        throw 'mailbox persist failed: queue context is inconsistent; FLEX_ODBC_QUEUE_TASK and FLEX_ODBC_QUEUE_PATH must both be set'
    }
    if (-not [System.IO.Path]::IsPathRooted($queuePath)) {
        throw "mailbox persist failed: FLEX_ODBC_QUEUE_PATH is not absolute: $queuePath"
    }
    [pscustomobject]@{ Skip = $false; TaskId = $taskId; QueuePath = [System.IO.Path]::GetFullPath($queuePath) }
}

$raw = [Console]::In.ReadToEnd()
if (-not $raw) {
    Write-HookFailure 'mailbox persist failed: hook received no input'
    exit 1
}

try {
    $hook = $raw | ConvertFrom-Json
} catch {
    Write-HookFailure 'mailbox persist failed: hook input is not JSON'
    exit 1
}

$agentType = [string]$hook.agent_type
if ($agentType -ne 'task-reviewer' -and $agentType -ne 'second-family-reviewer') {
    exit 0
}

try {
    $queue = Get-QueueHookContext
} catch {
    Write-HookFailure $_.Exception.Message
    exit 1
}
if ($queue.Skip) { exit 0 }

. (Join-Path $PSScriptRoot 'queue-runner\queue-store.ps1')

$eventName = [string]$hook.hook_event_name
$agentId = [string]$hook.agent_id

if ($eventName -eq 'SubagentStart') {
    try {
        [void](Write-ReviewerMailboxPersistReceipt -TaskId $queue.TaskId -QueueFile $queue.QueuePath -Status 'pending' -AgentId $agentId -AgentType $agentType -Detail 'reviewer started')
        exit 0
    } catch {
        Write-HookFailure ("mailbox persist failed: {0}" -f $_.Exception.Message)
        exit 1
    }
}

if ($eventName -and $eventName -ne 'SubagentStop') {
    exit 0
}

$transcript = [string]$hook.agent_transcript_path
if (-not $transcript) {
    $detail = 'agent_transcript_path is missing; transcript_path is the parent session and is not used'
    try {
        [void](Write-ReviewerMailboxPersistReceipt -TaskId $queue.TaskId -QueueFile $queue.QueuePath -Status 'failed' -AgentId $agentId -AgentType $agentType -Detail $detail)
    } catch { }
    Write-HookFailure ("mailbox persist failed: {0}" -f $detail)
    exit 1
}

$summary = [string]$hook.last_assistant_message
if (-not $summary -or -not $summary.Trim()) {
    $detail = 'last_assistant_message is missing; the review transcript is incomplete'
    try {
        [void](Write-ReviewerMailboxPersistReceipt -TaskId $queue.TaskId -QueueFile $queue.QueuePath -Status 'failed' -AgentId $agentId -AgentType $agentType -Detail $detail)
    } catch { }
    Write-HookFailure ("mailbox persist failed: {0}" -f $detail)
    exit 1
}

$texts = @()
$lastError = ''
$sawSummary = $false
for ($attempt = 1; $attempt -le 10; $attempt++) {
    try {
        $texts = @(Get-SubagentTranscriptAssistantTexts $transcript)
        if ($texts.Count -gt 0 -and ([string]$texts[-1]).Trim() -eq $summary.Trim()) {
            $sawSummary = $true
            break
        }
        if ($texts.Count -gt 0) {
            $joined = ($texts -join "`n")
            if ($joined.Contains($summary.Trim()) -and ([string]$texts[-1]).Contains($summary.Trim())) {
                $sawSummary = $true
                break
            }
        }
    } catch {
        $lastError = $_.Exception.Message
    }
    Start-Sleep -Milliseconds 200
}
if (-not $sawSummary) {
    $detail = if ($lastError) { $lastError } else { 'subagent transcript does not yet contain the current final summary' }
    try {
        [void](Write-ReviewerMailboxPersistReceipt -TaskId $queue.TaskId -QueueFile $queue.QueuePath -Status 'failed' -AgentId $agentId -AgentType $agentType -Detail $detail)
    } catch { }
    Write-HookFailure ("mailbox persist failed: {0}" -f $detail)
    exit 1
}

$earlier = @()
if ($texts.Count -gt 1) { $earlier = $texts[0..($texts.Count - 2)] }
$report = ($earlier -join "`n")

try {
    $persist = Join-Path $PSScriptRoot 'persist-reviewer-mailbox.ps1'
    $persistArgs = @{
        TaskId = $queue.TaskId
        QueuePath = $queue.QueuePath
        Report = $report
        Summary = $summary
        AgentId = $agentId
        AgentType = $agentType
    }
    & $persist @persistArgs | Out-Null
    exit 0
} catch {
    try {
        [void](Write-ReviewerMailboxPersistReceipt -TaskId $queue.TaskId -QueueFile $queue.QueuePath -Status 'failed' -AgentId $agentId -AgentType $agentType -Detail $_.Exception.Message)
    } catch { }
    Write-HookFailure ("mailbox persist failed: {0}" -f $_.Exception.Message)
    exit 1
}
