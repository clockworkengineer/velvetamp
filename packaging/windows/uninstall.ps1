param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "VelvetAmp")
)

$ErrorActionPreference = "SilentlyContinue"
Write-Host "Uninstalling VelvetAmp from $InstallDir..." -ForegroundColor Yellow

Stop-Process -Name "velvetamp" -Force -ErrorAction SilentlyContinue

Remove-Item -Force (Join-Path ([Environment]::GetFolderPath("Desktop")) "VelvetAmp.lnk")
Remove-Item -Recurse -Force (Join-Path ([Environment]::GetFolderPath("Programs")) "VelvetAmp")

Remove-Item -Recurse -Force "HKCU:\Software\Classes\VelvetAmp.Audio"
foreach ($ext in @(".mp3", ".mp2", ".mp1", ".mpeg", ".flac", ".wav", ".ogg", ".m4a", ".aac", ".m3u", ".m3u8")) {
    Remove-ItemProperty -Path "HKCU:\Software\Classes\$ext\OpenWithProgids" -Name "VelvetAmp.Audio"
}
Remove-Item -Recurse -Force "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VelvetAmp"

# Remove from user PATH
$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($UserPath) {
    $Filtered = ($UserPath -split ';' | Where-Object { $_ -and ($_ -ne $InstallDir) }) -join ';'
    [Environment]::SetEnvironmentVariable("Path", $Filtered, "User")
}

Remove-Item -Recurse -Force $InstallDir
Write-Host "VelvetAmp uninstalled." -ForegroundColor Green
