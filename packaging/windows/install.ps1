param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "VelvetAmp"),
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"
$Version = "0.1.0"
$SourceDir = $PSScriptRoot

Write-Host "Installing VelvetAmp $Version to $InstallDir..." -ForegroundColor Cyan

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item -Force (Join-Path $SourceDir "velvetamp.exe") (Join-Path $InstallDir "velvetamp.exe")
if (Test-Path (Join-Path $SourceDir "velvetamp.ico")) {
    Copy-Item -Force (Join-Path $SourceDir "velvetamp.ico") (Join-Path $InstallDir "velvetamp.ico")
}
if (Test-Path (Join-Path $SourceDir "uninstall.ps1")) {
    Copy-Item -Force (Join-Path $SourceDir "uninstall.ps1") (Join-Path $InstallDir "uninstall.ps1")
}

$ExePath = Join-Path $InstallDir "velvetamp.exe"
$IconPath = Join-Path $InstallDir "velvetamp.ico"

# Create Start Menu & Desktop shortcuts
$WshShell = New-Object -ComObject WScript.Shell
$StartMenuDir = Join-Path ([Environment]::GetFolderPath("Programs")) "VelvetAmp"
New-Item -ItemType Directory -Force -Path $StartMenuDir | Out-Null

foreach ($lnkPath in @(
    (Join-Path $StartMenuDir "VelvetAmp.lnk"),
    (Join-Path ([Environment]::GetFolderPath("Desktop")) "VelvetAmp.lnk")
)) {
    $sc = $WshShell.CreateShortcut($lnkPath)
    $sc.TargetPath = $ExePath
    $sc.WorkingDirectory = $InstallDir
    $sc.Description = "VelvetAmp - Native Rust MPEG & Audio Player"
    if (Test-Path $IconPath) { $sc.IconLocation = $IconPath }
    $sc.Save()
}

# Register per-user file associations (Open With) without requiring Admin
$ProgId = "VelvetAmp.Audio"
New-Item -Path "HKCU:\Software\Classes\$ProgId" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$ProgId" -Name "(Default)" -Value "VelvetAmp Audio File"
New-Item -Path "HKCU:\Software\Classes\$ProgId\DefaultIcon" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$ProgId\DefaultIcon" -Name "(Default)" -Value $IconPath
New-Item -Path "HKCU:\Software\Classes\$ProgId\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Classes\$ProgId\shell\open\command" -Name "(Default)" -Value "`"$ExePath`" `"%1`""

foreach ($ext in @(".mp3", ".mp2", ".mp1", ".mpeg", ".flac", ".wav", ".ogg", ".m4a", ".aac", ".m3u", ".m3u8")) {
    $key = "HKCU:\Software\Classes\$ext\OpenWithProgids"
    New-Item -Path $key -Force | Out-Null
    New-ItemProperty -Path $key -Name $ProgId -Value "" -PropertyType String -Force | Out-Null
}

# Register Add/Remove Programs uninstaller entry
$UninstKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VelvetAmp"
New-Item -Path $UninstKey -Force | Out-Null
Set-ItemProperty -Path $UninstKey -Name "DisplayName" -Value "VelvetAmp"
Set-ItemProperty -Path $UninstKey -Name "DisplayVersion" -Value $Version
Set-ItemProperty -Path $UninstKey -Name "Publisher" -Value "VelvetAmp"
Set-ItemProperty -Path $UninstKey -Name "DisplayIcon" -Value $IconPath
Set-ItemProperty -Path $UninstKey -Name "InstallLocation" -Value $InstallDir
Set-ItemProperty -Path $UninstKey -Name "UninstallString" -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$InstallDir\uninstall.ps1`""

# Add to user PATH if not already present
$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath -notlike "*$InstallDir*") {
    $NewPath = if ([string]::IsNullOrWhiteSpace($UserPath)) { $InstallDir } else { "$UserPath;$InstallDir" }
    [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
}

Write-Host "VelvetAmp installed successfully!" -ForegroundColor Green
if (-not $NoLaunch) {
    Start-Process $ExePath
}
