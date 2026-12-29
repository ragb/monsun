# Build the release files: the installer and SHA256SUMS.
#
#   cargo build --release
#   powershell -File installer\package.ps1
#
# -Version defaults to Cargo.toml's, -Exe to the release build in Cargo's target folder,
# and -Makensis to makensis.exe on the PATH or in its usual install folder.
# The files go to -OutDir (default dist\).
param(
    [string]$Version,
    [string]$Exe,
    [string]$OutDir = 'dist',
    [string]$Makensis
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot

if (-not $Version -or -not $Exe) {
    $metadata = cargo metadata --no-deps --format-version 1 --manifest-path (Join-Path $repo 'Cargo.toml') | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed ($LASTEXITCODE)." }
    # The repository is a workspace: the app is the package named monsun.
    if (-not $Version) { $Version = ($metadata.packages | Where-Object name -eq 'monsun').version }
    if (-not $Exe) { $Exe = Join-Path $metadata.target_directory 'release\monsun.exe' }
}
if (-not (Test-Path $Exe)) { throw "No program at $Exe; run cargo build --release first." }
$Exe = (Resolve-Path $Exe).Path

if (-not $Makensis) {
    $found = Get-Command makensis.exe -ErrorAction SilentlyContinue
    $Makensis = if ($found) { $found.Source } else { "${env:ProgramFiles(x86)}\NSIS\makensis.exe" }
}
if (-not (Test-Path $Makensis)) { throw "makensis.exe not found; install NSIS or pass -Makensis." }

# Windows version resources want four numbers: 0.2.0-rc1 gives 0.2.0.0.
if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)') { throw "Version '$Version' does not start with X.Y.Z." }
$viVersion = "$($Matches[1]).$($Matches[2]).$($Matches[3]).0"

New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$setup = Join-Path $OutDir "monsun-$Version-setup.exe"

# Installer.
& $Makensis /V2 "/DVERSION=$Version" "/DVIVERSION=$viVersion" "/DEXE=$Exe" "/DOUTFILE=$setup" (Join-Path $PSScriptRoot 'monsun.nsi')
if ($LASTEXITCODE -ne 0) { throw "makensis failed ($LASTEXITCODE)." }

# Checksums, in the format sha256sum -c reads.
$sums = foreach ($file in @($setup)) {
    '{0}  {1}' -f (Get-FileHash -Algorithm SHA256 $file).Hash.ToLower(), (Split-Path -Leaf $file)
}
[IO.File]::WriteAllText((Join-Path $OutDir 'SHA256SUMS'), (($sums -join "`n") + "`n"))

Get-ChildItem $setup, (Join-Path $OutDir 'SHA256SUMS') | ForEach-Object { '{0}  {1:N0} bytes' -f $_.Name, $_.Length }
