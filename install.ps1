#requires -Version 5.1
param([switch]$NoLaunch)

$ErrorActionPreference = 'Stop'

$srcExe = $null
foreach ($dir in @($PSScriptRoot, (Join-Path $PSScriptRoot 'rust\target\release'))) {
    $candidate = Join-Path $dir 'syshud.exe'
    if (Test-Path -LiteralPath $candidate) {
        $srcExe = $candidate
        break
    }
}
if (-not $srcExe) {
    throw '找不到 syshud.exe：请先 cargo build --release --manifest-path rust\Cargo.toml，或在解压后的发行目录里运行本脚本'
}

$dest = Join-Path $env:LOCALAPPDATA 'Programs\SysHUD'
$destExe = Join-Path $dest 'syshud.exe'
New-Item -ItemType Directory -Path $dest -Force | Out-Null

$running = Get-Process -Name syshud -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq $destExe }
if ($running) {
    $running | Stop-Process -Force
    Start-Sleep -Milliseconds 600
}

Copy-Item -LiteralPath $srcExe -Destination $destExe -Force
Write-Host "installed: $destExe"

if (-not $NoLaunch) {
    Start-Process -FilePath $destExe
}
