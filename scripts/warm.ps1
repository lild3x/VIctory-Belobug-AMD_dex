# Makes the driver's pipelines ahead of playing, so that the first runs are not black at
# about 2 fps while the driver builds them. Run warm.cmd, not this: it goes through
# start.cmd /warm, which finds the game and the layer and sets the layer's settings.
#
#   1. The book. The title is started once by itself with VICTORY_PIPELINE_BOOK=1 and loads
#      (Enter is pressed for it) while every pipeline it creates is written down; then it is
#      closed again. About five minutes, once (again with -Book, after an update of the title).
#   2. victory warm. The host pipelines of all of them are made, in processes of their own at
#      idle priority: the driver's cache on disk keeps them. Half an hour or more, once per
#      driver and per build of the layer. It can be stopped (Ctrl+C) and goes on next time.
#
# -Check only answers whether all of that is done for this build of the layer and this
# driver (exit 0: yes; 1: no; scripts\pc.ps1, Test-Warm): start.cmd asks before playing if it
# is not (scripts\found.ps1 checks it there). Logs go to -State\logs.
param(
    [Parameter(Mandatory)][string]$Runner,
    [Parameter(Mandatory)][string]$Exe,
    [string]$Console = 'series-s',
    [string]$State = (Join-Path $env:LOCALAPPDATA 'VIctory'),
    [switch]$Book,
    [switch]$Check
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'pc.ps1')
$cache = $env:VICTORY_CACHE_DIR
if (-not $cache) { Write-Host 'error: VICTORY_CACHE_DIR is not set: run warm.cmd, not this script.'; exit 2 }
$root = Split-Path $PSScriptRoot
$known = Join-Path $cache 'pipelines\known-pipelines.bin'
$logs = Join-Path $State 'logs'
$complete = Join-Path $cache 'pipelines\warm-complete.txt'
if ($Check) { if (Test-Warm $Runner $cache) { exit 0 } else { exit 1 } }

$mine = (Get-Item $Runner).FullName
if (Get-Process | Where-Object { $_.Path -eq $mine }) {
    Write-Host 'error: the title (or another warm) is running: close it first.'
    exit 2
}

function Get-BookBytes { if (Test-Path $known) { (Get-Item $known).Length } else { 0 } }

if ($Book -or (Get-BookBytes) -lt 1MB) {
    Write-Host '== step 1 of 2: the title starts by itself, loads for about five minutes and closes again.'
    Write-Host '   Leave its window alone: every pipeline it creates is written down meanwhile.'
    New-Item -ItemType Directory -Force $logs | Out-Null
    $env:VICTORY_PIPELINE_BOOK = '1'
    $env:VICTORY_KEYS = '40:Enter,50:Enter,60:Enter,75:Enter,90:Enter'
    $title = Start-Process $Runner -ArgumentList 'run', "`"$Exe`"", '--console', $Console, '--execute' -WorkingDirectory $root `
        -NoNewWindow -PassThru -RedirectStandardOutput "$logs\warm-book.txt" -RedirectStandardError "$logs\warm-book-log.txt"
    $began = Get-Date
    $size = Get-BookBytes
    $changed = $began
    try {
        while (-not $title.HasExited) {
            Start-Sleep -Seconds 5
            $now = Get-Date
            $bytes = Get-BookBytes
            if ($bytes -ne $size) { $size = $bytes; $changed = $now }
            $ran = ($now - $began).TotalSeconds
            Write-Host ("`r   {0,3:N0} s, {1:N0} MB written down   " -f $ran, ($size / 1MB)) -NoNewline
            # Loaded: the opening scene is reached (270 s were needed on an i5-13600K, where 150 s
            # stopped short of the ~83,000 pipelines) and nothing new was written for 60 s.
            if (($ran -ge 270 -and ($now - $changed).TotalSeconds -ge 60) -or $ran -ge 480) { break }
        }
    } finally {
        Write-Host ''
        if (-not $title.HasExited) { Stop-Process -Id $title.Id -Force; $title.WaitForExit(15000) | Out-Null }
    }
    Remove-Item Env:VICTORY_PIPELINE_BOOK, Env:VICTORY_KEYS
    if ((Get-BookBytes) -lt 1MB) {
        Write-Host "error: the title did not get as far as creating its pipelines. Its lines are in $logs\warm-book-log.txt"
        exit 1
    }
} else {
    Write-Host ("== step 1 of 2: the title's pipelines are written down already ({0:N0} MB; warm.cmd /book does it again)." -f ((Get-BookBytes) / 1MB))
}

Write-Host '== step 2 of 2: making the pipelines (half an hour or more the first time; Ctrl+C stops it, the next warm.cmd goes on).'
Write-Host '   The PC can be used meanwhile: the work runs at idle priority.'
& $Runner warm
$code = $LASTEXITCODE
if ($code -eq 0) {
    Set-Content $complete (Get-WarmState $Runner)
    Write-Host '== warm: done. start.cmd plays.'
} else { Write-Host "== warm stopped (exit $code): run warm.cmd again to go on." }
exit $code
