# Initial D THE ARCADE Season 5: one double-click launch.
#
# Stops a previous cabinet, maps the drives the Windows loader does not (E: AMFS, Y: AppData),
# clears the run directory's links, and starts cabinet 2 of the store network with the cards saved
# on douggle.us. The desktop shortcut runs this file; LAUNCH-WINDOWS.md is the manual version.

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$game = 'C:\IDAS5'
$run = Join-Path $env:LOCALAPPDATA 'WindowsArcadeLoader\wal\alls\initial-d-the-arcade-season-5'

Set-Location -LiteralPath $root

if (-not (Test-Path -LiteralPath (Join-Path $game 'AMFS'))) {
    Write-Host "The dump is not at $game - edit this script's `$game." -ForegroundColor Red
    exit 1
}

# 1. a previous run's processes and the run directory's junctions (links only, never the dump)
if (Test-Path -LiteralPath (Join-Path $root 'reset-run.ps1')) {
    & (Join-Path $root 'reset-run.ps1')
}

# 2. the cabinet's drives: per logon session, so every launch sets them again
foreach ($drive in @(@('E:', (Join-Path $game 'AMFS')), @('Y:', (Join-Path $game 'AppData')))) {
    $letter, $target = $drive
    cmd /c "subst $letter /d" 2>$null | Out-Null
    subst $letter $target | Out-Null
    Write-Host "$letter -> $target"
}

# 3. the run directory itself, now that it holds no junctions to the dump
if (Test-Path -LiteralPath $run) {
    Remove-Item -LiteralPath $run -Recurse -Force -ErrorAction SilentlyContinue
}

# 4. the launch: cabinet 2 (DIP 0A, 192.168.1.189, router 192.168.1.127) with the shared cards
Write-Host ''
Write-Host 'starting Initial D THE ARCADE Season 5 (link, cards on douggle.us)...'
& (Join-Path $root 'arcade-launcher.exe') run $game `
    --profile 'link/initial-d-the-arcade-season-5-cab2.yaml' `
    --profile 'link/remote-cards.yaml'

if ($LASTEXITCODE -ne 0) {
    Write-Host "the launcher exited with $LASTEXITCODE" -ForegroundColor Red
}
