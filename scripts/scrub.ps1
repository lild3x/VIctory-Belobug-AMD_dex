# What a tester sends back, cleaned of who they are; dot-sourced by the scripts that write it:
#   . (Join-Path $PSScriptRoot 'scrub.ps1')
# Get-Scrubs: what is taken out and what it becomes. The game's folder, this checkout's, the
# user's (and %LOCALAPPDATA%) become <game>, <layer>, %USERPROFILE% (%LOCALAPPDATA%), with either
# slash, doubled as in Rust's {:?}; \Users\<name> becomes \Users\<user>, the user's and the PC's
# names <user> and <pc>, a Windows account's SID <sid>; with -Serials also this PC's serial
# numbers (firmware, board, disks, Windows' MachineGuid) become <serial>.
# Remove-Personal cleans a text, Remove-PersonalFromFile a file in place, and Test-Clean says
# whether the user's folder or name is still in a text.

# One pattern for a folder, however it is written: either slash, doubled in Rust's {:?}.
function Get-FolderPattern([string]$Folder) {
    $parts = @($Folder.TrimEnd('\', '/') -split '[\\/]+' | Where-Object { $_ } | ForEach-Object { [regex]::Escape($_) })
    if ($parts.Count -lt 2) { return $null }
    '(?i)' + ($parts -join '[\\/]+')
}

# This PC's serial numbers, as CIM and the registry say them (one CIM query a class: a second or
# so, after the title ended). What makers leave in place of a serial ("To be filled by O.E.M.",
# "Not Specified", "Unknown") is no one's, and would take out such words everywhere: only values
# with a digit in them count.
function Get-Serials {
    $asked = [ordered]@{
        Win32_BIOS = @('SerialNumber'); Win32_BaseBoard = @('SerialNumber')
        Win32_ComputerSystemProduct = @('IdentifyingNumber', 'UUID'); Win32_DiskDrive = @('SerialNumber')
    }
    $values = @()
    foreach ($class in $asked.Keys) {
        foreach ($item in @(Get-CimInstance $class -ErrorAction SilentlyContinue)) {
            foreach ($p in $asked[$class]) { $values += "$($item.$p)".Trim() }
        }
    }
    $values += "$((Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Cryptography' -ErrorAction SilentlyContinue).MachineGuid)"
    $values | Where-Object { $_.Length -ge 6 -and $_ -match '\d' -and $_ -notmatch '(?i)o\.?e\.?m|default|serial|filled|none|^(.)\1+$' } | Sort-Object -Unique
}

function Get-Scrubs([string]$GameDir, [string]$Root, [switch]$Serials) {
    $scrubs = [ordered]@{}
    $folders = @($GameDir, '<game>'), @($Root, '<layer>'), @($env:LOCALAPPDATA, '%LOCALAPPDATA%'), @($env:USERPROFILE, '%USERPROFILE%')
    foreach ($pair in $folders) {
        $p = if ($pair[0]) { Get-FolderPattern $pair[0] }
        if ($p) { $scrubs[$p] = $pair[1] }
    }
    $scrubs['(?i)([\\/]+Users[\\/]+)[^\\/:*?"<>|\r\n]+'] = '$1<user>'
    if ($env:USERNAME -and $env:USERNAME.Length -ge 3) { $scrubs['(?i)\b' + [regex]::Escape($env:USERNAME) + '\b'] = '<user>' }
    if ($env:COMPUTERNAME -and $env:COMPUTERNAME.Length -ge 4) { $scrubs['(?i)\b' + [regex]::Escape($env:COMPUTERNAME) + '\b'] = '<pc>' }
    $scrubs['S-1-5-21(-\d+){3,4}'] = '<sid>'
    if ($Serials) { foreach ($s in @(Get-Serials)) { $scrubs['(?i)' + [regex]::Escape($s)] = '<serial>' } }
    $scrubs
}

function Remove-Personal([string]$Text, $Scrubs) {
    foreach ($p in $Scrubs.Keys) { $Text = [regex]::Replace($Text, $p, $Scrubs[$p]) }
    $Text
}

# Whether $Text still has the user's folder or \Users\<the user's name> in it.
function Test-Clean([string]$Text) {
    if ($env:USERPROFILE -and $Text.IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0) { return $false }
    -not ($env:USERNAME -and [regex]::IsMatch($Text, '(?i)[\\/]Users[\\/]+' + [regex]::Escape($env:USERNAME)))
}

# The file, 8 MB at a time cut at a line's end, so that no folder is split between two, into
# a file of its own that takes the file's place only when all of it was cleaned: whether so.
function Remove-PersonalFromFile([string]$Path, $Scrubs) {
    $ErrorActionPreference = 'Stop'
    $temp = "$Path.part"; $reader = $null; $writer = $null; $clean = $true
    try {
        $reader = New-Object IO.StreamReader($Path)
        $writer = New-Object IO.StreamWriter($temp, $false, (New-Object Text.UTF8Encoding($false)))
        $buffer = New-Object char[] (8MB); $carry = ''
        while (($n = $reader.Read($buffer, 0, $buffer.Length)) -gt 0) {
            $text = $carry + [string]::new($buffer, 0, $n)
            $cut = $text.LastIndexOf("`n") + 1
            if ($cut -eq 0) { $carry = $text; continue }
            $carry = $text.Substring($cut)
            $done = Remove-Personal $text.Substring(0, $cut) $Scrubs
            $clean = $clean -and (Test-Clean $done)
            $writer.Write($done)
        }
        $done = Remove-Personal $carry $Scrubs
        $writer.Write($done)
        $clean = $clean -and (Test-Clean $done)
        $reader.Close(); $writer.Close()
        if ($clean) { Move-Item -Force -LiteralPath $temp -Destination $Path } else { Remove-Item -LiteralPath $temp }
        return $clean
    } catch {
        if ($reader) { $reader.Close() }
        if ($writer) { $writer.Close() }
        Remove-Item -LiteralPath $temp -ErrorAction SilentlyContinue
        return $false
    }
}

# $Lines at the end of $Path, in UTF-8 with no byte order mark in the middle of the file.
function Add-Lines([string]$Path, [string[]]$Lines) {
    [IO.File]::AppendAllText($Path, (($Lines -join "`r`n") + "`r`n"), (New-Object Text.UTF8Encoding($false)))
}

# $Lines as one text, cleaned, to $Path (UTF-8); a line that cannot be cleaned is left out.
function Write-Clean([string]$Path, [string[]]$Lines, $Scrubs) {
    $kept = foreach ($line in $Lines) {
        $done = Remove-Personal $line $Scrubs
        if (Test-Clean $done) { $done }
    }
    Set-Content -LiteralPath $Path -Value @($kept) -Encoding UTF8
}
