# Produce a separate, allow-listed Windows preview ZIP from the CI binaries.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$BinaryDir,
    [Parameter(Mandatory)][string]$OutputDir,
    [Parameter(Mandatory)][string]$Commit
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$bin = (Resolve-Path -LiteralPath $BinaryDir).Path
$outDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir)
if ($Commit -notmatch '^[0-9a-f]{40}$') { throw 'Expected a complete source commit' }
if (Test-Path -LiteralPath $outDir) { throw 'Use a fresh output directory' }
if (Test-Path -LiteralPath "$bin\Windows.Devices.Midi2.dll") { throw 'Unexpected preview DLL' }
if (Test-Path -LiteralPath "$bin\Windows.Devices.Midi2.pri") { throw 'Unexpected preview PRI' }

$versionLine = & "$bin\opentheremin-bridge.exe" --version
if ($LASTEXITCODE -or $versionLine -notmatch '^opentheremin-bridge (\d+\.\d+\.\d+-rc\.\d+)$') {
    throw 'Expected a Windows MIDI release candidate'
}
$version = $Matches[1]
$guiVersion = & "$bin\opentheremin-bridge-gui.exe" --version | Out-String
if ($LASTEXITCODE -or $guiVersion.Trim() -ne "opentheremin-bridge-gui $version") {
    throw 'GUI and CLI versions differ'
}
$name = "opentheremin-bridge-windows-midi-$version-x64"
$stage = Join-Path $outDir "stage\$name"
[void][IO.Directory]::CreateDirectory($stage)

foreach ($file in 'opentheremin-bridge.exe','opentheremin-bridge-gui.exe','opentheremin-midi-host.exe') {
    $expected = ((Get-Content -LiteralPath "$bin\$file.sha256" -Raw) -split '\s+')[0]
    if ($expected -ne (Get-FileHash -LiteralPath "$bin\$file").Hash) { throw "Checksum mismatch for $file" }
    Copy-Item -LiteralPath "$bin\$file" -Destination $stage
}
Copy-Item -LiteralPath "$root\LICENSE","$PSScriptRoot\START-HERE.txt" -Destination $stage
& "$PSScriptRoot\build.ps1" -OutputDir $stage
@("OpenTheremin Bridge $version", "Source commit $Commit", "Target x86_64-pc-windows-msvc",
  "Features gui, windows-midi-services", "https://github.com/fantuz/OpenTheremin-Bridge/commit/$Commit") |
    Set-Content -LiteralPath "$stage\BUILD-INFO.txt" -Encoding ascii
$entries = @('opentheremin-bridge.exe','opentheremin-bridge-gui.exe','opentheremin-midi-host.exe',
             'Get-MIDI-Preview.exe','Get-MIDI-Preview.cs','LICENSE','START-HERE.txt','BUILD-INFO.txt')
if (Compare-Object $entries (Get-ChildItem -Force -LiteralPath $stage -Name)) { throw 'Unexpected preview contents' }
$manifest = foreach ($file in ($entries | Sort-Object)) {
    $digest = (Get-FileHash -LiteralPath "$stage\$file").Hash.ToLowerInvariant()
    "$digest  $file"
}
$manifest | Set-Content -LiteralPath "$stage\SHA256SUMS" -Encoding ascii
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = Join-Path $outDir "$name.zip"
[IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip, [IO.Compression.CompressionLevel]::Optimal, $true)
$check = Join-Path $outDir 'Extracted preview'
Expand-Archive -LiteralPath $zip -DestinationPath $check
foreach ($line in (Get-Content -LiteralPath "$check\$name\SHA256SUMS")) {
    $expected, $file = $line -split '  '
    if ((Get-FileHash -LiteralPath "$check\$name\$file").Hash -ne $expected) { throw "Extracted file mismatch for $file" }
}
$hash = (Get-FileHash -LiteralPath $zip).Hash.ToLowerInvariant()
"$hash  $name.zip" | Set-Content -LiteralPath "$outDir\SHA256SUMS" -Encoding ascii
Write-Host "Verified $name.zip $hash"
