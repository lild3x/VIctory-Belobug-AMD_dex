# Every play of start.cmd (/debug and /diag too) runs the title from here, in the folder start.cmd
# made for the run (-Session: <State>\logs\<yyyyMMdd-HHmmss>, which VICTORY_CRASH_DIR names):
#   log.txt    the layer's whole log, its stderr (start.cmd: VICTORY_LOG=info unless one was set),
#              which Windows writes straight to the file: nothing is lost when the process falls
#   out.txt    what the layer writes on stdout
#   run.txt, pc.txt, env.txt (scripts\report.ps1), and recipe-windows.env.txt and
#   recipe-linux.env.txt, the settings files start.cmd read
#   and what the layer writes there: crash-<pid>.txt, crash-<pid>.dmp, hang-<pid>-<n>.txt.
# The window shows what it showed before: the layer's WARN and ERROR lines and its stdout, read
# from the two files as they grow. At the end every text file of the folder is cleaned of names
# and folders, and when something went wrong (/debug, /diag: always) the folder is packed into
# VIctory-<folder>.zip beside it, which Explorer shows: one line says what to send
# (scripts\logs.ps1). Exit: the title's code; 3 when it ended (0) after a hang the layer reported.
param(
    [Parameter(Mandatory)][string]$Runner, [Parameter(Mandatory)][string]$Game, [Parameter(Mandatory)][string]$Root,
    [Parameter(Mandatory)][string]$Session,
    [string]$State = (Join-Path $env:LOCALAPPDATA 'VIctory'),
    [string]$Console = 'series-s',
    [ValidateSet('play', 'debug', 'diag')][string]$Mode = 'play',
    [string]$Found = ''
)
$ErrorActionPreference = 'SilentlyContinue'
. (Join-Path $PSScriptRoot 'pc.ps1')
. (Join-Path $PSScriptRoot 'scrub.ps1')
. (Join-Path $PSScriptRoot 'report.ps1')
. (Join-Path $PSScriptRoot 'logs.ps1')
# Lines the window did not show before (VICTORY_LOG=warn): the layer's info and below, and its
# memory lines (VICTORY_MEM_DEBUG).
$script:Quiet = '^victory-mem |^\S+\s+(TRACE|DEBUG|INFO)\s'

# A file the title writes, opened to be read as it grows.
function Open-Growing([string]$Path, [bool]$All) {
    try { $reader = New-Object IO.StreamReader([IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')) } catch { return $null }
    [pscustomobject]@{ Reader = $reader; Rest = ''; All = $All }
}

# What came since the last look, its whole lines (-Last: all of it), without their colours; at
# most 100 lines a look, so that a flood of warnings does not keep the console (and a core) busy.
function Show-Growing($File, [switch]$Last) {
    if (-not $File) { return }
    $text = $File.Rest + $File.Reader.ReadToEnd()
    $cut = if ($Last) { $text.Length } else { $text.LastIndexOf("`n") + 1 }
    $File.Rest = $text.Substring($cut)
    $shown = 0; $more = 0
    foreach ($line in $text.Substring(0, $cut).Split("`n")) {
        $plain = ($line -replace '\x1b\[[0-9;]*[A-Za-z]', '').TrimEnd("`r")
        if (-not $plain -or (-not $File.All -and $plain -match $script:Quiet)) { continue }
        if ($shown -lt 100) { Write-Host $plain; $shown++ } else { $more++ }
    }
    if ($more) { Write-Host "   (and $more lines more: they are in the run's log.txt)" }
}

# The layer can still be writing its dump once the title's process is gone: up to 60 s for the
# dumps' sizes to hold still.
function Wait-Dumps([string]$Folder) {
    $was = ''
    for ($i = 0; $i -lt 60; $i++) {
        $now = @(Get-ChildItem -LiteralPath $Folder -Filter '*.dmp' -File | ForEach-Object { "$($_.Name):$($_.Length)" }) -join ','
        if (-not $now -or $now -eq $was) { return }
        if ($i -eq 1) { Write-Host '== the layer is still writing its dump of the title: waiting for it' }
        $was = $now; Start-Sleep -Seconds 1
    }
}

$log = Join-Path $Session 'log.txt'; $out = Join-Path $Session 'out.txt'
$gameDir = Split-Path $Game
$argv = @('run', "`"$Game`"", '--console', $Console, '--execute')
$title = Start-Process $Runner -ArgumentList $argv -WorkingDirectory $Root -NoNewWindow -PassThru `
    -RedirectStandardOutput $out -RedirectStandardError $log
if (-not $title) { Write-Host "error: the layer did not start from scripts\session.ps1: $Runner"; exit 2 }
$null = $title.Handle   # (so that its exit code is still there once it has exited)
$began = Get-Date
# run.txt tells start.cmd that the title started from here (else it starts it as before): at
# once, by a cmdlet of PowerShell's own, whatever fails in the files dot-sourced above.
Set-Content -LiteralPath (Join-Path $Session 'run.txt') -Value "pid=$($title.Id)" -Encoding UTF8

# Written while the title loads (the CIM queries take a second or two).
$scrubs = Get-Scrubs $gameDir $Root
$command = "`"$Runner`" " + ($argv -join ' ')
Write-Clean (Join-Path $Session 'run.txt') @(Get-RunStart $title $Runner $Game $Root $Mode $Found "$env:SHADERS_RC" $command) $scrubs
$drives = @((Split-Path -Qualifier $Game), (Split-Path -Qualifier $State))
Write-Clean (Join-Path $Session 'pc.txt') @(Get-PcLines $Runner $drives) $scrubs
Write-Clean (Join-Path $Session 'env.txt') @(Get-EnvLines (Join-Path $State 'env-before.txt')) $scrubs
foreach ($part in 'windows', 'linux') {
    Copy-Item -LiteralPath (Join-Path $Root "$part\recipe.env.txt") -Destination (Join-Path $Session "recipe-$part.env.txt")
}
Write-Host "== this run's logs go to `"$Session`""

$files = @((Open-Growing $log $false), (Open-Growing $out $true))
$done = $null
# (Ctrl+C stops the title, which shares this window, and this script: what follows the wait is
# in finally, so that the run's folder is finished all the same.)
try {
    while (-not $title.WaitForExit(500)) { foreach ($f in $files) { Show-Growing $f } }
} finally {
    if (-not $title.WaitForExit(30000)) { Stop-Process -Id $title.Id -Force; $null = $title.WaitForExit(10000) }
    foreach ($f in $files) { Show-Growing $f -Last; if ($f) { $f.Reader.Close() } }
    Wait-Dumps $Session
    Add-Lines (Join-Path $Session 'run.txt') @(Get-RunEnd $title $began)
    $done = Complete-Session $Session (Get-Scrubs $gameDir $Root -Serials) -Pack:($Mode -ne 'play')
    Show-Outcome $done $Session
}
$code = [int]$title.ExitCode
if ($code -eq 0 -and $done -and $done.Level -eq 'wrong') { $code = 3 }
exit $code
