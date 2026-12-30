param(
    [ValidateSet("windows", "android", "all")]
    [string]$Target = "windows",
    [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")

if ($Target -eq "windows" -or $Target -eq "all") {
    & (Join-Path $RepoRoot "packaging\windows\build-windows.ps1") -Version $Version
}

if ($Target -eq "android" -or $Target -eq "all") {
    & (Join-Path $RepoRoot "packaging\android\build-apk.ps1") -Version $Version
}

Write-Host "`nArtifacts in dist/:" -ForegroundColor Cyan
Get-ChildItem (Join-Path $RepoRoot "dist") -File | Format-Table Name, Length, LastWriteTime
