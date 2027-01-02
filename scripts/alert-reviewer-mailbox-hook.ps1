# Parent-side Agent PostToolUse hook. SubagentStop additionalContext is
# delivered to the subagent, not the architect. When a reviewer Agent call
# returns a finished summary, this hook reads that reviewer's receipt and
# injects a short persist status into the parent conversation.
$ErrorActionPreference = 'Stop'

function Write-ParentContext([string]$Message) {
    $payload = @{
        hookSpecificOutput = @{
            hookEventName = 'PostToolUse'
            additionalContext = $Message
        }
    } | ConvertTo-Json -Compress
    [Console]::Out.WriteLine($payload)
}

$raw = [Console]::In.ReadToEnd()
if (-not $raw) { exit 0 }

try {
    $hook = $raw | ConvertFrom-Json
} catch {
    exit 0
}

$toolName = [string]$hook.tool_name
if ($toolName -ne 'Agent' -and $toolName -ne 'Task') { exit 0 }

# Tool events inside a reviewer stay in that subagent. The architect is the parent.
$callerType = [string]$hook.agent_type
if ($callerType -eq 'task-reviewer' -or $callerType -eq 'second-family-reviewer') { exit 0 }

$spawned = ''
if ($hook.PSObject.Properties['tool_input'] -and $hook.tool_input) {
    foreach ($name in @('subagent_type', 'agent_type', 'agent')) {
        if ($hook.tool_input.PSObject.Properties[$name] -and $hook.tool_input.$name) {
            $spawned = [string]$hook.tool_input.$name
            break
        }
    }
}
if ($spawned -ne 'task-reviewer' -and $spawned -ne 'second-family-reviewer') { exit 0 }

$taskId = [string]$env:FLEX_ODBC_QUEUE_TASK
$queuePath = [string]$env:FLEX_ODBC_QUEUE_PATH
if (-not $taskId -and -not $queuePath) { exit 0 }
if (-not $taskId -or -not $queuePath -or -not [System.IO.Path]::IsPathRooted($queuePath)) {
    Write-ParentContext 'Mailbox persist did not run: queue context is inconsistent. This is not a clean review. Do not checkpoint reviewer-done.'
    exit 0
}

$resultText = ''
if ($hook.PSObject.Properties['tool_response']) { $resultText = [string]$hook.tool_response }
elseif ($hook.PSObject.Properties['tool_result']) { $resultText = [string]$hook.tool_result }
# A background Agent call can return before the reviewer finishes. Only
# judge the receipt after the short summary is in the tool result.
if ($resultText -notmatch '(?im)^\s*status:\s*(clean|findings)\s*$') { exit 0 }

. (Join-Path $PSScriptRoot 'queue-runner\queue-store.ps1')
$receipt = Read-ReviewerMailboxPersistReceipt $taskId $queuePath $spawned ''
if (-not $receipt) {
    Write-ParentContext ("Mailbox persist receipt review-persist-{0}.json is missing. This is not a clean review. Do not checkpoint reviewer-done." -f $spawned)
    exit 0
}
$status = [string]$receipt.status
if ($status -eq 'pending' -or $status -eq 'failed' -or ($status -ne 'clean' -and $status -ne 'findings')) {
    $detail = [string]$receipt.detail
    Write-ParentContext ("Mailbox persist receipt for {0} is {1}. {2} This is not a clean review. Do not checkpoint reviewer-done." -f $spawned, $status, $detail)
    exit 0
}
exit 0
