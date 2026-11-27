# Measures, on this PC, which most MB of title buffers on the card (VICTORY_CARD_BUFFERS_MB)
# gives the shortest frames, and keeps it for start.cmd. Run start.cmd /tune, not this: that
# finds the game and the layer and sets the layer's settings.
#
# The title is started once for each number tried, by itself (Enter is pressed for the first
# screens), and closed again: leave its window alone. A run is measured from 20 s after the
# world's first frame for 90 s, by the layer's own frame lines (the median of their ms a
# frame). The opening is the same from run to run, so the same part of it is measured each
# time; it is the only scene measured. Three minutes or more a number.
#
# What comes out is kept only if it means something:
# - a number is kept in place of the rule's (scripts\pc.ps1) when its frames are shorter by
#   more than 3 %; less is what two runs of the same number differ by;
# - when the title never has as many MB of buffers on the card as the least number tried,
#   no number tried could change anything in this scene, and the rule's stays.
# Other programs at work make the numbers noise: measure on an idle PC.
#
# VICTORY_TUNE_MB=2048,3072 says which numbers to try (default: 1024, 2048, 3072, 4096,
# 6144 and 8192, as far as a third of the card's memory).
param(
    [Parameter(Mandatory)][string]$Runner,
    [Parameter(Mandatory)][string]$Exe,
    [string]$Console = 'series-s',
    [string]$State = (Join-Path $env:LOCALAPPDATA 'VIctory')
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'pc.ps1')
$cache = $env:VICTORY_CACHE_DIR
if (-not $cache) { Write-Host 'error: VICTORY_CACHE_DIR is not set: run start.cmd /tune, not this script.'; exit 2 }
$root = Split-Path $PSScriptRoot
# (Where scripts\pc.ps1 reads the number kept back, whatever VICTORY_CACHE_DIR is.)
$logs = Join-Path $State 'logs'
$kept = Join-Path $State 'card-buffers.txt'

$mine = (Get-Item $Runner).FullName
if (Get-Process | Where-Object { $_.Path -eq $mine }) { Write-Host 'error: the title (or a warm) is running: close it first.'; exit 2 }

# The card and the rule's number, as start.cmd would have them without a kept one.
$found = Get-Card
if (-not $found -or $found.MB -lt 1024) { Write-Host 'error: the graphics card''s memory is not known: nothing to measure by.'; exit 1 }
$rule = [int](Get-CardBuffers $found $State -Rule).MB; $vram = [int]$found.MB; $card = $found.Name

$tries = if ($env:VICTORY_TUNE_MB) { @($env:VICTORY_TUNE_MB -split '[, ]+' | Where-Object { $_ -match '^\d+$' } | ForEach-Object { [int]$_ }) }
         else { @(1024, 2048, 3072, 4096, 6144, 8192 | Where-Object { $_ -le $vram / 3 }) }
$tries = @(@($tries) + $rule | Sort-Object -Unique)
if ($tries.Count -lt 2) { Write-Host 'error: fewer than two numbers to try.'; exit 1 }

