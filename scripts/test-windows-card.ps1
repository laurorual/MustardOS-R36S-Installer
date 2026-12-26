# SPDX-License-Identifier: GPL-2.0-or-later
# The Windows card access end to end on a virtual disk (no card is touched):
#   scripts\test-windows-card.ps1 -Images DIR -Tool r36s-card.exe
# DIR holds v1.3.2.1 and v1.3.3 (.img.xz and .p2.img.sha256). As administrator;
# the tool built with --features loop-cards.
param([Parameter(Mandatory)][string]$Images, [Parameter(Mandatory)][string]$Tool)
$ErrorActionPreference = 'Stop'
$name = 'MustardOS-R36S-port'
$old = "$Images\$name-v1.3.2.1"; $new = "$Images\$name-v1.3.3"
$work = Join-Path $env:TEMP 'r36s-card-test'
$vhd = "$work\card.vhd"

function Card { # runs the tool; its text, or a stop if it failed
    $text = & $Tool @args 2>$null | Out-String
    if ($LASTEXITCODE) { throw "FAIL: r36s-card $args ($LASTEXITCODE)" }
    $text
}
function Is($what, $got, $want) {
    if ("$got" -ne "$want") { throw "FAIL ${what}: '$got', expected '$want'" }
    Write-Host "ok $what"
}
function Disk([string[]]$lines) {
    $lines | Set-Content "$work\diskpart.txt"
    $out = diskpart /s "$work\diskpart.txt"
    if ($LASTEXITCODE) { throw "FAIL diskpart: $out" }
}
function Published($file) { (Get-Content "$file.p2.img.sha256").Split(' ')[0] }
function Letter($n, $part) { # a drive letter for a partition, as Windows gives a card
    Update-Disk -Number $n
    $p = Get-Partition -DiskNumber $n -PartitionNumber $part
    if (-not $p.DriveLetter -or $p.DriveLetter -eq [char]0) { $p | Add-PartitionAccessPath -AssignDriveLetter; $p = Get-Partition -DiskNumber $n -PartitionNumber $part }
    $p.DriveLetter
}

New-Item -ItemType Directory -Force $work | Out-Null
Disk "create vdisk file=`"$vhd`" maximum=8192 type=expandable", "select vdisk file=`"$vhd`"", 'attach vdisk'
try {
    Start-Sleep 3
    $n = (Get-Disk | Where-Object { $_.Location -eq $vhd }).Number
    if ($null -eq $n) { $n = (Get-DiskImage -ImagePath $vhd).Number }
    $card = "\\.\PhysicalDrive$n"
    Write-Host "the test disk is $card"
    $list = Card list
    Is 'only the test disk is listed' ([regex]::Matches($list, 'PhysicalDrive').Count) 1
    Is 'it is not ours yet' ($list -match 'ours: false') $true

    Card install "$old.img.xz" $card | Out-Null
    Card finish $card | Out-Null
    Is 'installed: listed as ours' ((Card list) -match 'ours: true') $true
    Is 'version read' ((Card info $card) -match 'v1\.3\.2\.1') $true

    # as after the first start: games on an exFAT p3, and both volumes in use
    $boot = Letter $n 1
    Is 'p1 opens in Windows' (Test-Path "${boot}:\models.txt") $true
    Set-Partition -DiskNumber $n -PartitionNumber 3 -MbrType 7
    Get-Partition -DiskNumber $n -PartitionNumber 3 | Format-Volume -FileSystem exFAT -NewFileSystemLabel GAMES -Force | Out-Null
    $games = Letter $n 3
    $bytes = [byte[]]::new(30MB); [Random]::new(7).NextBytes($bytes)
    [IO.File]::WriteAllBytes("${games}:\game.bin", $bytes)
    $sum = (Get-FileHash "${games}:\game.bin").Hash
    Is 'the label is listed' ((Card list) -match 'GAMES') $true

    Is 'update: p2 = the published p2' ((Card update "$new.img.xz" $card "$work\saved") -match (Published $new)) $true
    Card finish $card | Out-Null
    Is 'update: version' ((Card info $card) -match 'v1\.3\.3"') $true
    Is 'update: the game is the same' (Get-FileHash "$(Letter $n 3):\game.bin").Hash $sum

    Card model $card r36s-v12-2023-08-18-panel-4 | Out-Null
    Is 'model written' ((Get-Content "$(Letter $n 1):\model.txt" -Raw) -match 'panel-4') $true

    # a file open in another program: the app must refuse, not force it
    $held = [IO.File]::Open("$(Letter $n 3):\game.bin", 'Open', 'Read', 'Read')
    $why = & $Tool install "$new.img.xz" $card 2>&1 | Out-String
    Is 'in use: refused' ($why -match 'another program') $true
    $held.Close()
    Is 'in use: nothing changed' (Get-FileHash "$(Letter $n 3):\game.bin").Hash $sum

    Card restore $card "$work\saved" | Out-Null
    Card finish $card | Out-Null
    Is 'way back: version' ((Card info $card) -match 'v1\.3\.2\.1') $true
    Is 'way back: the game is the same' (Get-FileHash "$(Letter $n 3):\game.bin").Hash $sum

    Card install "$new.img.xz" $card | Out-Null
    Is 'installed again over mounted volumes' ((Card info $card) -match 'v1\.3\.3"') $true
    Write-Host 'ALL OK'
}
finally {
    # the eject at the end of a job may have taken the disk out already
    Dismount-DiskImage -ImagePath $vhd -ErrorAction SilentlyContinue | Out-Null
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
