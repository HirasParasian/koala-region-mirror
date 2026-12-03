param(
    [switch]$DesktopShortcut
)

$ErrorActionPreference = "Stop"

$AppName = "KoalaRegionMirror"
$ExeName = "koala_region_mirror.exe"
$SourceExe = Join-Path $PSScriptRoot "target\release\$ExeName"

if (-not (Test-Path $SourceExe)) {
    Write-Error "Release binary not found at '$SourceExe'. Run 'cargo build --release' first."
}

$InstallDir = Join-Path $env:LOCALAPPDATA "Programs\$AppName"
$TargetExe = Join-Path $InstallDir $ExeName
$UninstallScript = Join-Path $InstallDir "uninstall.ps1"

# Stop running instance if present
Get-Process -Name "koala_region_mirror" -ErrorAction SilentlyContinue | Stop-Process -Force

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item -Path $SourceExe -Destination $TargetExe -Force
Copy-Item -Path (Join-Path $PSScriptRoot "uninstall.ps1") -Destination $UninstallScript -Force

$WshShell = New-Object -ComObject WScript.Shell

# Start Menu Shortcut
$StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$StartMenuShortcut = Join-Path $StartMenuDir "$AppName.lnk"
$Shortcut = $WshShell.CreateShortcut($StartMenuShortcut)
$Shortcut.TargetPath = $TargetExe
$Shortcut.WorkingDirectory = $InstallDir
$Shortcut.IconLocation = "$TargetExe,0"
$Shortcut.Description = "Borderless Picture-in-Picture & Region Mirror"
$Shortcut.Save()

if ($DesktopShortcut) {
    $DesktopDir = [Environment]::GetFolderPath("Desktop")
    $DesktopLnk = Join-Path $DesktopDir "$AppName.lnk"
    $DLnk = $WshShell.CreateShortcut($DesktopLnk)
    $DLnk.TargetPath = $TargetExe
    $DLnk.WorkingDirectory = $InstallDir
    $DLnk.IconLocation = "$TargetExe,0"
    $DLnk.Description = "Borderless Picture-in-Picture & Region Mirror"
    $DLnk.Save()
}

# Register in HKCU Uninstall so it shows in Windows Installed Apps
$RegPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$AppName"
New-Item -Path $RegPath -Force | Out-Null
Set-ItemProperty -Path $RegPath -Name "DisplayName" -Value $AppName
Set-ItemProperty -Path $RegPath -Name "DisplayIcon" -Value "$TargetExe,0"
Set-ItemProperty -Path $RegPath -Name "DisplayVersion" -Value "0.1.0"
Set-ItemProperty -Path $RegPath -Name "Publisher" -Value "KoalaRegionMirror"
Set-ItemProperty -Path $RegPath -Name "InstallLocation" -Value $InstallDir
Set-ItemProperty -Path $RegPath -Name "UninstallString" -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$UninstallScript`""
Set-ItemProperty -Path $RegPath -Name "NoModify" -Value 1 -Type DWord
Set-ItemProperty -Path $RegPath -Name "NoRepair" -Value 1 -Type DWord

Write-Host "$AppName installed to $InstallDir" -ForegroundColor Green
Write-Host "Start Menu shortcut created: $StartMenuShortcut" -ForegroundColor Cyan
