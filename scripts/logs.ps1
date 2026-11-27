# The runs' folders in <State>\logs, one a play of start.cmd (/debug and /diag too), named
# <yyyyMMdd-HHmmss>; dot-sourced (after scrub.ps1) by scripts\found.ps1 and scripts\session.ps1.
#   New-Session       makes the next folder and writes its name to <State>\session.txt for
#                     start.cmd; first it finishes the runs whose end no script saw (their window
#                     was closed), and lets old folders go (Limit-Sessions)
#   Complete-Session  says how the run went (outcome= in run.txt), cleans every text file of the
#                     folder of names and folders, and packs it into VIctory-<folder>.zip beside it
#                     when something went wrong (or -Pack): what a tester sends back
#   Show-Outcome      the line that says so, and Explorer on the zip when it is to be sent
$script:SessionName = '^\d{8}-\d{6}(-\d+)?$'
# (Compress-Archive of Windows PowerShell 5.1 fails on files of 2 GB or more.)
$script:MostDump = 1GB

function Get-Sessions([string]$Logs) {
    @(Get-ChildItem -LiteralPath $Logs -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -match $script:SessionName } | Sort-Object Name -Descending)
}

function Get-Count($Value, [int]$Default) {
    $n = 0
    if ([int]::TryParse("$Value".Trim(), [ref]$n) -and $n -ge 1) { $n } else { $Default }
}

# The newest VICTORY_LOGS_KEEP (10) folders stay; an older one with a crash- or hang- file of the
# layer stays as long as it is among the newest VICTORY_LOGS_KEEP_CRASHES (10) of those.
function Limit-Sessions([string]$Logs) {
    $keep = Get-Count $env:VICTORY_LOGS_KEEP 10
    $keepCrashes = Get-Count $env:VICTORY_LOGS_KEEP_CRASHES 10
    $i = 0; $crashes = 0
    foreach ($s in Get-Sessions $Logs) {
        $i++
        $crashed = @(Get-ChildItem -LiteralPath $s.FullName -File | Where-Object { $_.Name -match '^(crash|hang)-' }).Count -gt 0
        if ($crashed) { $crashes++ }
        if ($i -le $keep -or ($crashed -and $crashes -le $keepCrashes)) { continue }
        Remove-Item -LiteralPath $s.FullName -Recurse -Force
        Remove-Item -LiteralPath (Join-Path $Logs "VIctory-$($s.Name).zip") -Force -ErrorAction SilentlyContinue
    }
}

# A run the title started from scripts\session.ps1 (run.txt) that has no outcome, and whose
# session.ps1 is not running any more: its window was closed before the title ended.
function Test-Unfinished([string]$Session) {
    $run = @(Get-Content -LiteralPath (Join-Path $Session 'run.txt') -ErrorAction SilentlyContinue)
    if (-not $run.Count -or @($run -match '^outcome=').Count) { return $false }
    $wrapper = @(@($run -match '^wrapper_pid=\d+$') -replace '^wrapper_pid=', '')
    -not ($wrapper.Count -and (Get-Process -Id ([int]$wrapper[0]) -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -eq 'powershell' }))
}

function New-Session([string]$State, [string]$Root) {
    $ErrorActionPreference = 'SilentlyContinue'
    $logs = Join-Path $State 'logs'
    New-Item -ItemType Directory -Force $logs | Out-Null
    foreach ($s in Get-Sessions $logs) {
        if (-not (Test-Unfinished $s.FullName)) { continue }
        Write-Host "== the run of $($s.Name) was not finished in its window (it was closed): finishing it now"
        $game = "$(Get-Content -LiteralPath (Join-Path $State 'game-dir.txt') -TotalCount 1)"
        $done = Complete-Session $s.FullName (Get-Scrubs $game $Root -Serials) -Closed (Get-Date -Format 'yyyy-MM-dd HH:mm:ss')
        Show-Outcome $done $s.FullName
    }
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'; $name = $stamp; $n = 1
    while (Test-Path -LiteralPath (Join-Path $logs $name)) { $n++; $name = "$stamp-$n" }
    New-Item -ItemType Directory (Join-Path $logs $name) | Out-Null
    Limit-Sessions $logs
    # ASCII and the name only: cmd reads it, and composes the folder itself (%STATE%\logs\<name>).
    Set-Content -LiteralPath (Join-Path $State 'session.txt') -Value $name -Encoding Ascii
}

# Level: ok, stopped (Ctrl+C, the window closed) or wrong; Text: what happened, for the tester. $Code: the title's
# exit code, $null when its end was not seen.
function Get-Outcome([string]$Session, $Code) {
    $kinds = @(Get-ChildItem -LiteralPath $Session -File | Where-Object { $_.Name -match '^(crash|hang)-.*\.txt$' } | Sort-Object Name | ForEach-Object {
        $first = "$(Get-Content -LiteralPath $_.FullName -TotalCount 1)"
        if ($first -match '\bkind=([\w-]+)') { $Matches[1] } elseif ($_.Name -like 'hang-*') { 'hang' } else { 'crash' }
    })
    # (watchdog: the title ended itself; a hang report is written while the run goes on.)
    $said = @{ exception = 'the title crashed'; panic = 'the layer stopped on an error of its own (a panic)'; crash = 'the title crashed'
        'device-removed' = 'the graphics card was lost (device removed)'; hang = 'the title froze: no frame for a while (a hang)'
        watchdog = 'the title ended itself (an abort, a terminate or an exit code of its own)' }
    if ($kinds.Count) {
        $text = if ($said.ContainsKey($kinds[0])) { $said[$kinds[0]] } else { "the layer reported: $($kinds[0])" }
        if ($kinds.Count -gt 1) { $text += " ($($kinds.Count) reports of the layer)" }
        if ($Code -eq 0 -and -not @($kinds | Where-Object { $_ -ne 'hang' }).Count) { $text += '; then it went on, and ended normally' }
        return [pscustomobject]@{ Level = 'wrong'; Text = $text }
    }
    # (Closing the window is also a way to stop playing: said, packed, not shown as wrong.)
    if ($null -eq $Code) { return [pscustomobject]@{ Level = 'stopped'; Text = 'the window was closed before the title ended' } }
    if ($Code -eq 0) { return [pscustomobject]@{ Level = 'ok'; Text = 'the title ended normally' } }
    $hex = '0x{0:X8}' -f [int]$Code
    if ($Code -eq -1073741510) { return [pscustomobject]@{ Level = 'stopped'; Text = "the title was stopped (Ctrl+C, exit $hex)" } }
    if ($Code -eq -2005270523) { return [pscustomobject]@{ Level = 'wrong'; Text = "the graphics card was lost (exit $hex, device removed)" } }
    [pscustomobject]@{ Level = 'wrong'; Text = "the title ended with exit $Code ($hex)" }
}

