Param(
  [string]$Version = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$appDir = Join-Path $repoRoot "app"
$distDir = Join-Path $repoRoot "dist"

if ($Version -ne "") {
  $pubspec = Join-Path $appDir "pubspec.yaml"
  $content = Get-Content $pubspec -Raw
  $content = $content -replace "version:\s*[0-9A-Za-z\.\+\-]+", "version: $Version"
  Set-Content $pubspec $content -Encoding UTF8
}

Push-Location $appDir
flutter clean
if ($LASTEXITCODE -ne 0) { throw "flutter clean failed" }
flutter pub get
if ($LASTEXITCODE -ne 0) { throw "flutter pub get failed" }
flutter build windows --release
if ($LASTEXITCODE -ne 0) { throw "Windows build failed" }
Pop-Location

if (!(Test-Path $distDir)) { New-Item -ItemType Directory -Path $distDir | Out-Null }

$coreDll = Join-Path $repoRoot "target\\release\\fedi3_core.dll"
$releaseDir = Join-Path $appDir "build\\windows\\x64\\runner\\Release"
$coreDest = Join-Path $releaseDir "fedi3_core.dll"
if (!(Test-Path $coreDll)) { throw "fedi3_core.dll not found at $coreDll" }
if (!(Test-Path $releaseDir)) { throw "Release dir not found at $releaseDir" }
if (!(Test-Path (Join-Path $releaseDir "cnativeapi.dll"))) {
    throw "Missing desktop native asset cnativeapi.dll in $releaseDir"
}
Copy-Item $coreDll $coreDest -Force

# A Windows without the Visual C++ runtime cannot start fedi3.exe: carry it.
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vsPath = & $vswhere -latest -products * -property installationPath
$crt = Get-ChildItem (Join-Path $vsPath "VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT") -Directory |
  Sort-Object FullName | Select-Object -Last 1
if (!$crt) { throw "Visual C++ runtime not found in $vsPath" }
foreach ($file in "msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll") {
  Copy-Item (Join-Path $crt.FullName $file) $releaseDir -Force
}
# A debug build that comes with the video library and that nothing loads: it
# needs a runtime that only developers have.
$debugZlib = Join-Path $releaseDir "zlib.dll"
if (Test-Path $debugZlib) { Remove-Item $debugZlib }

$exePath = Join-Path $releaseDir "Fedi3.exe"
if (!(Test-Path $exePath)) { throw "Fedi3.exe not found at $exePath" }

Compress-Archive -Path (Join-Path $releaseDir "*") -DestinationPath (Join-Path $distDir "Fedi3-windows-x64.zip") -Force

$zipPath = Join-Path $distDir "Fedi3-windows-x64.zip"
function Write-Checksums($dir) {
  $lines = @()
  $package = Join-Path $dir "Fedi3-windows-x64.zip"
  $hash = (Get-FileHash -Algorithm SHA256 $package).Hash.ToLower()
  $lines += "$hash  Fedi3-windows-x64.zip"
  $lines = $lines | Sort-Object
  Set-Content -Path (Join-Path $dir "checksums.txt") -Value $lines -Encoding ASCII
}

Write-Checksums $distDir

Write-Host "Windows update ready in $distDir"
