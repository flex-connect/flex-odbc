<#
.SYNOPSIS
Regenerate the tracking views from the canonical item store.

.DESCRIPTION
Reads `docs/tracking/items/<YYYY-MM>/*.md` and writes the generated views:

  * `docs/tracking/items.csv` — one line per item;
  * `docs/deferred/open.md` — non-terminal DEF items in the condensed format;
  * `docs/deferred/archive/YYYY-MM.md` — every DEF item, grouped by month.

Generated files are never edited by hand. Edit the item file, then run this
script. `scripts/check-tracking.ps1` fails when a view is stale.

.EXAMPLE
.\scripts\update-tracking.ps1
#>
[CmdletBinding()]
param(
    [string]$Root = (Split-Path -Parent $PSScriptRoot)
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'tracking\lib.ps1')
. (Join-Path $PSScriptRoot 'tracking\update.ps1')

Invoke-TrackingUpdate -Root $Root
