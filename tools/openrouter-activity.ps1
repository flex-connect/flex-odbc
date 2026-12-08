#requires -Version 7
<#
.SYNOPSIS
Aggregate OpenRouter activity for a date range.

.DESCRIPTION
Reads OPENROUTER_MANAGEMENT_KEY from the process environment and calls
GET https://openrouter.ai/api/v1/activity for each day. Prints per-day and
per-model/provider totals: requests, prompt, cached, completion, reasoning,
cache ratio, reasoning share, and cost.

Use -Json to emit the raw aggregated rows instead of the report; redirect it
to a file (for example target\openrouter-baseline.json) to keep a snapshot.
The raw export is not committed because this repository is public.

.EXAMPLE
.\tools\openrouter-activity.ps1 -Days 7

.EXAMPLE
.\tools\openrouter-activity.ps1 -Days 7 -Json > target\openrouter-baseline.json
#>
[CmdletBinding()]
param(
    [ValidateRange(1, 90)][int]$Days = 7,
    [string]$EndDate = (Get-Date).ToString('yyyy-MM-dd'),
    [switch]$Json
)

$ErrorActionPreference = 'Stop'
$key = $env:OPENROUTER_MANAGEMENT_KEY
if (-not $key) { throw 'OPENROUTER_MANAGEMENT_KEY is not set in this process environment.' }

$headers = @{ Authorization = "Bearer $key" }
$end = [DateTime]::ParseExact($EndDate, 'yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
$rows = @()
for ($i = $Days - 1; $i -ge 0; $i--) {
    $date = $end.AddDays(-$i).ToString('yyyy-MM-dd')
    try {
        $response = Invoke-RestMethod -Uri "https://openrouter.ai/api/v1/activity?date=$date" -Headers $headers -TimeoutSec 30
    } catch {
        Write-Warning "activity for $date failed: $($_.Exception.Message)"
        continue
    }
    foreach ($entry in @($response.data)) {
        if ($null -eq $entry) { continue }
        $rows += [pscustomobject]@{
            date       = $date
            model      = [string]$entry.model_permaslug
            provider   = [string]$entry.provider_name
            requests   = [int]$entry.requests
            prompt     = [long]$entry.prompt_tokens
            cached     = [long]$entry.cached_tokens
            completion = [long]$entry.completion_tokens
            reasoning  = [long]$entry.reasoning_tokens
            cost       = [double]$entry.usage
        }
    }
}

if ($rows.Count -eq 0) { Write-Warning 'No activity rows returned.'; return }
if ($Json) { $rows | ConvertTo-Json -Depth 4; return }

function Get-Ratio([long]$Part, [long]$Whole) {
    if ($Whole -le 0) { return '-' }
    '{0:P1}' -f ($Part / $Whole)
}

$start = $end.AddDays(-($Days - 1)).ToString('yyyy-MM-dd')
Write-Host ("OpenRouter activity {0} to {1}" -f $start, $EndDate)
Write-Host ''
Write-Host 'Per day:'
$rows | Group-Object date | ForEach-Object {
    $g = $_.Group
    $prompt = ($g | Measure-Object prompt -Sum).Sum
    $cached = ($g | Measure-Object cached -Sum).Sum
    $completion = ($g | Measure-Object completion -Sum).Sum
    $reasoning = ($g | Measure-Object reasoning -Sum).Sum
    $cost = ($g | Measure-Object cost -Sum).Sum
    $line = '{0}  req={1,6}  prompt={2,15:N0}  cached={3,6}  completion={4,10:N0}  reasoning={5,6}  cost=$' -f `
        $_.Name, (($g | Measure-Object requests -Sum).Sum), $prompt, (Get-Ratio $cached $prompt), $completion, (Get-Ratio $reasoning $completion)
    Write-Host ($line + ('{0:N2}' -f $cost))
}

Write-Host ''
Write-Host 'Per model/provider:'
$rows | Group-Object model, provider | Sort-Object { ($_.Group | Measure-Object cost -Sum).Sum } -Descending | ForEach-Object {
    $g = $_.Group
    $prompt = ($g | Measure-Object prompt -Sum).Sum
    $cached = ($g | Measure-Object cached -Sum).Sum
    $cost = ($g | Measure-Object cost -Sum).Sum
    $line = '{0}  req={1,6}  prompt={2,15:N0}  cached={3,6}  cost=$' -f `
        $_.Name, (($g | Measure-Object requests -Sum).Sum), $prompt, (Get-Ratio $cached $prompt)
    Write-Host ($line + ('{0:N2}' -f $cost))
}
