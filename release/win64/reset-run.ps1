# Clears what a previous launch of Initial D THE ARCADE Season 5 leaves behind, so the next
# launch does not stop at "removing ...: Access is denied":
#   * the amdaemon.exe / wal-loader.exe / game processes that outlive the launcher
#   * the run directory's folder links (junctions). Links only: their targets (the dump) are
#     never touched, and the launcher recreates the links at the next start.
# Usage:  .\reset-run.ps1
$run = Join-Path $env:LOCALAPPDATA 'WindowsArcadeLoader\wal\alls\initial-d-the-arcade-season-5'

Get-Process amdaemon, wal-loader, wal-loader64, GameProject-Win64-Shipping -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -like "$run*" } |
    ForEach-Object { Write-Host "stopping $($_.Name) ($($_.Id))"; Stop-Process -Id $_.Id -Force }
Start-Sleep -Seconds 2

function Remove-Links([string]$dir) {
    foreach ($sub in [IO.Directory]::GetDirectories($dir)) {
        if ([IO.File]::GetAttributes($sub) -band [IO.FileAttributes]::ReparsePoint) {
            [IO.Directory]::Delete($sub, $false)   # removes the link itself, not its target
            Write-Host "removed link $($sub.Substring($run.Length + 1))"
        } else {
            Remove-Links $sub
        }
    }
}
if (Test-Path $run) { Remove-Links $run }
