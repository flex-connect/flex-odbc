# CI helper: runs the cross-implementation conformance tiers against one sample
# sidecar, using the flex-odbc-binaries artifact downloaded to artifacts/.
#
# The `--sidecar` argument is a command line: the harness splits it once more
# with CommandLineToArgvW before spawning. Quote the executable path so a
# workspace path that contains spaces stays one token through that second parse.
#
# `-SelfTest` exercises the same construction and invocation against the
# mock sidecar staged under a path that contains spaces, under every
# `$PSNativeCommandArgumentPassing` mode the host supports, and exits non-zero
# if the harness does not receive the value and start the sidecar. It is
# hermetic (a throwaway directory under the temp path, removed afterwards) and
# needs only target\debug\flex-odbc-test-harness.exe and
# target\debug\flex-odbc-mock-sidecar.exe from
# `cargo build -p flex-odbc-test-harness`.
[CmdletBinding(DefaultParameterSetName = 'Run')]
param(
    [Parameter(ParameterSetName = 'Run')]
    [string]$SidecarPrefix = '',
    [Parameter(ParameterSetName = 'Run', Mandatory)]
    [string]$SidecarPath,
    [Parameter(ParameterSetName = 'SelfTest', Mandatory)]
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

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

function Invoke-SelfTest {
    $repoRoot = Split-Path -Parent $PSScriptRoot
    $harness = Join-Path $repoRoot 'target\debug\flex-odbc-test-harness.exe'
    $mock = Join-Path $repoRoot 'target\debug\flex-odbc-mock-sidecar.exe'
    foreach ($candidate in @($harness, $mock)) {
        if (-not (Test-Path -LiteralPath $candidate)) {
            throw "self-test needs $candidate; run 'cargo build -p flex-odbc-test-harness' first"
        }
    }

    $hasArgumentMode = $null -ne (Get-Variable -Name PSNativeCommandArgumentPassing -ErrorAction SilentlyContinue)
    $modes = @('Legacy')
    if ($hasArgumentMode) {
        $modes += 'Standard'
        if ($IsWindows) { $modes += 'Windows' }
    }

    $probe = Join-Path ([System.IO.Path]::GetTempPath()) ('flex odbc quoting ' + [guid]::NewGuid().ToString('N'))
    $spacedMock = Join-Path $probe 'mock sidecar.exe'
    $stdout = Join-Path $probe 'harness stdout.txt'
    $stderr = Join-Path $probe 'harness stderr.txt'
    $sidecar = New-SidecarCommandLine -Prefix '' -Path $spacedMock
    $failed = 0
    try {
        New-Item -ItemType Directory -Path $probe -Force | Out-Null
        Copy-Item -LiteralPath $mock -Destination $spacedMock
        New-Item -ItemType File -Path $stdout, $stderr -Force | Out-Null
        # A wrong value is the fixture, not a terminating error: gate on the
        # harness exit code and on the command line it reports it received.
        # Capture stdout and stderr in files; never merge stderr into the
        # success stream (Windows PowerShell 5.1 turns that into error records).
        foreach ($mode in $modes) {
            # A host without the preference behaves as Legacy; do not set it.
            $probeMode = if ($hasArgumentMode) { $mode } else { '' }
            $exitCode = Invoke-SampleHarness -Harness $harness -Mode library -SidecarCommand $sidecar `
                -ArgumentPassingMode $probeMode -RedirectStandardOutput $stdout -RedirectStandardError $stderr
            $output = @(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue) +
                      @(Get-Content -LiteralPath $stderr -ErrorAction SilentlyContinue)
            $received = ($output -join "`n").Contains('PASS  ' + $sidecar)
            if (($exitCode -ne 0) -or -not $received) {
                Write-Output ("self-test {0}: the harness did not receive --sidecar {1}" -f $mode, $sidecar)
                Write-Output ("  exit {0}: {1}" -f $exitCode, ($output -join ' '))
                $failed++
            }
        }
    }
    finally {
        Remove-Item -LiteralPath $probe -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($failed -gt 0) {
        Write-Output ("self-test: {0} failed" -f $failed)
        exit 1
    }
    Write-Host ("self-test: {0} passed" -f $modes.Count) -ForegroundColor Green
    exit 0
}

if ($SelfTest) {
    Invoke-SelfTest
}

$workspace = if ($env:GITHUB_WORKSPACE) { $env:GITHUB_WORKSPACE } else { Split-Path -Parent $PSScriptRoot }
$harness = Join-Path $workspace 'artifacts\flex-odbc-test-harness.exe'
$dll = Join-Path $workspace 'artifacts\flex_odbc_test.dll'
$path = Join-Path $workspace $SidecarPath
$sidecar = New-SidecarCommandLine -Prefix $SidecarPrefix -Path $path

$exitCode = Invoke-SampleHarness -Harness $harness -Mode dll -Dll $dll -SidecarCommand $sidecar
if ($exitCode -ne 0) { throw 'base conformance failed' }

$exitCode = Invoke-SampleHarness -Harness $harness -Mode dll -Dll $dll -SidecarCommand $sidecar -ExtraArgs @('--replay', '--queries', '--parameters')
if ($exitCode -ne 0) { throw 'replay/query/parameter conformance failed' }
