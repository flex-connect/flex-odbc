<#
.SYNOPSIS
    Pull GitHub code scanning alerts and produce a triage report.

.DESCRIPTION
    Reads the code scanning REST API through the gh CLI and prints or saves a
    report grouped by rule and by path. The default is open CodeQL alerts on
    the repository's default branch.

    This script is read-only: it never fixes, dismisses, or closes an alert.

.PARAMETER Repo
    owner/name. Defaults to the current repository.

.PARAMETER ToolName
    SARIF tool name, for example CodeQL or Scorecard. Defaults to CodeQL.
    Pass an empty string to include every tool.

.PARAMETER Ref
    Git ref, for example refs/heads/main. Defaults to every branch.

.PARAMETER State
    open, closed, dismissed, or fixed. Defaults to open.

.PARAMETER Format
    Markdown, Json, or Csv. Defaults to Markdown.

.PARAMETER OutFile
    Optional path. The parent directory is created if needed.

.EXAMPLE
    .\scripts\codeql-alerts.ps1

.EXAMPLE
    .\scripts\codeql-alerts.ps1 -Format Json -OutFile target\codeql-alerts.json

.EXAMPLE
    .\scripts\codeql-alerts.ps1 -ToolName Scorecard -State open
#>
param(
    [string]$Repo,
    [string]$ToolName = 'CodeQL',
    [string]$Ref,
    [ValidateSet('open', 'closed', 'dismissed', 'fixed')]
    [string]$State = 'open',
    [ValidateSet('Markdown', 'Json', 'Csv')]
    [string]$Format = 'Markdown',
    [string]$OutFile
)

$ErrorActionPreference = 'Stop'

if (-not $Repo) {
    $Repo = gh repo view --json nameWithOwner --jq .nameWithOwner
    if ($LASTEXITCODE -ne 0 -or -not $Repo) {
        throw 'Could not resolve the repository; pass -Repo owner/name.'
    }
}

$query = [System.Collections.Generic.List[string]]::new()
$query.Add("state=$State")
$query.Add('per_page=100')
if ($ToolName) { $query.Add("tool_name=$([uri]::EscapeDataString($ToolName))") }
if ($Ref) { $query.Add("ref=$([uri]::EscapeDataString($Ref))") }

$raw = gh api --paginate --slurp "repos/$Repo/code-scanning/alerts?$($query -join '&')"
if ($LASTEXITCODE -ne 0) { throw "gh api failed for $Repo." }

$pages = $raw | ConvertFrom-Json
$alerts = @(
    foreach ($page in @($pages)) {
        foreach ($alert in @($page)) {
            $instance = $alert.most_recent_instance
            $location = if ($instance) { $instance.location } else { $null }
            [pscustomobject]@{
                number      = $alert.number
                state       = $alert.state
                rule        = $alert.rule.id
                severity    = $alert.rule.security_severity_level
                description = $alert.rule.description
                path        = if ($location) { $location.path } else { '' }
                line        = if ($location) { $location.start_line } else { 0 }
                end_line    = if ($location) { $location.end_line } else { 0 }
                message     = if ($instance) { $instance.message.text } else { '' }
                tool        = $alert.tool.name
                created_at  = $alert.created_at
                url         = $alert.html_url
            }
        }
    }
)

function Format-Cell([string]$Text) {
    if ($null -eq $Text) { return '' }
    return (($Text -replace '\r?\n', ' ') -replace '\|', '\|')
}

function Get-MarkdownReport {
    param($Alerts, [string]$Repository, [string]$Tool, [string]$StateFilter, [string]$RefFilter)

    $lines = [System.Collections.Generic.List[string]]::new()
    $filter = "state:$StateFilter"
    if ($Tool) { $filter += " tool:$Tool" }
    if ($RefFilter) { $filter += " ref:$RefFilter" }

    $lines.Add('# Code scanning alerts')
    $lines.Add('')
    $lines.Add("- Repository: ``$Repository``")
    $lines.Add("- Filter: ``$filter``")
    $lines.Add("- Alerts: $($Alerts.Count)")
    $lines.Add('')

    if ($Alerts.Count -eq 0) {
        $lines.Add('No alerts match the filter.')
        return ($lines -join "`n")
    }

    $lines.Add('## By rule')
    $lines.Add('')
    $lines.Add('| Rule | Severity | Count |')
    $lines.Add('| --- | --- | ---: |')
    foreach ($group in ($Alerts | Group-Object rule | Sort-Object Count -Descending)) {
        $severity = ($group.Group | Select-Object -First 1).severity
        $lines.Add("| $(Format-Cell $group.Name) | $(Format-Cell $severity) | $($group.Count) |")
    }
    $lines.Add('')

    $lines.Add('## By path')
    $lines.Add('')
    $lines.Add('| Path | Count |')
    $lines.Add('| --- | ---: |')
    foreach ($group in ($Alerts | Group-Object path | Sort-Object Count -Descending)) {
        $lines.Add("| $(Format-Cell $group.Name) | $($group.Count) |")
    }
    $lines.Add('')

    $lines.Add('## Alerts')
    $lines.Add('')
    $lines.Add('| # | Severity | Rule | Location | Message |')
    $lines.Add('| ---: | --- | --- | --- | --- |')
    foreach ($alert in ($Alerts | Sort-Object @{ Expression = 'severity'; Descending = $false }, number)) {
        $location = if ($alert.path) { "$($alert.path):$($alert.line)" } else { '' }
        $lines.Add(
            "| $($alert.number) | $(Format-Cell $alert.severity) | $(Format-Cell $alert.rule) | " +
            "$(Format-Cell $location) | $(Format-Cell $alert.message) |"
        )
    }

    return ($lines -join "`n")
}

$output = switch ($Format) {
    'Markdown' {
        Get-MarkdownReport -Alerts $alerts -Repository $Repo -Tool $ToolName -StateFilter $State -RefFilter $Ref
    }
    'Json' {
        ConvertTo-Json -InputObject @($alerts) -Depth 4
    }
    'Csv' {
        if ($alerts.Count -eq 0) { '' } else { $alerts | ConvertTo-Csv -NoTypeInformation }
    }
}

$text = (@($output) -join "`n")
if ($OutFile) {
    $parent = Split-Path -Parent $OutFile
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    Set-Content -LiteralPath $OutFile -Value $text -Encoding utf8
} else {
    $text
}
