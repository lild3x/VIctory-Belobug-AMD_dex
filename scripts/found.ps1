# What start.cmd sets from this PC, in one PowerShell call a start. Writes -Out as NAME=value
# lines for start.cmd:
#   FOUND_KEY=...    what they were found for (scripts\pc.ps1, Get-FoundKey)
#   CARD_MB=...      the most MB of title buffers on the card (VICTORY_CARD_BUFFERS_MB)
#   CARD_VRAM, CARD_HOW, CARD_NAME, CARD_DRIVER, CARD_COUNT   the card it comes from
#   WARMED=yes|no    whether the driver's pipelines are made (warm.cmd)
# No CARD_ lines when no card says its memory (the recipe's number then stays).
# Kept as long as the key holds: then nothing is asked of CIM, the registry or the layer
# again; -Fresh (start.cmd /debug) finds it all again. A WARMED=no is never kept.
# -NewSession (a play): first the run's folder <State>\logs\<yyyyMMdd-HHmmss>, its name in
# <State>\session.txt for start.cmd (scripts\logs.ps1, New-Session), whatever follows.
param(
    [Parameter(Mandatory)][string]$Runner,
    [Parameter(Mandatory)][string]$Out,
    [string]$State = (Join-Path $env:LOCALAPPDATA 'VIctory'),
    [switch]$Fresh,
    [switch]$NewSession
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'pc.ps1')
if ($NewSession) {
    try {
        . (Join-Path $PSScriptRoot 'scrub.ps1')
        . (Join-Path $PSScriptRoot 'logs.ps1')
        New-Session $State (Split-Path $PSScriptRoot)
    } catch { Write-Host "warning: no folder for this run's logs: $($_.Exception.Message)" }
}
$cache = $env:VICTORY_CACHE_DIR
if (-not $cache) { Write-Host 'error: VICTORY_CACHE_DIR is not set: run start.cmd, not this script.'; exit 2 }

$key = Get-FoundKey $Runner $cache $State
$was = @(Get-Content $Out -ErrorAction SilentlyContinue)
if (-not $Fresh -and $was -contains "FOUND_KEY=$key" -and $was -contains 'WARMED=yes') { exit 0 }

$lines = @()
$card = Get-Card
if ($card -and $card.MB -ge 1024) {
    $most = Get-CardBuffers $card $State
    $lines += "CARD_MB=$($most.MB)", "CARD_VRAM=$($card.MB)", "CARD_HOW=$($most.How)"
    $lines += "CARD_NAME=$($card.Name)", "CARD_DRIVER=$($card.Driver)", "CARD_COUNT=$($card.Big)"
}
$warm = if (Test-Warm $Runner $cache) { 'yes' } else { 'no' }
# (After the check: a warm it found done is written down by it, and is part of the key.)
$lines = @("FOUND_KEY=$(Get-FoundKey $Runner $cache $State)") + $lines + "WARMED=$warm"
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
# ASCII: cmd reads it, and a UTF-8 mark would end up in the first name.
Set-Content -Path $Out -Value $lines -Encoding Ascii
exit 0
