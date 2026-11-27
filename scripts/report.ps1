# What a run's folder says of the PC, the settings and the run; dot-sourced by scripts\session.ps1
# after pc.ps1. Lines key=value, which tools\crash-report.py reads:
#   pc.txt   windows=, processor=, memory=, gpu_scheduling=, card= (a card each), rebar= (a card
#            each, when CIM says its memory windows), buffers=, gpu_preference=, disk=
#   env.txt  NAME="value" for each VICTORY_*, VKD3D_* and RUST_* the layer starts with (in quotes,
#            so that spaces around a value show), then before NAME="value" for those set before
#            start.cmd (it writes them to <State>\env-before.txt, as cmd's set shows them)
#   run.txt  started=, mode=, game_found=, layer=, layer_bytes=, layer_date=, layer_sha256=,
#            own_build=, commit=, breadcrumbs=, game=, game_bytes=, game_date=, shaders_rpf=,
#            warm=, shaders_exit=, command=, working_folder=, pid=, wrapper_pid= as the title
#            starts; ended=, seconds=, exit=, exit_hex= when it has ended; then scripts\logs.ps1
#            adds outcome= and package= (closed= when the window was closed before the end).

# The card's largest memory window (PCI BAR) in MB, as Windows gave it: about the whole of the
# card's memory with resizable BAR, 256 without. Nothing when CIM does not say.
function Get-LargestWindow($Controller) {
    $id = "$($Controller.PNPDeviceID)" -replace '\\', '\\'
    $pnp = Get-CimInstance Win32_PnPEntity -Filter "PNPDeviceID='$id'" -ErrorAction SilentlyContinue
    if (-not $pnp) { return $null }
    $sizes = @(Get-CimAssociatedInstance -InputObject $pnp -ResultClassName Win32_DeviceMemoryAddress -ErrorAction SilentlyContinue |
        ForEach-Object { ([double]$_.EndingAddress - [double]$_.StartingAddress + 1) / 1MB } | Where-Object { $_ -gt 0 })
    if ($sizes.Count) { [int64]($sizes | Measure-Object -Maximum).Maximum }
}

function Get-PcLines([string]$Runner, [string[]]$Drives) {
    $os = Get-CimInstance Win32_OperatingSystem
    $cv = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
    $cpu = @(Get-CimInstance Win32_Processor)[0]
    $gd = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers'
    "windows=$($os.Caption) $($cv.DisplayVersion) build $($os.BuildNumber).$($cv.UBR), $($os.OSArchitecture)"
    "processor=$("$($cpu.Name)".Trim()), $($cpu.NumberOfCores) cores, $($cpu.NumberOfLogicalProcessors) threads"
    "memory={0:N1} GB, {1:N1} GB free as the title started; page file and memory up to {2:N1} GB" -f ($os.TotalVisibleMemorySize / 1MB), ($os.FreePhysicalMemory / 1MB), ($os.TotalVirtualMemorySize / 1MB)
    "gpu_scheduling=HwSchMode $($gd.HwSchMode) (2: by the card), TdrDelay $($gd.TdrDelay)"
    foreach ($c in Get-Controllers) {
        $mb = @(Get-CardEntries | Where-Object { $_.Name -eq $c.Name } | Select-Object -First 1).MB
        $date = if ($c.DriverDate) { $c.DriverDate.ToString('yyyy-MM-dd') }
        "card=$($c.Name), $mb MB, driver $($c.DriverVersion) of $date, $($c.CurrentHorizontalResolution)x$($c.CurrentVerticalResolution) $($c.CurrentRefreshRate) Hz, status $($c.Status)"
        $bar = Get-LargestWindow $c
        if ($bar) { "rebar=$($c.Name): largest memory window $bar MB (resizable BAR: about the card's memory when on, 256 MB when off)" }
    }
    $card = Get-Card
    "buffers=sized by $($card.Name) ($($card.MB) MB); cards of 1 GB or more: $($card.Big)"
    $pref = (Get-ItemProperty 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences').$Runner
    "gpu_preference=$(if ($pref) { $pref } else { 'none' }) (Settings, System, Display, Graphics)"
    foreach ($d in @($Drives | Where-Object { $_ } | Sort-Object -Unique)) {
        $v = Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='$d'"
        if ($v) { "disk={0} {1:N1} GB free of {2:N1} GB" -f $d, ($v.FreeSpace / 1GB), ($v.Size / 1GB) }
    }
}

function Get-EnvLines([string]$Before) {
    $names = '^(VICTORY_|VKD3D_|RUST_)'
    Get-ChildItem Env: | Where-Object { $_.Name -match $names } | Sort-Object Name | ForEach-Object { "$($_.Name)=`"$($_.Value)`"" }
    foreach ($line in @(Get-Content -LiteralPath $Before -ErrorAction SilentlyContinue)) {
        $name, $value = $line -split '=', 2
        if ($name -match $names -and $null -ne $value) { "before $name=`"$value`"" }
    }
}

function Get-RunStart($Title, [string]$Runner, [string]$Game, [string]$Root, [string]$Mode, [string]$Found, [string]$ShadersExit, [string]$Command) {
    $r = Get-Item -LiteralPath $Runner; $g = Get-Item -LiteralPath $Game
    $commit = $null
    if (Get-Command git -ErrorAction SilentlyContinue) { try { $commit = & git -C $Root rev-parse --short HEAD 2>$null } catch { } }
    # start.cmd takes an executable beside it (an extracted release) before this checkout's build.
    $own = @('target\release\victory.exe', 'target\diag\victory.exe') | Where-Object { (Join-Path $Root $_) -ieq $r.FullName }
    $sha = "$((Get-FileHash -LiteralPath $Runner -Algorithm SHA256).Hash)"
    $done = if ($env:VICTORY_CACHE_DIR) { Join-Path $env:VICTORY_CACHE_DIR 'pipelines\warm-complete.txt' }
    $warm = if ($done -and (Test-Path -LiteralPath $done)) { if ((Get-Content -LiteralPath $done -TotalCount 1) -eq (Get-WarmState $Runner)) { 'yes' } else { 'no: for another build or driver' } } else { 'never done' }
    "started=$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')"
    "mode=$Mode"
    "game_found=$Found"
    "layer=$($r.FullName)"
    "layer_bytes=$($r.Length)"
    "layer_date=$($r.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss'))"
    "layer_sha256=$(if ($sha.Length -ge 16) { $sha.Substring(0, 16) } else { 'unknown' })"
    "own_build=$(if ($own) { 'yes' } else { "no: it may not have this checkout's code" })"
    "commit=$(if ($commit) { $commit } else { 'unknown' })"
    "breadcrumbs=$(if ($Mode -eq 'diag') { 'a diagnostics build' } else { 'none: a release build has no device-removed breadcrumbs' })"
    "game=$($g.FullName)"
    "game_bytes=$($g.Length)"
    "game_date=$($g.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss'))"
    "shaders_rpf=$(if (Test-Path -LiteralPath (Join-Path $g.DirectoryName 'shaders.rpf')) { 'yes' } else { 'no' })"
    "warm=$warm"
    "shaders_exit=$ShadersExit"
    "command=$Command"
    "working_folder=$Root"
    "pid=$($Title.Id)"
    "wrapper_pid=$PID"
}

function Get-RunEnd($Title, [datetime]$Began) {
    $code = [int]$Title.ExitCode
    "ended=$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')"
    "seconds=$([int]((Get-Date) - $Began).TotalSeconds)"
    "exit=$code"
    # (X8 of a negative Int32 is its two's complement: -1073741819 is C0000005.)
    "exit_hex=0x{0:X8}" -f $code
}
