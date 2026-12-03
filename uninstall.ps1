$ErrorActionPreference = "Stop"

$AppName = "KoalaRegionMirror"
$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\$AppName"
$StartMenuShortcut = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\$AppName.lnk"
$DesktopShortcut = Join-Path ([Environment]::GetFolderPath("Desktop")) "$AppName.lnk"
$RegPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$AppName"

Get-Process -Name "koala_region_mirror" -ErrorAction SilentlyContinue | Stop-Process -Force

if (Test-Path $StartMenuShortcut) { Remove-Item $StartMenuShortcut -Force }
if (Test-Path $DesktopShortcut) { Remove-Item $DesktopShortcut -Force }
if (Test-Path $RegPath) { Remove-Item $RegPath -Recurse -Force }
if (Test-Path $InstallDir) { Remove-Item $InstallDir -Recurse -Force }

Write-Host "$AppName has been uninstalled." -ForegroundColor Yellow
