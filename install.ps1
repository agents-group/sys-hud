#requires -Version 5.1
param([switch]$NoLaunch)

$ErrorActionPreference = 'Stop'

$src = Join-Path $PSScriptRoot 'dist\SysHUD'
if (-not (Test-Path -LiteralPath (Join-Path $src 'SysHUD.exe'))) {
    $src = $PSScriptRoot
}
$srcExe = Join-Path $src 'SysHUD.exe'
if (-not (Test-Path -LiteralPath $srcExe)) {
    throw '请先运行 build.ps1 生成 dist\SysHUD，或在解压后的目录里运行本脚本'
}

$dest = Join-Path $env:LOCALAPPDATA 'Programs\SysHUD'
$destExe = Join-Path $dest 'SysHUD.exe'
New-Item -ItemType Directory -Path $dest -Force | Out-Null

$running = Get-Process -Name SysHUD -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq $destExe }
if ($running) {
    $running | Stop-Process -Force
    Start-Sleep -Milliseconds 600
}

Copy-Item -Path (Join-Path $src '*') -Destination $dest -Recurse -Force
Write-Host "installed: $destExe"

if (-not $NoLaunch) {
    Start-Process -FilePath $destExe
}
