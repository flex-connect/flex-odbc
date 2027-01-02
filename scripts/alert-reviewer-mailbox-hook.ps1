# Parent-side Agent PostToolUse hook. SubagentStop additionalContext is
# delivered to the subagent, not the architect. A completed Agent response is
# an object with status, agentId, and content. Background launches return
# status async_launched before the reviewer finishes; the architect then reads
# the receipt directly when the reviewer result arrives.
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

function Get-AgentResponseKind($Response) {
    if ($null -eq $Response) { return 'unknown' }
    if ($Response -is [string]) { return 'text' }
    if ($Response.PSObject.Properties['status']) {
        $status = [string]$Response.status
        if ($status -eq 'async_launched' -or $status -eq 'remote_launched') { return 'background' }
    }
    if ($Response.PSObject.Properties['content']) { return 'text' }
    return 'unknown'
}

function Get-AgentResponseText($Response) {
    if ($null -eq $Response) { return '' }
    if ($Response -is [string]) { return $Response }
    if ($Response.PSObject.Properties['content']) {
        $content = $Response.content
        if ($content -is [string]) { return $content }
        $parts = @()
        foreach ($part in @($content)) {
            if ($null -eq $part) { continue }
            if ($part -is [string]) { $parts += $part; continue }
            if ($part.PSObject.Properties['text']) { $parts += [string]$part.text }
        }
        return ($parts -join "`n")
    }
    return ''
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

$response = $null
if ($hook.PSObject.Properties['tool_response']) { $response = $hook.tool_response }
elseif ($hook.PSObject.Properties['tool_result']) { $response = $hook.tool_result }

$agentId = ''
$status = ''
if ($response -and $response -isnot [string]) {
    if ($response.PSObject.Properties['agentId']) { $agentId = [string]$response.agentId }
    if ($response.PSObject.Properties['status']) { $status = [string]$response.status }
}
# A background Agent call returns before the reviewer finishes. The architect
# reads the receipt when the later reviewer result arrives.
if ($status -eq 'async_launched' -or $status -eq 'remote_launched') { exit 0 }

$resultText = Get-AgentResponseText $response
. (Join-Path $PSScriptRoot 'queue-runner\queue-store.ps1')

$responseKind = Get-AgentResponseKind $response

$receipt = $null
if ($agentId) {
    $receipt = Read-ReviewerMailboxPersistReceipt $taskId $queuePath $spawned $agentId
    if (-not $receipt) {
        $typeReceipt = Read-ReviewerMailboxPersistReceipt $taskId $queuePath $spawned ''
        # A type-only receipt counts only when it names this reviewer. An empty
        # agent_id cannot be tied to the current Agent response.
        if ($typeReceipt -and [string]$typeReceipt.agent_id -eq $agentId) {
            $receipt = $typeReceipt
        }
    }
} else {
    # Legacy string responses have no agent id. The type-only receipt is the
    # only available record.
    $receipt = Read-ReviewerMailboxPersistReceipt $taskId $queuePath $spawned ''
}

$summaryOk = $true
if ($responseKind -eq 'text') {
    try {
        [void](ConvertFrom-ReviewerSummary $resultText)
    } catch {
        $summaryOk = $false
    }
}

if (-not $receipt) {
    Write-ParentContext ("Mailbox persist receipt review-persist-{0}.json is missing. This is not a clean review. Do not checkpoint reviewer-done." -f $spawned)
    exit 0
}
$receiptStatus = [string]$receipt.status
if ($receiptStatus -eq 'pending' -or $receiptStatus -eq 'failed' -or ($receiptStatus -ne 'clean' -and $receiptStatus -ne 'findings')) {
    $detail = [string]$receipt.detail
    Write-ParentContext ("Mailbox persist receipt for {0} is {1}. {2} This is not a clean review. Do not checkpoint reviewer-done." -f $spawned, $receiptStatus, $detail)
    exit 0
}
if ($responseKind -ne 'text') {
    Write-ParentContext ("Agent response shape for {0} is unrecognized, so the final summary could not be checked. This is not a clean review. Do not checkpoint reviewer-done." -f $spawned)
    exit 0
}
if (-not $summaryOk) {
    Write-ParentContext ("Reviewer final text for {0} is not a valid status, count, security, outcome summary. This is not a clean review. Do not checkpoint reviewer-done." -f $spawned)
    exit 0
}
exit 0
