#requires -Version 5.1
param(
    [string]$PyInstaller = ""
)

$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot

if (-not $PyInstaller) {
    $candidates = @(
        (Join-Path $PSScriptRoot '.venv\Scripts\pyinstaller.exe'),
        'F:\pyside\venv\Scripts\pyinstaller.exe',
        (Get-Command pyinstaller.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source)
    ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }
    $PyInstaller = @($candidates)[0]
}

if (-not $PyInstaller) {
    throw '找不到 pyinstaller.exe，请先 pip install pyinstaller 或传 -PyInstaller <path>'
}

Write-Host "using $PyInstaller"
& $PyInstaller --noconfirm --windowed --name SysHUD --icon resources\icon.ico --add-data "resources\sampler.ps1;resources" run.pyw
if ($LASTEXITCODE -ne 0) {
    throw "pyinstaller 失败，退出码 $LASTEXITCODE"
}

Write-Host "built: $(Join-Path $PSScriptRoot 'dist\SysHUD\SysHUD.exe')"
