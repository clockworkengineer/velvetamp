param(
    [string]$Version = "0.3.0"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..\..")
$DistDir = Join-Path $RepoRoot "dist"
$ResDir = Join-Path $PSScriptRoot "res\mipmap-xxxhdpi"

New-Item -ItemType Directory -Force -Path $DistDir, $ResDir | Out-Null
Copy-Item -Force (Join-Path $RepoRoot "assets\velvetamp.png") (Join-Path $ResDir "ic_launcher.png")

if (-not (Get-Command cargo-apk -ErrorAction SilentlyContinue)) {
    Write-Error "cargo-apk is not installed. Install with: cargo install cargo-apk (and set ANDROID_HOME + ANDROID_NDK_ROOT)."
    exit 1
}

Push-Location $RepoRoot
rustup target add aarch64-linux-android x86_64-linux-android
$Keystore = Join-Path $PSScriptRoot "velvetamp-release.keystore"
if (-not (Test-Path $Keystore)) {
    Write-Host "[Android] Generating release signing keystore..." -ForegroundColor Cyan
    & keytool -genkeypair -v `
        -keystore $Keystore `
        -alias velvetamp `
        -keyalg RSA -keysize 2048 -validity 10000 `
        -storepass velvetamp-release-store `
        -keypass velvetamp-release-store `
        -dname "CN=VelvetAmp, OU=Release, O=VelvetAmp, L=Internet, S=NA, C=US"
}

Write-Host "[Android] Building VelvetAmp release APK via cargo-apk..." -ForegroundColor Cyan
cargo apk build --release -p velvetamp --lib
if ($LASTEXITCODE -ne 0) { Pop-Location; exit $LASTEXITCODE }

$ApkSrc = Get-ChildItem -Path (Join-Path $RepoRoot "target\release\apk") -Filter "*.apk" -Recurse | Select-Object -First 1
if (-not $ApkSrc) {
    Pop-Location
    throw "Built APK not found under target\release\apk"
}

$ApkOut = Join-Path $DistDir "VelvetAmp-$Version-android-arm64.apk"
Copy-Item -Force $ApkSrc.FullName $ApkOut
Pop-Location
Write-Host "[Android] Created APK: $ApkOut" -ForegroundColor Green
