# SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
# SPDX-License-Identifier: AGPL-3.0-only
#
# Makes the package for the Microsoft Store from a built Windows client.
# It is not signed: the Store signs it. The three identity values are in
# Partner Center, "Product identity".
Param(
  [string]$Source = "",
  [string]$Name = "FEDI3Project.Fedi3",
  [string]$Publisher = "CN=Fedi3 Test",
  [string]$PublisherDisplayName = "FEDI3 Project",
  [string]$DisplayName = "Fedi3"
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$distDir = Join-Path $repoRoot "dist"
$packaging = Join-Path $repoRoot "packaging/windows"
if ($Source -eq "") { $Source = Join-Path $repoRoot "app/build/windows/x64/runner/Release" }
foreach ($file in "fedi3.exe", "fedi3_core.dll", "vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll") {
  if (!(Test-Path (Join-Path $Source $file))) { throw "$file not found in $Source" }
}

$pubspec = Get-Content (Join-Path $repoRoot "app/pubspec.yaml") -Raw
if ($pubspec -notmatch "(?m)^version:\s*(\d+\.\d+\.\d+)") { throw "No version in pubspec.yaml" }
# The Store keeps the fourth number for itself.
$version = "$($Matches[1]).0"

$kits = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
$sdk = Get-ChildItem $kits -Directory -Filter "10.*" |
  Where-Object { Test-Path (Join-Path $_.FullName "x64\makeappx.exe") } |
  Sort-Object { [version]$_.Name } | Select-Object -Last 1
if (!$sdk) { throw "Windows SDK not found" }
$makeappx = Join-Path $sdk.FullName "x64\makeappx.exe"
$makepri = Join-Path $sdk.FullName "x64\makepri.exe"

$stage = Join-Path ([IO.Path]::GetTempPath()) "fedi3-msix-$PID"
New-Item -ItemType Directory $stage | Out-Null
try {
  Copy-Item (Join-Path $Source "*") $stage -Recurse -Exclude "*.lib", "*.exp", "*.pdb"
  Copy-Item (Join-Path $packaging "Assets") $stage -Recurse

  $manifest = Get-Content (Join-Path $packaging "AppxManifest.xml") -Raw
  $values = @{
    "@NAME@" = $Name; "@PUBLISHER@" = $Publisher; "@VERSION@" = $version
    "@PUBLISHERDISPLAYNAME@" = $PublisherDisplayName; "@DISPLAYNAME@" = $DisplayName
  }
  foreach ($key in $values.Keys) {
    $manifest = $manifest.Replace($key, [Security.SecurityElement]::Escape($values[$key]))
  }
  [IO.File]::WriteAllText((Join-Path $stage "AppxManifest.xml"), $manifest)

  # Icons for the different screen scales.
  $config = "$stage.priconfig.xml"
  & $makepri createconfig /cf $config /dq en-US /pv 10.0.0 /o | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "makepri createconfig failed" }
  # One resources.pri for everything, not a package for each language or scale.
  $xml = [xml](Get-Content $config -Raw)
  $split = $xml.SelectSingleNode("/resources/packaging")
  if ($split) { [void]$split.ParentNode.RemoveChild($split); $xml.Save($config) }
  & $makepri new /pr $stage /cf $config /mn (Join-Path $stage "AppxManifest.xml") /of (Join-Path $stage "resources.pri") /o | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "makepri new failed" }

  New-Item -ItemType Directory $distDir -Force | Out-Null
  $package = Join-Path $distDir "Fedi3-windows-store-x64.msix"
  & $makeappx pack /d $stage /p $package /o | Select-Object -Last 3
  if ($LASTEXITCODE -ne 0) { throw "makeappx failed" }
  Write-Host "Store package $version ready: $package"
} finally {
  Remove-Item $stage -Recurse -Force
  Remove-Item "$stage.priconfig.xml" -Force -ErrorAction SilentlyContinue
}