# Every file of the session but what could not be cleaned ($Dirty: also when it could not be
# renamed ...-NOT-CLEANED.txt, held open by another process), and dumps of $script:MostDump or more.
function New-Package([string]$Session, [string]$Zip, [string[]]$Dirty) {
    $files = @(Get-ChildItem -LiteralPath $Session -File | Where-Object { $_.Name -notmatch '-NOT-CLEANED\.txt$|\.part$' -and $Dirty -notcontains $_.Name })
    $big = @($files | Where-Object { $_.Extension -eq '.dmp' -and $_.Length -ge $script:MostDump } | ForEach-Object { $_.Name })
    $files = @($files | Where-Object { $big -notcontains $_.Name })
    $dumps = @($files | Where-Object { $_.Extension -eq '.dmp' } | ForEach-Object { $_.Name })
    $ProgressPreference = 'SilentlyContinue'
    try { Compress-Archive -LiteralPath @($files | ForEach-Object { $_.FullName }) -DestinationPath $Zip -Force -CompressionLevel Optimal -ErrorAction Stop }
    catch { $Zip = $null }
    [pscustomobject]@{ Zip = $Zip; Dumps = $dumps; Big = $big }
}

function Complete-Session([string]$Session, $Scrubs, [switch]$Pack, [string]$Closed) {
    $ErrorActionPreference = 'SilentlyContinue'
    $run = Join-Path $Session 'run.txt'
    $exits = @(@(Get-Content -LiteralPath $run) -match '^exit=-?\d+$')
    $code = if ($exits.Count) { [int]($exits[-1] -replace '^exit=', '') } else { $null }
    $result = Get-Outcome $Session $code
    $zip = if ($result.Level -ne 'ok' -or $Pack) { Join-Path (Split-Path $Session) "VIctory-$(Split-Path $Session -Leaf).zip" }
    $lines = @("outcome=$($result.Level): $($result.Text)") + @(if ($zip) { "package=$(Split-Path $zip -Leaf)" })
    if ($Closed) { $lines = @("closed=the window was closed before this run was finished; finished by the next start, $Closed") + $lines }
    Add-Lines $run $lines
    # (All of them first: cleaning puts a new file in each one's place.)
    $texts = @(Get-ChildItem -LiteralPath $Session -Filter '*.txt' -File | Where-Object { $_.Name -notmatch '-NOT-CLEANED\.txt$' })
    $dirty = @(foreach ($t in $texts) {
        if (-not (Remove-PersonalFromFile $t.FullName $Scrubs)) { Rename-Item -LiteralPath $t.FullName ($t.BaseName + '-NOT-CLEANED.txt'); $t.Name }
    })
    $pack = if ($zip) { New-Package $Session $zip $dirty } else { [pscustomobject]@{ Zip = $null; Dumps = @(); Big = @() } }
    [pscustomobject]@{ Level = $result.Level; Text = $result.Text; Zip = $pack.Zip; Asked = [bool]$zip; Dumps = $pack.Dumps; Big = $pack.Big; Dirty = $dirty }
}

function Show-Outcome($Done, [string]$Session) {
    $send = if ($Done.Zip) { "send us this file: `"$($Done.Zip)`"" } else { "send us this folder, zipped: `"$Session`"" }
    if ($Done.Level -eq 'wrong') { Write-Host "== SOMETHING WENT WRONG: $($Done.Text). To tell us, $send" -ForegroundColor Yellow }
    elseif ($Done.Level -eq 'stopped') { Write-Host "== $($Done.Text). If something was wrong, $send" }
    elseif ($Done.Asked) { Write-Host "== $($Done.Text); nothing went wrong. For /debug, $send" }
    else { Write-Host "== $($Done.Text); nothing went wrong. This run's logs: `"$Session`"" }
    if ($Done.Asked -and -not $Done.Zip) { Write-Host 'warning: the folder could not be packed into a zip.' }
    foreach ($d in $Done.Dumps) { Write-Host "   The zip has $d, a copy of the title's memory when it fell: it can hold names or folders of yours that cannot be taken out of it. Take it out of the zip before sending if you do not want that." }
    foreach ($d in $Done.Big) { Write-Host "   $d is too big for the zip: it stays in the folder; send it only if we ask." }
    if ($Done.Dirty.Count) { Write-Host "warning: names or folders of yours could not be taken out of $($Done.Dirty -join ', '): left out of the zip, and renamed ...-NOT-CLEANED.txt: do not send those." }
    if ($Done.Zip -and (($Done.Level -eq 'wrong') -or ($Done.Asked -and $Done.Level -eq 'ok'))) { Start-Process explorer.exe "/select,`"$($Done.Zip)`"" }
}