$busy = [int](Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average
Write-Host ("== card: `"{0}`", {1} MB; the rule says {2} MB. Trying {3} MB: about {4} minutes, the title starts {5} times by itself." -f $card, $vram, $rule, ($tries -join ', '), ($tries.Count * 4), $tries.Count)
if ($busy -ge 30) { Write-Host "warning: the processor is $busy % busy with other programs: the numbers will be noise. Better on an idle PC." }
New-Item -ItemType Directory -Force $logs | Out-Null

$frameLine = [regex]'(\d\d):(\d\d):(\d\d)\.\d+Z.*victory_gpu::host: (\d+(?:\.\d+)?) fps, (\d+(?:\.\d+)?) ms/frame.*?, (\d+) draws/frame'
$heldLine = [regex]"host copies in the card's memory: \d+ copies (\d+) MB"

# One run with `mb`: the median ms a frame of the measured part, how many frame lines it has,
# and the most MB of title buffers the card held.
function Measure-Run([int]$mb) {
    $log = Join-Path $logs "tune-$mb.txt"
    $env:VICTORY_CARD_BUFFERS_MB = "$mb"
    $env:VICTORY_LOG = 'info'
    $env:VICTORY_KEYS = '40:Enter,50:Enter,60:Enter,75:Enter,90:Enter'
    $title = Start-Process $Runner -ArgumentList 'run', "`"$Exe`"", '--console', $Console, '--execute' -WorkingDirectory $root `
        -NoNewWindow -PassThru -RedirectStandardOutput (Join-Path $logs 'tune-out.txt') -RedirectStandardError $log
    $began = Get-Date
    $frames = New-Object Collections.Generic.List[double]; $world = $null; $held = 0; $latest = 0
    # (Read while the title writes it, only what it wrote since the last look: a whole log
    # read again every 5 s took a core from the frames measured. Its lines come coloured.)
    $reader = $null; $rest = ''
    try {
        $reader = New-Object IO.StreamReader([IO.File]::Open($log, 'Open', 'Read', 'ReadWrite'))
        while (-not $title.HasExited) {
            Start-Sleep -Seconds 5
            $text = $rest + $reader.ReadToEnd()
            $cut = $text.LastIndexOf("`n") + 1
            $rest = $text.Substring($cut)
            foreach ($line in $text.Substring(0, $cut).Split("`n")) {
                if ($line.Contains("card's memory: ")) { $m = $heldLine.Match($line); if ($m.Success) { $held = [Math]::Max($held, [int]$m.Groups[1].Value) } }
                if (-not $line.Contains(' fps, ')) { continue }
                $m = $frameLine.Match(($line -replace "\x1b\[[0-9;]*m", ''))
                if (-not $m.Success) { continue }
                $g = $m.Groups; $at = [int]$g[1].Value * 3600 + [int]$g[2].Value * 60 + [int]$g[3].Value
                if ($null -eq $world -and [int]$g[6].Value -ge 500) { $world = $at }
                if ($null -ne $world) { $latest = ($at - $world + 86400) % 86400; if ($latest -ge 20 -and $latest -le 110) { $frames.Add([double]$g[5].Value) } }
            }
            $ran = ((Get-Date) - $began).TotalSeconds
            $where = if ($null -eq $world) { 'loading' } else { "in the world, $($frames.Count) frame lines" }
            Write-Host ("`r   {0,5} MB: {1,3:N0} s, {2}        " -f $mb, $ran, $where) -NoNewline
            if ($latest -gt 110 -or $ran -ge 540) { break }
        }
    } finally {
        Write-Host ''
        if ($reader) { $reader.Close() }
        if (-not $title.HasExited) { Stop-Process -Id $title.Id -Force; $title.WaitForExit(15000) | Out-Null }
    }
    Start-Sleep -Seconds 4
    $sorted = @($frames | Sort-Object)
    [pscustomobject]@{ MB = $mb; Lines = $sorted.Count; Ms = $(if ($sorted.Count -ge 8) { $sorted[[int]($sorted.Count / 2)] } else { $null }); Held = $held }
}

$runs = foreach ($mb in $tries) { Measure-Run $mb }
Remove-Item Env:VICTORY_CARD_BUFFERS_MB, Env:VICTORY_KEYS -ErrorAction SilentlyContinue

Write-Host '== measured (median ms a frame in the same 90 s of the opening; MB of title buffers the card held at most):'
foreach ($r in $runs) {
    Write-Host ("   {0,5} MB: {1}{2}" -f $r.MB, $(if ($null -ne $r.Ms) { '{0,6:N1} ms a frame, {1,5} MB held' -f $r.Ms, $r.Held } else { "not measured ($($r.Lines) frame lines: the world was not reached in time)" }), $(if ($r.MB -eq $rule) { '   (the rule)' }))
}
$good = @($runs | Where-Object { $null -ne $_.Ms })
$base = $good | Where-Object { $_.MB -eq $rule }
if (-not $base -or $good.Count -lt 2) { Write-Host '== too few runs were measured: nothing is kept.'; exit 1 }
$most = ($good | Measure-Object Held -Maximum).Maximum
$least = ($good | Measure-Object MB -Minimum).Minimum
$best = $good | Sort-Object Ms | Select-Object -First 1
if ($most -lt $least) {
    Remove-Item $kept -ErrorAction SilentlyContinue
    Write-Host ("== the title held {0} MB of buffers on the card at most, less than the least number tried ({1}): none of them changes anything in this scene. The rule's {2} MB stays." -f $most, $least, $rule)
} elseif ($best.MB -ne $rule -and $best.Ms -lt $base.Ms * 0.97) {
    Set-Content $kept @("$($best.MB)", $card, "$vram")
    Write-Host ("== {0} MB is kept for this card: {1:N1} ms a frame against {2:N1} with the rule's {3} ({4:N0} % shorter). start.cmd uses it from now on; delete {5} to go back to the rule." -f $best.MB, $best.Ms, $base.Ms, $rule, (100 - 100 * $best.Ms / $base.Ms), $kept)
} else {
    Remove-Item $kept -ErrorAction SilentlyContinue
    Write-Host ("== no number is shorter than the rule's {0} MB by more than 3 % ({1:N1} ms a frame; the shortest, {2} MB, {3:N1}): the rule's stays." -f $rule, $base.Ms, $best.MB, $best.Ms)
}
exit 0
