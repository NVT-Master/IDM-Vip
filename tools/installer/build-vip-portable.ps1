# Builds the IDM VIP portable Windows release zip (no Inno Setup).
# Mirrors upstream tools/installer/build.ps1 cargo build and extension pack,
# stages files, and writes target/dist/IDM-VIP-<version>-portable.zip.
param([switch]$NoBuild)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$dist = Join-Path $root "target\dist"
$bin = Join-Path $root "target\release"

$cargo = Get-Content (Join-Path $root "Cargo.toml") -Raw
$version = [regex]::Match($cargo, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if (-not $version) { throw "no version in Cargo.toml" }

if (-not $NoBuild) {
  # Mirror build.ps1: keep build-machine paths out of programs. Encoded flags, as paths may hold spaces.
  # They replace .cargo/config.toml's, so repeat its +crt-static (built into the programs; no VCRUNTIME140.dll).
  $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
  $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$cargoHome=cargo" + [char]0x1f + "--remap-path-prefix=$root=mdm" + [char]0x1f + "-Ctarget-feature=+crt-static"
  try {
    & cargo build --release -p mdm-app -p mdm-nmhost -p mdm-cli -p mdm-mcp
    if ($LASTEXITCODE) { throw "cargo build failed" }
  } finally {
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
  }
}

& (Join-Path $root "tools\extension\pack.ps1") | Out-Null
if ($LASTEXITCODE) { throw "extension pack failed" }

New-Item -ItemType Directory -Force $dist | Out-Null
$name = "IDM-VIP-$version-portable"
$stage = Join-Path $dist "stage\$name"
if (Test-Path $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null

foreach ($exe in "misterdownloadmanager.exe", "misterdownloadmanager-nmhost.exe", "misterdownloadmanager-cli.exe", "misterdownloadmanager-mcp.exe") {
  $src = Join-Path $bin $exe
  if (-not (Test-Path $src)) { throw "missing build output: $src" }
  Copy-Item $src $stage
}

New-Item -ItemType Directory -Force (Join-Path $stage "extension") | Out-Null
Copy-Item (Join-Path $root "target\extension\chromium") (Join-Path $stage "extension\chromium") -Recurse
Copy-Item (Join-Path $root "target\extension\mdm-firefox.xpi") (Join-Path $stage "extension")

Copy-Item (Join-Path $root "LICENSE") (Join-Path $stage "LICENSE.txt")
Copy-Item (Join-Path $root "ATTRIBUTION.md") (Join-Path $stage "ATTRIBUTION.txt")

New-Item -ItemType Directory -Force (Join-Path $stage "data") | Out-Null
Set-Content -Encoding utf8 (Join-Path $stage "data\README.txt") @"
This folder makes IDM VIP portable: the download list and settings are kept
here instead of in your profile, and nothing is written to the registry. Delete
the folder to use the profile instead. Browser integration needs the installer.
"@

$zip = Join-Path $dist "$name.zip"
if (Test-Path $zip) { Remove-Item -LiteralPath $zip -Force }

Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
# Freshly copied programs can be held for a moment by an antivirus scan: retry.
foreach ($try in 1..10) {
  try {
    # Entries under the folder's name, with "/" as zip requires (Windows PowerShell's
    # CreateFromDirectory writes "\", which other systems' tools take as part of the name).
    $base = Split-Path -Parent $stage
    $archive = [System.IO.Compression.ZipFile]::Open($zip, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
      foreach ($f in Get-ChildItem -LiteralPath $stage -Recurse -File | Sort-Object FullName) {
        $entry = $f.FullName.Substring($base.Length).TrimStart('\', '/').Replace('\', '/')
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $f.FullName,
          $entry, [System.IO.Compression.CompressionLevel]::Optimal)
      }
    } finally { $archive.Dispose() }
    break
  } catch {
    if (Test-Path $zip) { Remove-Item -LiteralPath $zip -Force }
    if ($try -eq 10) { throw }
    Start-Sleep -Seconds 2
  }
}

Remove-Item -LiteralPath (Join-Path $dist "stage") -Recurse -Force
"{0}  {1:N1} MB" -f (Split-Path -Leaf $zip), ((Get-Item $zip).Length / 1MB)
