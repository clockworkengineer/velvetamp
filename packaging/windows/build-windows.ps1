param(
    [string]$Version = "0.3.0",
    [switch]$SkipCargoBuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..\..")
$DistDir = Join-Path $RepoRoot "dist"
$StageDir = Join-Path $DistDir "stage-windows"

New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

if (-not $SkipCargoBuild) {
    Write-Host "[Windows] Building VelvetAmp release binary..." -ForegroundColor Cyan
    Push-Location $RepoRoot
    cargo build --release --bin velvetamp
    if ($LASTEXITCODE -ne 0) { Pop-Location; exit $LASTEXITCODE }
    Pop-Location
}

$ExePath = Join-Path $RepoRoot "target\release\velvetamp.exe"
if (-not (Test-Path $ExePath)) {
    throw "Release binary not found at $ExePath"
}

Copy-Item $ExePath (Join-Path $StageDir "velvetamp.exe")
Copy-Item (Join-Path $RepoRoot "assets\velvetamp.ico") (Join-Path $StageDir "velvetamp.ico")
Copy-Item (Join-Path $RepoRoot "README.md") (Join-Path $StageDir "README.md")
Copy-Item (Join-Path $PSScriptRoot "install.ps1") (Join-Path $StageDir "install.ps1")
Copy-Item (Join-Path $PSScriptRoot "uninstall.ps1") (Join-Path $StageDir "uninstall.ps1")

# 1. Portable ZIP bundle
$ZipOut = Join-Path $DistDir "VelvetAmp-$Version-windows-x86_64-portable.zip"
if (Test-Path $ZipOut) { Remove-Item -Force $ZipOut }
Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipOut
Write-Host "[Windows] Created portable archive: $ZipOut" -ForegroundColor Green

# 2. Standalone self-extracting .exe installer using built-in Windows .NET csc.exe
$SetupExe = Join-Path $DistDir "VelvetAmp-$Version-windows-x86_64-setup.exe"
$CscPath = Join-Path $env:WINDIR "Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if (Test-Path $CscPath) {
    Write-Host "[Windows] Building standalone setup.exe..." -ForegroundColor Cyan
    $StubCs = Join-Path $StageDir "SetupStub.cs"
    $StubCode = @'
using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Windows.Forms;

static class SetupStub {
    [STAThread]
    static int Main() {
        var res = MessageBox.Show(
            "Install VelvetAmp to your user AppData folder?\n\n" +
            "This will create Start Menu and Desktop shortcuts and register audio file associations (MP3, FLAC, WAV, OGG, M4A, AAC, M3U).",
            "VelvetAmp Setup",
            MessageBoxButtons.YesNo,
            MessageBoxIcon.Question
        );
        if (res != DialogResult.Yes) return 0;

        string tempDir = Path.Combine(Path.GetTempPath(), "VelvetAmpSetup_" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(tempDir);
        try {
            string zipPath = Path.Combine(tempDir, "payload.zip");
            using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("payload.zip"))
            using (var fs = File.Create(zipPath)) {
                stream.CopyTo(fs);
            }
            ZipFile.ExtractToDirectory(zipPath, tempDir);
            File.Delete(zipPath);

            var psi = new ProcessStartInfo {
                FileName = "powershell.exe",
                Arguments = "-NoProfile -ExecutionPolicy Bypass -File \"" + Path.Combine(tempDir, "install.ps1") + "\"",
                WorkingDirectory = tempDir,
                UseShellExecute = false,
                CreateNoWindow = true
            };
            using (var p = Process.Start(psi)) {
                p.WaitForExit();
                if (p.ExitCode != 0) {
                    MessageBox.Show("Installation failed (exit code " + p.ExitCode + ").", "VelvetAmp Setup", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    return p.ExitCode;
                }
            }
            MessageBox.Show("VelvetAmp has been installed!", "VelvetAmp Setup", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return 0;
        } catch (Exception ex) {
            MessageBox.Show("Installation error: " + ex.Message, "VelvetAmp Setup", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        } finally {
            try { Directory.Delete(tempDir, true); } catch { }
        }
    }
}
'@
    Set-Content -Path $StubCs -Value $StubCode -Encoding UTF8
    $IconFile = Join-Path $RepoRoot "assets\velvetamp.ico"
    & $CscPath /nologo /target:winexe /optimize+ "/win32icon:$IconFile" `
        /r:System.Windows.Forms.dll /r:System.IO.Compression.FileSystem.dll `
        "/resource:$ZipOut,payload.zip" "/out:$SetupExe" $StubCs
    if ($LASTEXITCODE -eq 0 -and (Test-Path $SetupExe)) {
        Write-Host "[Windows] Created standalone setup installer: $SetupExe" -ForegroundColor Green
    } else {
        Write-Warning "Failed to compile standalone setup.exe (exit code $LASTEXITCODE)"
    }
}

# 3. Inno Setup installer (if iscc is installed, e.g. in GitHub Actions or local Inno Setup)
$IsccPath = $null
$IsccCmd = Get-Command iscc -ErrorAction SilentlyContinue
if ($IsccCmd) {
    $IsccPath = $IsccCmd.Source
} elseif (Test-Path "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") {
    $IsccPath = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
}
if ($IsccPath) {
    Write-Host "[Windows] Building Inno Setup installer..." -ForegroundColor Cyan
    & $IsccPath (Join-Path $PSScriptRoot "velvetamp.iss")
}

Remove-Item -Recurse -Force $StageDir
