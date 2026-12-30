#requires -Version 7
<#
.SYNOPSIS
Start, stop, or restart the local flex-odbc backlog dashboard.

.DESCRIPTION
Runs tools/backlog-dashboard/server.py as a detached background process and
tracks it with a PID file under the primary checkout's .local/queue/. The
dashboard serves a live view of the queue and the tracking item store at
http://<BindHost>:<Port>/ (http://127.0.0.1:<Port>/ when bound to 0.0.0.0),
with one Groom button that runs the deterministic scan and the on-demand
backlog audit.

The server resolves the primary checkout itself, so the script may be run from
the primary checkout or from a linked worktree.

.PARAMETER Start
Start the dashboard in the background (default when no action switch is given).

.PARAMETER Stop
Stop the running dashboard.

.PARAMETER Restart
Stop the dashboard if it is running, then start it again.

.PARAMETER Status
Report whether the dashboard is running.

.PARAMETER BindHost
Address to bind. Default 0.0.0.0 (all interfaces). Use 127.0.0.1 for loopback
only.

.PARAMETER Port
Port to bind. Default 8765.

.PARAMETER NoOpen
Do not open the dashboard in the default browser after start or restart.

.EXAMPLE
.\scripts\backlog-dashboard.ps1 -Start

.EXAMPLE
.\scripts\backlog-dashboard.ps1 -Stop

.EXAMPLE
.\scripts\backlog-dashboard.ps1 -Restart -Port 8766
#>
[CmdletBinding()]
param(
    [switch]$Start,
    [switch]$Stop,
    [switch]$Restart,
    [switch]$Status,
    [string]$BindHost = "0.0.0.0",
    [ValidateRange(1, 65535)]
    [int]$Port = 8765,
    [switch]$NoOpen
)

$ErrorActionPreference = 'Stop'

function Get-PrimaryCheckout {
    # The primary checkout is the parent of the common git directory, the same
    # rule Use-LaneWorktree applies in queue-runner.ps1.
    $scriptRoot = Split-Path -Parent $PSScriptRoot
    $common = & git -C $scriptRoot rev-parse --path-format=absolute --git-common-dir 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $common) { throw "not a git worktree: $scriptRoot" }
    Split-Path -Parent ([string]$common).Trim()
}

$primary = Get-PrimaryCheckout
$repoRoot = Split-Path -Parent $PSScriptRoot
$server = Join-Path $repoRoot 'tools\backlog-dashboard\server.py'
$stateDir = Join-Path $primary '.local\queue'
$pidFile = Join-Path $stateDir 'backlog-dashboard.pid'
$outLog = Join-Path $stateDir 'backlog-dashboard.out.log'
$errLog = Join-Path $stateDir 'backlog-dashboard.err.log'
# Probe and open the dashboard on a reachable address: a wildcard bind is
# reached through loopback, a specific bind through that address.
$probeHost = if ($BindHost -in @('0.0.0.0', '::', '*')) { '127.0.0.1' } else { $BindHost }
$url = "http://${probeHost}:$Port/"

function Get-DashboardProcess {
    if (-not (Test-Path -LiteralPath $pidFile)) { return $null }
    $raw = Get-Content -LiteralPath $pidFile -Raw -ErrorAction SilentlyContinue
    $procId = 0
    if (-not [int]::TryParse(([string]$raw).Trim(), [ref]$procId)) { return $null }
    $proc = Get-Process -Id $procId -ErrorAction SilentlyContinue
    if ($null -eq $proc) { return $null }
    # Confirm the PID still belongs to our server, not a recycled PID.
    $cmd = (Get-CimInstance Win32_Process -Filter "ProcessId = $procId" -ErrorAction SilentlyContinue).CommandLine
    if ($cmd -and $cmd -notmatch 'backlog-dashboard[\\/]server\.py') { return $null }
    return $proc
}

function Test-DashboardHealth {
    param([int]$TimeoutSeconds = 1)
    try {
        $resp = Invoke-RestMethod -Uri "http://${probeHost}:$Port/api/health" -TimeoutSec $TimeoutSeconds -ErrorAction Stop
        return [bool]$resp.ok
    } catch {
        return $false
    }
}

