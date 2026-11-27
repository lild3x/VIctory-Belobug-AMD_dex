# What start.cmd and its scripts find out about this PC, dot-sourced by them:
#   . (Join-Path $PSScriptRoot 'pc.ps1')
# Get-Card: the graphics card the title's buffers are sized by; Get-CardBuffers: the most MB
# of them on it; Get-WarmState and Test-Warm: whether the driver's pipelines are made for this
# build of the layer and these drivers; Get-FoundKey: what all of that depends on.

$script:DisplayClass = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
$script:Controllers = $null
$script:PcFolder = $PSScriptRoot

# The display adapters Windows has present: one CIM query a process (it can take a second).
function Get-Controllers {
    if ($null -eq $script:Controllers) {
        $script:Controllers = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue)
    }
    $script:Controllers
}

# The display class's entries in the registry: Name, MB of the card's own memory, Driver.
# The size is the registry's 64-bit one: Win32_VideoController's AdapterRAM is 32-bit and
# stops at 4 GB. Entries of cards no longer there are among them (Get-Card leaves them out).
function Get-CardEntries {
    foreach ($key in Get-ChildItem $script:DisplayClass -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match '^\d{4}$' }) {
        $p = Get-ItemProperty $key.PSPath -ErrorAction SilentlyContinue
        if (-not $p) { continue }
        $size = $p.'HardwareInformation.qwMemorySize'
        if ($size -is [byte[]] -and $size.Length -ge 8) { $size = [BitConverter]::ToInt64($size, 0) }
        $mb = if ($size) { [int64]([int64]$size / 1MB) } else { 0 }
        [pscustomobject]@{ Name = "$($p.DriverDesc)"; MB = $mb; Driver = "$($p.DriverVersion)" }
    }
}

# The card with the most memory of its own among those present (nothing when none says
# its memory), and in Big how many adapters present (CIM's, one each: an entry left in the
# registry by an older driver is not counted twice) have an entry of 1 GB or more: the layer
# takes the adapter Windows gives first, which on a PC with two is not always this one.
function Get-Card {
    $present = @(Get-Controllers | ForEach-Object { $_.Name })
    $cards = @(Get-CardEntries | Where-Object { $_.MB -gt 0 -and $_.Name -and ($present.Count -eq 0 -or $present -contains $_.Name) })
    $big = @($cards | Where-Object { $_.MB -ge 1024 } | ForEach-Object { $_.Name })
    $count = @($present | Where-Object { $big -contains $_ }).Count
    $card = $cards | Sort-Object MB -Descending | Select-Object -First 1
    if ($card) { $card | Add-Member -NotePropertyName Big -NotePropertyValue $count -PassThru }
}

# The most MB of title buffers kept on the card (VICTORY_CARD_BUFFERS_MB) for $card, and how:
# "rule", or "measured" when start.cmd /tune (scripts\tune.ps1) kept a better number for this
# card in <State>\card-buffers.txt (-Rule: the rule's all the same).
# linux/recipe.env.txt has 2048, measured on a card of 12 GB (never less with a threshold of
# 1 MiB: 512 gave 3.6 fps there), and a fork on Windows had the same on another card of 12 GB:
# so 2048 up to 12 GB. (A quarter there, 3056, was measured on an RTX 5070 12 GB: 81.0 ms a
# frame against 73.0 with 2048, the same scene, build and picture.) For more memory a quarter
# of it, 8192 at most, so that the copies' "before" twins still leave room for textures and
# render targets: the layer's own rule for budgets of 20 GiB or more (shadow.rs,
# default_card_limits_mb; below that it has 2048). The layer makes no copy once the card is full.
function Get-CardBuffers($Card, [string]$State, [switch]$Rule) {
    $most = if ($Card.MB -le 12800) { 2048 } else { [Math]::Min([int64][Math]::Floor($Card.MB / 4), 8192) }
    $kept = @(Get-Content (Join-Path $State 'card-buffers.txt') -ErrorAction SilentlyContinue)
    if (-not $Rule -and $kept.Count -ge 3 -and $kept[0] -match '^\d+$' -and $kept[1] -eq $Card.Name -and $kept[2] -eq "$($Card.MB)") {
        return [pscustomobject]@{ MB = [int64]$kept[0]; How = 'measured' }
    }
    [pscustomobject]@{ MB = $most; How = 'rule' }
}

# What a finished warm holds for: this build of the layer and these graphics drivers.
function Get-WarmState([string]$Runner) {
    $build = Get-Item $Runner
    $drivers = @(Get-Controllers | ForEach-Object { $_.DriverVersion } | Sort-Object) -join ','
    '{0} {1} {2}' -f $build.LastWriteTimeUtc.Ticks, $build.Length, $drivers
}

# Whether the driver's pipelines are made for this build of the layer and these drivers.
# Another build or driver than the last warm was for: the layer knows whether its pipelines
# hold for it (the translator and the driver): asked for at most one more, it says how many
# are left to make. None: nothing to warm again.
function Test-Warm([string]$Runner, [string]$Cache) {
    $complete = Join-Path $Cache 'pipelines\warm-complete.txt'
    $known = Join-Path $Cache 'pipelines\known-pipelines.bin'
    $state = Get-WarmState $Runner
    if ((Test-Path $complete) -and (Get-Content $complete -TotalCount 1) -eq $state) { return $true }
    if ((Test-Path $known) -and (Get-Item $known).Length -ge 1MB) {
        $said = & $Runner warm --limit 1
        if ($LASTEXITCODE -eq 0 -and ($said -join ' ') -match '; 0 to make') {
            Set-Content $complete $state
            return $true
        }
    }
    $false
}

# What scripts\found.ps1 found depends on, without asking CIM: the layer's build, the display
# class's entries (a new driver or card changes them), a /tune result, the last warm, and
# these scripts themselves (a changed rule reaches a PC that has found.txt already).
function Get-FoundKey([string]$Runner, [string]$Cache, [string]$State) {
    $parts = @($Cache)
    $files = @($Runner, (Join-Path $script:PcFolder 'pc.ps1'), (Join-Path $script:PcFolder 'found.ps1'))
    foreach ($file in $files) {
        $item = Get-Item $file
        $parts += '{0}|{1}|{2}' -f $item.FullName, $item.LastWriteTimeUtc.Ticks, $item.Length
    }
    $parts += @(Get-CardEntries | ForEach-Object { '{0}|{1}|{2}' -f $_.Name, $_.MB, $_.Driver })
    foreach ($file in (Join-Path $State 'card-buffers.txt'), (Join-Path $Cache 'pipelines\warm-complete.txt')) {
        $parts += @(Get-Content $file -ErrorAction SilentlyContinue)
    }
    $sha = [Security.Cryptography.SHA256]::Create()
    $hash = $sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($parts -join "`n"))
    ([BitConverter]::ToString($hash) -replace '-', '').Substring(0, 32)
}
