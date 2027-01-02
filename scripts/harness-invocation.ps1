# Shared harness launch helpers for the CI sample-conformance run and the local
# sample tiers in test.ps1. A `--sidecar` value is itself a command line that
# the harness re-splits with CommandLineToArgvW before spawning, so an
# already-quoted executable path must arrive as exactly one argv element.
#
# None of these helpers invoke a native command with `&`. Each assembles the
# child command line itself with the C runtime quoting rules and hands the one
# prepopulated string to ProcessStartInfo, so the first parse does not depend
# on the host's `$PSNativeCommandArgumentPassing` mode (Legacy, Standard, or
# Windows, or a host that has no such preference).
#
# Build the single `--sidecar` argv element: the prefix (for example `dotnet`)
# followed by the quoted executable path. The harness re-splits this value, so
# the quotes keep a path with spaces as one token.
function New-SidecarCommandLine {
    param([string]$Prefix, [string]$Path)
    if ($Prefix) { $Prefix + ' "' + $Path + '"' } else { '"' + $Path + '"' }
}

# Escape one argument token with the C runtime's command-line quoting rules so
# the child sees exactly this string as one argv element. A token with no
# whitespace or quote passes through unchanged; otherwise it is wrapped in
# quotes and its embedded quotes are backslash-escaped (backslashes before a
# quote doubled). For example `"C:\a b\x.exe"` becomes `"\"C:\a b\x.exe\""`,
# which CommandLineToArgvW reads back as the quoted path.
function ConvertTo-CommandLineArgument {
    param([AllowEmptyString()][string]$Argument)
    if ($Argument -notmatch '[\s"]') { return $Argument }
    $builder = New-Object System.Text.StringBuilder
    [void]$builder.Append('"')
    $backslashes = 0
    foreach ($character in $Argument.ToCharArray()) {
        if ($character -eq '\') {
            $backslashes++
            continue
        }
        if ($character -eq '"') {
            [void]$builder.Append([char]'\', (2 * $backslashes + 1))
            [void]$builder.Append('"')
            $backslashes = 0
            continue
        }
        if ($backslashes -gt 0) {
            [void]$builder.Append([char]'\', $backslashes)
            $backslashes = 0
        }
        [void]$builder.Append($character)
    }
    if ($backslashes -gt 0) {
        [void]$builder.Append([char]'\', (2 * $backslashes))
    }
    [void]$builder.Append('"')
    return $builder.ToString()
}

# Read a redirected pipe to completion within a bound. A descendant that
# inherited the pipe's write end keeps it open after the child exits, so an
# unbounded `.Result` would hang the caller. On expiry, close the reader to
# fault the pending read and keep whatever text was already read (possibly
# empty). `$Task` is the ReadToEndAsync task and `$Reader` its stream reader.
function Get-BoundedReadResult {
    param(
        $Task,
        [System.IO.TextReader]$Reader,
        [int]$BudgetSeconds
    )
    if ($null -eq $Task) { return '' }
    if ([System.Threading.Tasks.Task]::WaitAny(@($Task), $BudgetSeconds * 1000) -lt 0) {
        try { $Reader.Dispose() } catch { }
        if ([System.Threading.Tasks.Task]::WaitAny(@($Task), 1000) -lt 0) { return '' }
    }
    try { return [string]($Task.GetAwaiter().GetResult()) } catch { return '' }
}

# Run one command in its own process from a CRT-escaped command line and write
# the child's merged stdout and stderr to a log file. The parallel tier runner
# uses this in place of `& $FilePath @arguments *> $LogFile`, whose native
# marshalling can split a pre-quoted `--sidecar` value on a Legacy host.
# Returns the child's exit code.
#
# `-TimeoutSeconds` bounds the child: 0 keeps the caller's old unbounded wait,
# and any positive value kills the whole process tree on expiry, appends one
# `[timeout] <JobName>: killed after <n>s (process tree)` line to the log, and
# returns 124 so a wedged job fails the gate instead of blocking it. `-JobName`
# defaults to the log file's base name. `-PidFile` records the child's PID as
# soon as it starts so a caller that loses its helper runspace can still kill
# the process tree.
function Invoke-Process {
    param(
        [Parameter(Mandatory)][string]$FilePath,
        [string[]]$Arguments = @(),
        [string]$WorkingDirectory,
        [Parameter(Mandatory)][string]$LogFile,
        [int]$TimeoutSeconds = 0,
        [string]$JobName,
        [string]$PidFile = ''
    )

    if (-not $JobName) {
        $JobName = [System.IO.Path]::GetFileNameWithoutExtension($LogFile)
    }

    $commandLine = (@($Arguments) | ForEach-Object { ConvertTo-CommandLineArgument $_ }) -join ' '

    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $FilePath
    $startInfo.Arguments = $commandLine
    $startInfo.UseShellExecute = $false
    $startInfo.CreateNoWindow = $true
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $startInfo.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $startInfo.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    if ($WorkingDirectory) {
        $startInfo.WorkingDirectory = $WorkingDirectory
    }

    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $startInfo
    [void]$process.Start()
    if ($PidFile) {
        try {
            [System.IO.File]::WriteAllText($PidFile, [string]$process.Id)
        } catch {
            try { $process.Kill($true) } catch { }
            try { $process.WaitForExit() } catch { }
            $process.Dispose()
            throw
        }
    }
    # Drain both pipes concurrently so a large stream cannot block the child,
    # then write stdout followed by stderr to the one log file.
    $stdoutTask = $process.StandardOutput.ReadToEndAsync()
    $stderrTask = $process.StandardError.ReadToEndAsync()
    $timedOut = $false
    if ($TimeoutSeconds -gt 0) {
        # WaitForExit(ms) returning false means the bound expired. Kill the
        # tree, then wait for the process to exit; the bounded drain below
        # collects the async reads.
        if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
            $timedOut = $true
            try { $process.Kill($true) } catch { }
            $process.WaitForExit()
        }
    } else {
        $process.WaitForExit()
    }
    # A descendant that inherited a redirected pipe can hold its write end open
    # after the child exits, so the drain is bounded: 60 s normally, 10 s after
    # a kill. On expiry the reader closes, the read faults, and the partial
    # text is kept, so the gate cannot hang on the pipe.
    $readBudget = if ($timedOut) { 10 } else { 60 }
    $log = Get-BoundedReadResult $stdoutTask $process.StandardOutput $readBudget
    $errors = Get-BoundedReadResult $stderrTask $process.StandardError $readBudget
    if ($errors) {
        if ($log -and -not $log.EndsWith("`n")) { $log += "`r`n" }
        $log += $errors
    }
    if ($timedOut) {
        if ($log -and -not $log.EndsWith("`n")) { $log += "`r`n" }
        $log += ("[timeout] {0}: killed after {1}s (process tree)" -f $JobName, $TimeoutSeconds)
    }
    [System.IO.File]::WriteAllText($LogFile, $log)
    $exitCode = if ($timedOut) { 124 } else { $process.ExitCode }
    $process.Dispose()
    return $exitCode
}

# The one invocation, shared by the CI run and the self-test so the test locks
# the real path. It assembles one prepopulated command-line string and hands it
# to ProcessStartInfo, so the first parse does not depend on the host's
# `$PSNativeCommandArgumentPassing` mode. Returns the child's exit code; without
# redirection the child inherits this console and its output flows live.
function Invoke-SampleHarness {
    param(
        [Parameter(Mandatory)][string]$Harness,
        [Parameter(Mandatory)][ValidateSet('library', 'dll')][string]$Mode,
        [string]$Dll,
        [Parameter(Mandatory)][string]$SidecarCommand,
        [string[]]$ExtraArgs = @(),
        [string]$ArgumentPassingMode,
        [string]$RedirectStandardOutput,
        [string]$RedirectStandardError
    )
    # Pin the mode the self-test asked for, so the probe still means what it
    # says on a host that has the preference. The invocation below never uses
    # PowerShell's native `&` marshalling, so the value cannot change the result.
    if ($ArgumentPassingMode -and (Get-Variable -Name PSNativeCommandArgumentPassing -ErrorAction SilentlyContinue)) {
        $PSNativeCommandArgumentPassing = $ArgumentPassingMode
    }

    $argv = New-Object System.Collections.Generic.List[string]
    if ($Mode -eq 'dll') {
        $argv.Add('--dll')
        $argv.Add($Dll)
    } else {
        $argv.Add('--library')
    }
    foreach ($extra in $ExtraArgs) { $argv.Add($extra) }
    $argv.Add('--sidecar')
    $argv.Add($SidecarCommand)
    $arguments = ($argv | ForEach-Object { ConvertTo-CommandLineArgument $_ }) -join ' '

    $startInfo = New-Object System.Diagnostics.ProcessStartInfo
    $startInfo.FileName = $Harness
    $startInfo.Arguments = $arguments
    $startInfo.UseShellExecute = $false
    $startInfo.CreateNoWindow = $true
    if ($RedirectStandardOutput) {
        $startInfo.RedirectStandardOutput = $true
        $startInfo.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    }
    if ($RedirectStandardError) {
        $startInfo.RedirectStandardError = $true
        $startInfo.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    }

    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $startInfo
    [void]$process.Start()
    # Drain both pipes concurrently so a large stream cannot block the child.
    $stdoutTask = if ($RedirectStandardOutput) { $process.StandardOutput.ReadToEndAsync() } else { $null }
    $stderrTask = if ($RedirectStandardError) { $process.StandardError.ReadToEndAsync() } else { $null }
    $process.WaitForExit()
    if ($RedirectStandardOutput) {
        [System.IO.File]::WriteAllText($RedirectStandardOutput, $stdoutTask.Result)
    }
    if ($RedirectStandardError) {
        [System.IO.File]::WriteAllText($RedirectStandardError, $stderrTask.Result)
    }
    $exitCode = $process.ExitCode
    $process.Dispose()
    return $exitCode
}
