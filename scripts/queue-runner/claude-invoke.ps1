
function Write-ProcessOutput($Result) {
    if (-not $script:LogPath -or -not $Result) { return }
    try {
        Add-Content -LiteralPath $script:LogPath -Value '--- stdout ---' -Encoding utf8
        if ($Result.Stdout) { Add-Content -LiteralPath $script:LogPath -Value $Result.Stdout -Encoding utf8 }
        Add-Content -LiteralPath $script:LogPath -Value '--- stderr ---' -Encoding utf8
        if ($Result.Stderr) { Add-Content -LiteralPath $script:LogPath -Value $Result.Stderr -Encoding utf8 }
    } catch { }
}

# A Windows Job Object with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE reaps every
# descendant of an architect, including a tool shell whose `claude` parent has
# already exited. The type loads lazily so dot-sourcing this file stays free of
# side effects.
function New-FlexJobObject {
    # An in-place runner reload re-runs this file and resets the flag while the
    # Add-Type type survives in the session, so a second Add-Type would throw.
    # The loaded type is authoritative; the flag only skips the type lookup.
    if (-not $script:FlexJobObjectTypeLoaded -and -not ('FlexOdbcJobObject' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class FlexOdbcJobObject
{
    [StructLayout(LayoutKind.Sequential)]
    public struct JOBOBJECT_BASIC_LIMIT_INFORMATION
    {
        public long PerProcessUserTimeLimit;
        public long PerJobUserTimeLimit;
        public uint LimitFlags;
        public UIntPtr MinimumWorkingSetSize;
        public UIntPtr MaximumWorkingSetSize;
        public uint ActiveProcessLimit;
        public UIntPtr Affinity;
        public uint PriorityClass;
        public uint SchedulingClass;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct IO_COUNTERS
    {
        public ulong ReadOperationCount;
        public ulong WriteOperationCount;
        public ulong OtherOperationCount;
        public ulong ReadTransferCount;
        public ulong WriteTransferCount;
        public ulong OtherTransferCount;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION
    {
        public JOBOBJECT_BASIC_LIMIT_INFORMATION BasicLimitInformation;
        public IO_COUNTERS IoInfo;
        public UIntPtr ProcessMemoryLimit;
        public UIntPtr JobMemoryLimit;
        public UIntPtr PeakProcessMemoryUsed;
        public UIntPtr PeakJobMemoryUsed;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern IntPtr CreateJobObject(IntPtr securityAttributes, string name);

    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool SetInformationJobObject(IntPtr job, int infoClass, IntPtr info, uint length);

    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);

    [DllImport("kernel32.dll", SetLastError = true)]
    public static extern bool CloseHandle(IntPtr handle);

    public static bool SetKillOnClose(IntPtr job)
    {
        const int JobObjectExtendedLimitInformation = 9;
        const uint JobObjectLimitKillOnJobClose = 0x2000;
        var info = new JOBOBJECT_EXTENDED_LIMIT_INFORMATION();
        info.BasicLimitInformation.LimitFlags = JobObjectLimitKillOnJobClose;
        int length = Marshal.SizeOf(typeof(JOBOBJECT_EXTENDED_LIMIT_INFORMATION));
        IntPtr buffer = Marshal.AllocHGlobal(length);
        try
        {
            Marshal.StructureToPtr(info, buffer, false);
            return SetInformationJobObject(job, JobObjectExtendedLimitInformation, buffer, (uint)length);
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }
}
'@
        $script:FlexJobObjectTypeLoaded = $true
    }

    $handle = [FlexOdbcJobObject]::CreateJobObject([IntPtr]::Zero, $null)
    if ($handle -eq [IntPtr]::Zero) {
        throw ("CreateJobObject failed (win32 {0})" -f [System.Runtime.InteropServices.Marshal]::GetLastWin32Error())
    }
    if (-not [FlexOdbcJobObject]::SetKillOnClose($handle)) {
        $code = [System.Runtime.InteropServices.Marshal]::GetLastWin32Error()
        [void][FlexOdbcJobObject]::CloseHandle($handle)
        throw ("SetInformationJobObject failed (win32 {0})" -f $code)
    }
    return $handle
}

function Add-ProcessToFlexJobObject([IntPtr]$Job, [System.Diagnostics.Process]$Process) {
    # False means the assignment was refused (an outer job that forbids
    # nesting); the caller logs it and relies on the lane preflight sweep.
    try {
        return [FlexOdbcJobObject]::AssignProcessToJobObject($Job, $Process.Handle)
    } catch {
        return $false
    }
}

function Invoke-LanePreflightSweep([string]$LaneRoot) {
    # Fallback for a descendant that outlived its architect (the job object is
    # primary): stop stale flex_odbc-*/flex-odbc-* images under this lane's
    # target\ only, logging each PID and path. A process outside the lane is
    # never touched, and no match is a no-op. Returns the stopped processes so
    # the self-test can assert the scope.
    $target = [System.IO.Path]::GetFullPath((Join-Path $LaneRoot 'target'))
    $separator = [System.IO.Path]::DirectorySeparatorChar
    if (-not $target.EndsWith([string]$separator)) { $target += $separator }

    $stopped = @()
    $candidates = @(Get-Process -ErrorAction SilentlyContinue | Where-Object {
        $_.ProcessName -like 'flex_odbc-*' -or $_.ProcessName -like 'flex-odbc-*'
    })
    foreach ($candidate in $candidates) {
        $path = $null
        try { $path = $candidate.Path } catch { continue }
        if (-not $path) { continue }
        if (-not $path.StartsWith($target, [System.StringComparison]::OrdinalIgnoreCase)) { continue }
        try {
            Stop-Process -Id $candidate.Id -Force -ErrorAction Stop
            $stopped += [pscustomobject]@{ Id = $candidate.Id; Path = $path }
        } catch {
            Write-RunnerLog ("preflight sweep: could not stop pid {0} ({1}): {2}" -f $candidate.Id, $path, $_.Exception.Message)
        }
    }
    foreach ($entry in $stopped) {
        Write-RunnerLog ("preflight sweep: stopped stale {0} (pid {1})" -f $entry.Path, $entry.Id)
    }
    return $stopped
}

function ConvertFrom-ClaudeOutput([string]$Text) {
    # `claude -p --output-format json` prints one result object. Unwrap its
    # `result` text so callers that read the agent's message keep working, and
    # carry the usage fields for the task log. A killed process can leave
    # partial JSON; then the raw text is the result and usage is absent.
    $parsed = $null
    if ($Text) {
        try { $parsed = $Text | ConvertFrom-Json -ErrorAction Stop } catch { }
    }
    $isResult = $parsed -and $parsed.PSObject.Properties['type'] -and ([string]$parsed.type -eq 'result')
    if (-not $isResult) {
        return [pscustomobject]@{
            Text = $Text; Usage = $null; CostUsd = $null; ModelUsage = $null
            NumTurns = $null; DurationMs = $null
        }
    }
    $text = ''
    if ($parsed.PSObject.Properties['result'] -and $null -ne $parsed.result) { $text = [string]$parsed.result }
    $numTurns = $null
    $durationMs = $null
    if ($parsed.PSObject.Properties['num_turns'] -and $null -ne $parsed.num_turns) {
        try { $numTurns = [long]$parsed.num_turns } catch { }
    }
    if ($parsed.PSObject.Properties['duration_ms'] -and $null -ne $parsed.duration_ms) {
        try { $durationMs = [long]$parsed.duration_ms } catch { }
    }
    [pscustomobject]@{
        Text       = $text
        Usage      = $parsed.usage
        CostUsd    = $parsed.total_cost_usd
        ModelUsage = $parsed.modelUsage
        NumTurns   = $numTurns
        DurationMs = $durationMs
    }
}

function Get-UsageNumber($Usage, [string]$Name) {
    if (-not $Usage -or -not $Usage.PSObject.Properties[$Name]) { return [long]0 }
    $value = $Usage.$Name
    if ($null -eq $value) { return [long]0 }
    try { return [long]$value } catch { return [long]0 }
}

function Add-ClaudeUsage($Parsed, [string]$Label) {
    # One `usage` line per invocation, and a running per-attempt total that
    # Start-TaskLog resets. Token counts are what OpenRouter bills; the CLI's
    # own cost estimate is logged separately because a preset can carry a
    # provider price the first-party table does not know.
    # Per-model lines use the CLI `modelUsage` object (camelCase) so
    # queue-usage.ps1 can split a call across the main agent and subagent
    # tiers. The aggregate `usage <label>:` line stays unchanged.
    if (-not $Parsed) { return }
    $safeLabel = ([string]$Label).Trim()
    if (-not $safeLabel) { $safeLabel = 'unknown' }
    $safeLabel = ($safeLabel -replace '[^A-Za-z0-9._-]+', '-').Trim('-')
    if (-not $safeLabel) { $safeLabel = 'unknown' }
    if ($Parsed.ModelUsage) {
        foreach ($prop in @($Parsed.ModelUsage.PSObject.Properties)) {
            if (-not $prop -or -not $prop.Name -or -not $prop.Value) { continue }
            $entry = $prop.Value
            $modelInput = Get-UsageNumber $entry 'inputTokens'
            if ($modelInput -eq 0) { $modelInput = Get-UsageNumber $entry 'input_tokens' }
            $modelCacheRead = Get-UsageNumber $entry 'cacheReadInputTokens'
            if ($modelCacheRead -eq 0) { $modelCacheRead = Get-UsageNumber $entry 'cache_read_input_tokens' }
            $modelCacheWrite = Get-UsageNumber $entry 'cacheCreationInputTokens'
            if ($modelCacheWrite -eq 0) { $modelCacheWrite = Get-UsageNumber $entry 'cache_creation_input_tokens' }
            $modelOutput = Get-UsageNumber $entry 'outputTokens'
            if ($modelOutput -eq 0) { $modelOutput = Get-UsageNumber $entry 'output_tokens' }
            $modelThinking = Get-UsageNumber $entry 'thinkingTokens'
            if ($modelThinking -eq 0) { $modelThinking = Get-UsageNumber $entry 'thinking_tokens' }
            if ($modelThinking -eq 0) { $modelThinking = Get-UsageNumber $entry 'reasoningTokens' }
            $modelCost = 0.0
            foreach ($costName in @('costUSD', 'cost_usd', 'costUsd')) {
                if (-not $entry.PSObject.Properties[$costName] -or $null -eq $entry.$costName) { continue }
                try { $modelCost = [double]$entry.$costName; break } catch { }
            }
            $modelName = ([string]$prop.Name).Trim()
            if (-not $modelName) { $modelName = 'unknown' }
            $modelName = $modelName -replace '\s+', '_'
            Write-RunnerLog ([string]::Format([System.Globalization.CultureInfo]::InvariantCulture,
                    "usage-model {0} model={1} in={2} cache_read={3} cache_write={4} out={5} thinking={6} cli_cost_usd={7:F6}",
                    $safeLabel, $modelName, $modelInput, $modelCacheRead, $modelCacheWrite, $modelOutput, $modelThinking, $modelCost)) 'runner' 'usage'
        }
    }
    if ($null -ne $Parsed.NumTurns -or $null -ne $Parsed.DurationMs) {
        $turns = 0
        $duration = 0
        if ($null -ne $Parsed.NumTurns) { $turns = [long]$Parsed.NumTurns }
        if ($null -ne $Parsed.DurationMs) { $duration = [long]$Parsed.DurationMs }
        Write-RunnerLog ([string]::Format([System.Globalization.CultureInfo]::InvariantCulture,
                "usage-meta {0} turns={1} duration_ms={2}",
                $safeLabel, $turns, $duration)) 'runner' 'usage'
    }
    if (-not $Parsed.Usage) { return }
    $usage = $Parsed.Usage
    $inputTokens = Get-UsageNumber $usage 'input_tokens'
    $cacheRead = Get-UsageNumber $usage 'cache_read_input_tokens'
    $cacheWrite = Get-UsageNumber $usage 'cache_creation_input_tokens'
    $output = Get-UsageNumber $usage 'output_tokens'
    $thinking = 0
    if ($usage.PSObject.Properties['output_tokens_details'] -and $usage.output_tokens_details) {
        $thinking = Get-UsageNumber $usage.output_tokens_details 'thinking_tokens'
    }
    $cost = 0.0
    if ($null -ne $Parsed.CostUsd) { try { $cost = [double]$Parsed.CostUsd } catch { } }
    if (-not $script:UsageTotals) {
        $script:UsageTotals = [ordered]@{
            calls = 0; input = [long]0; cache_read = [long]0; cache_write = [long]0
            output = [long]0; thinking = [long]0; cost = 0.0
        }
    }
    $script:UsageTotals.calls = $script:UsageTotals.calls + 1
    $script:UsageTotals.input = $script:UsageTotals.input + $inputTokens
    $script:UsageTotals.cache_read = $script:UsageTotals.cache_read + $cacheRead
    $script:UsageTotals.cache_write = $script:UsageTotals.cache_write + $cacheWrite
    $script:UsageTotals.output = $script:UsageTotals.output + $output
    $script:UsageTotals.thinking = $script:UsageTotals.thinking + $thinking
    $script:UsageTotals.cost = $script:UsageTotals.cost + $cost
    # Invariant culture keeps the decimal point a dot, so queue-usage.ps1 can
    # parse the line on any machine culture.
    Write-RunnerLog ([string]::Format([System.Globalization.CultureInfo]::InvariantCulture,
            "usage {0}: in={1} cache_read={2} cache_write={3} out={4} thinking={5} cli_cost_usd={6:F6}",
            $safeLabel, $inputTokens, $cacheRead, $cacheWrite, $output, $thinking, $cost)) 'runner' 'usage'
}

function Format-UsageTotal($Totals) {
    if (-not $Totals -or $Totals.calls -le 0) { return '' }
    [string]::Format([System.Globalization.CultureInfo]::InvariantCulture,
        "usage total: calls={0} in={1} cache_read={2} cache_write={3} out={4} thinking={5} cli_cost_usd={6:F6}",
        $Totals.calls, $Totals.input, $Totals.cache_read, $Totals.cache_write,
        $Totals.output, $Totals.thinking, $Totals.cost)
}

function Invoke-Claude([string]$Brief, [int]$TimeoutMinutes, [string]$TaskId = '', [int]$StageTimeoutMinutes = 0, [string]$PermissionMode = 'acceptEdits', [string[]]$DisallowedTools = @(), [string]$Agent = '', [string]$Label = 'architect', [switch]$AbortWhenNotBlocked) {
    if (-not $script:ClaudePath) { $script:ClaudePath = Get-ClaudePath }
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $script:ClaudePath
    foreach ($arg in @('-p', $Brief, '--output-format', 'json', '--permission-mode', $PermissionMode)) {
        $psi.ArgumentList.Add($arg)
    }
    if ($Agent) {
        $psi.ArgumentList.Add('--agent')
        $psi.ArgumentList.Add($Agent)
    }
    if ($DisallowedTools -and $DisallowedTools.Count -gt 0) {
        $psi.ArgumentList.Add('--disallowedTools')
        foreach ($tool in $DisallowedTools) { $psi.ArgumentList.Add($tool) }
    }
    $psi.WorkingDirectory = $script:RepoRoot
    $psi.UseShellExecute = $false
    if ($TaskId) {
        $psi.Environment['FLEX_ODBC_QUEUE_TASK'] = $TaskId
    } elseif ($psi.Environment.ContainsKey('FLEX_ODBC_QUEUE_TASK')) {
        $psi.Environment.Remove('FLEX_ODBC_QUEUE_TASK')
    }
    $queueFile = ''
    if ($script:QueuePath) { $queueFile = [string]$script:QueuePath }
    elseif ($QueuePath) { $queueFile = [string]$QueuePath }
    if ($queueFile) {
        $psi.Environment['FLEX_ODBC_QUEUE_PATH'] = [System.IO.Path]::GetFullPath($queueFile)
    } elseif ($psi.Environment.ContainsKey('FLEX_ODBC_QUEUE_PATH')) {
        $psi.Environment.Remove('FLEX_ODBC_QUEUE_PATH')
    }
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true

    $proc = [System.Diagnostics.Process]::Start($psi)
    # Put the architect in a kill-on-close job object so every descendant dies
    # with it, even after a tool shell's parent has already exited. A failed
    # assignment (an outer job that forbids nesting) is a warning, not a
    # failure; the lane preflight sweep is the fallback.
    $jobHandle = [IntPtr]::Zero
    try {
        $jobHandle = New-FlexJobObject
    } catch {
        Write-Stamped ("warning: could not create the architect job object: {0}" -f $_.Exception.Message)
    }
    if ($jobHandle -ne [IntPtr]::Zero) {
        if (-not (Add-ProcessToFlexJobObject $jobHandle $proc)) {
            Write-Stamped ("warning: could not assign claude pid {0} to the architect job object (win32 {1}); the lane preflight sweep is the fallback" -f $proc.Id, [System.Runtime.InteropServices.Marshal]::GetLastWin32Error())
            [void][FlexOdbcJobObject]::CloseHandle($jobHandle)
            $jobHandle = [IntPtr]::Zero
        }
    }

    try {
        $stdout = $proc.StandardOutput.ReadToEndAsync()
        $stderr = $proc.StandardError.ReadToEndAsync()
        $started = [DateTime]::UtcNow
        $timedOut = $false
        $aborted = $false
        $reason = ''
        $progressSeen = 0
        $earlySubmitted = $false
        $conflictResult = $null
        $conflictBranch = ''
        if ($TaskId) {
            try {
                $initial = Find-Task (Read-Queue) $TaskId
                if ($initial -and $initial.PSObject.Properties['progress'] -and $initial.progress) {
                    $progressSeen = @($initial.progress).Count
                }
            } catch { }
        }

        while (-not $proc.HasExited) {
            # Wake as soon as the child exits, up to the same 10 s poll bound.
            try {
                [void]$proc.WaitForExit(10000)
            } catch {
                Start-Sleep -Seconds 10
            }
            $now = [DateTime]::UtcNow
            if (($now - $started).TotalMinutes -ge $TimeoutMinutes) {
                $timedOut = $true
                $reason = "task timeout after $TimeoutMinutes minutes"
                break
            }
            if ($TaskId) {
                $current = $null
                try { $current = Find-Task (Read-Queue) $TaskId } catch { }
                if ($AbortWhenNotBlocked -and (Test-TriageChildAborted $current)) {
                    $aborted = $true
                    $reason = if (-not $current) { 'task removed' } elseif ([string]$current.status -ne 'blocked') { 'task is {0}' -f $current.status } else { 'task settled' }
                    break
                }
                if ($current) {
                    $progress = @()
                    if ($current.PSObject.Properties['progress'] -and $current.progress) {
                        $progress = @($current.progress)
                    }
                    if ($progress.Count -lt $progressSeen) { $progressSeen = $progress.Count }
                    for ($i = $progressSeen; $i -lt $progress.Count; $i++) {
                        $entry = $progress[$i]
                        $logDetail = [string]$entry.detail
                        if ([string]$entry.event -eq 'pr-submitted' -and $current -and $current.pr) {
                            $logDetail += " ($($current.pr))"
                        }
                        $fields = Get-EventLogFields ([string]$entry.event) $current $logDetail
                        Write-RunnerLog $logDetail $fields.Actor $fields.Stage
                    }
                    $progressSeen = $progress.Count

                    if (-not $earlySubmitted -and (Test-EarlyPrSubmit $current $earlySubmitted)) {
                        $earlyResult = Invoke-EarlyPrSubmit $TaskId
                        if ($earlyResult -and $earlyResult.Submitted) {
                            $earlySubmitted = $true
                            if ((Get-EarlyPrSubmitAction $earlyResult) -eq 'abort') {
                                $conflictResult = $earlyResult
                                $conflictBranch = if ($current.PSObject.Properties['branch']) { [string]$current.branch } else { '' }
                                break
                            }
                        }
                    }

                    if ($StageTimeoutMinutes -gt 0 -and $current.claimed_at) {
                        try {
                            $lastCheckpoint = ConvertTo-UtcDateTime $current.claimed_at
                            if (($now - $lastCheckpoint).TotalMinutes -ge $StageTimeoutMinutes) {
                                $timedOut = $true
                                $reason = "stage timeout after $StageTimeoutMinutes minutes without a queue checkpoint"
                                break
                            }
                        } catch { }
                    }
                }
            }
        }

        if ($timedOut -or $aborted -or $null -ne $conflictResult) { try { $proc.Kill($true) } catch { } }
        $proc.WaitForExit()

        # Close the job handle before reading the pipes: closing it kills any
        # descendant that inherited the redirected pipe's write end, so the
        # read cannot block on a handle the finally would never reach. Zero the
        # handle so the finally does not close it twice.
        if ($jobHandle -ne [IntPtr]::Zero) {
            [void][FlexOdbcJobObject]::CloseHandle($jobHandle)
            $jobHandle = [IntPtr]::Zero
        }
        # Belt and braces: the drain is bounded, so a pipe a descendant still
        # holds cannot hang the lane; the partial text is kept.
        $stdoutText = Get-BoundedReadResult $stdout $proc.StandardOutput 10
        $stderrText = Get-BoundedReadResult $stderr $proc.StandardError 10
        $parsed = ConvertFrom-ClaudeOutput $stdoutText
        Add-ClaudeUsage $parsed $Label

        if ($null -ne $conflictResult) {
            $repaired = $false
            $repairReason = ''
            try {
                $repair = Invoke-EarlyPrConflictRepair -TaskId $TaskId -PrNumber ([string]$conflictResult.PrNumber) -Branch $conflictBranch
                if ((Get-EarlyPrRepairDecision $repair) -eq 'restart') {
                    $repaired = $true
                } else {
                    $repairReason = if ($repair.Reason) { [string]$repair.Reason } else { 'early PR conflict repair did not confirm a repair' }
                }
            } catch {
                $repairReason = $_.Exception.Message
            }
            if ($repaired) {
                return Invoke-Claude -Brief $Brief -TimeoutMinutes $TimeoutMinutes -TaskId $TaskId `
                    -StageTimeoutMinutes $StageTimeoutMinutes -PermissionMode $PermissionMode `
                    -DisallowedTools $DisallowedTools -Agent $Agent -Label $Label `
                    -AbortWhenNotBlocked:$AbortWhenNotBlocked
            }
            $failure = 'early PR #{0} conflict repair failed: {1}' -f $conflictResult.PrNumber, $repairReason
            Write-RunnerLog ('    ' + $failure)
            return [pscustomobject]@{
                TimedOut   = $false
                Aborted    = $false
                Reason     = $failure
                ExitCode   = 1
                Stdout     = $parsed.Text
                Stderr     = $repairReason
                Usage      = $parsed.Usage
                CostUsd    = $parsed.CostUsd
                ModelUsage = $parsed.ModelUsage
            }
        }

        return [pscustomobject]@{
            TimedOut   = $timedOut
            Aborted    = $aborted
            Reason     = $reason
            ExitCode   = $proc.ExitCode
            Stdout     = $parsed.Text
            Stderr     = $stderrText
            Usage      = $parsed.Usage
            CostUsd    = $parsed.CostUsd
            ModelUsage = $parsed.ModelUsage
        }
    } finally {
        # Closing the last job handle kills any descendant still in the job.
        if ($jobHandle -ne [IntPtr]::Zero) {
            [void][FlexOdbcJobObject]::CloseHandle($jobHandle)
        }
    }
}