function Open-Dashboard {
    if (-not $NoOpen) { Start-Process -FilePath $url }
}

function Start-Dashboard {
    $existing = Get-DashboardProcess
    if ($null -ne $existing) {
        Write-Host "Backlog dashboard already running (PID $($existing.Id)): $url"
        Open-Dashboard
        return
    }
    if (Test-Path -LiteralPath $pidFile) {
        Remove-Item -LiteralPath $pidFile -Force -ErrorAction SilentlyContinue
    }
    if (Test-DashboardHealth) {
        Write-Host "Backlog dashboard already responding on port ${Port}: $url"
        Open-Dashboard
        return
    }
    if (-not (Test-Path -LiteralPath $server)) { throw "server not found: $server" }
    $python = (Get-Command python -ErrorAction SilentlyContinue).Source
    if (-not $python) { throw 'python was not found on PATH' }
    New-Item -ItemType Directory -Force -Path $stateDir | Out-Null
    $proc = Start-Process -FilePath $python -ArgumentList @($server, '--host', $BindHost, '--port', "$Port") `
        -WindowStyle Hidden -PassThru -RedirectStandardOutput $outLog -RedirectStandardError $errLog
    Set-Content -LiteralPath $pidFile -Value $proc.Id -Encoding ascii
    $deadline = (Get-Date).AddSeconds(10)
    while ((Get-Date) -lt $deadline) {
        if (Test-DashboardHealth) {
            Write-Host "Backlog dashboard started (PID $($proc.Id)): $url"
            Open-Dashboard
            return
        }
        if ($proc.HasExited) { break }
        Start-Sleep -Milliseconds 200
    }
    $err = ''
    if (Test-Path -LiteralPath $errLog) {
        $err = [string](Get-Content -LiteralPath $errLog -Raw -ErrorAction SilentlyContinue)
    }
    Remove-Item -LiteralPath $pidFile -Force -ErrorAction SilentlyContinue
    throw ("backlog dashboard failed to start on port {0}. {1}" -f $Port, $err.Trim())
}

function Stop-Dashboard {
    $proc = Get-DashboardProcess
    if ($null -eq $proc) {
        # Fall back to a listener on the port that answers our health check and
        # is running our server (for example one started by hand).
        $conn = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if ($null -ne $conn -and (Test-DashboardHealth)) {
            $candidate = Get-Process -Id $conn.OwningProcess -ErrorAction SilentlyContinue
            $cmd = (Get-CimInstance Win32_Process -Filter "ProcessId = $($conn.OwningProcess)" -ErrorAction SilentlyContinue).CommandLine
            if ($null -ne $candidate -and $cmd -match 'backlog-dashboard[\\/]server\.py') {
                $proc = $candidate
            }
        }
    }
    if ($null -eq $proc) {
        Remove-Item -LiteralPath $pidFile -Force -ErrorAction SilentlyContinue
        Write-Host 'Backlog dashboard is not running.'
        return
    }
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $pidFile -Force -ErrorAction SilentlyContinue
    Write-Host "Backlog dashboard stopped (PID $($proc.Id))."
}

function Show-DashboardStatus {
    $proc = Get-DashboardProcess
    if ($null -ne $proc) {
        Write-Host "Backlog dashboard is running (PID $($proc.Id)): $url"
    } elseif (Test-DashboardHealth) {
        Write-Host "Backlog dashboard is responding on port ${Port}: $url"
    } else {
        Write-Host 'Backlog dashboard is not running.'
    }
}

$selected = @(@($Start, $Stop, $Restart, $Status) | Where-Object { $_ })
if ($selected.Count -gt 1) {
    throw 'Choose one action: -Start, -Stop, -Restart, or -Status.'
}
if ($Stop) {
    Stop-Dashboard
} elseif ($Restart) {
    Stop-Dashboard
    Start-Dashboard
} elseif ($Status) {
    Show-DashboardStatus
} else {
    Start-Dashboard
}
