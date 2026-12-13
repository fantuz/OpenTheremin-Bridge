# Build the optional Windows MIDI Services host without installing an SDK runtime.
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateNotNullOrEmpty()]
    [string] $OutputDir,
    [switch] $WithPreviewRuntime
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$source = Join-Path $root 'native\windows-midi.cpp'
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir)
$runtime = @('Windows.Devices.Midi2.dll', 'Windows.Devices.Midi2.pri')

if ($WithPreviewRuntime) {
    if ($env:CI -or $env:GITHUB_ACTIONS) {
        throw 'Preview runtime staging is for local testing only. Omit -WithPreviewRuntime in CI.'
    }
    $os = Get-CimInstance Win32_OperatingSystem
    if ($os.ProductType -ne 1 -or [int]$os.BuildNumber -lt 26200 -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
        throw 'The local preview runtime requires Windows 11 25H2 (build 26200) or newer in an x64 shell.'
    }
} else {
    foreach ($file in $runtime) {
        if (Test-Path -LiteralPath (Join-Path $output $file)) {
            throw "Found $file in the output directory. Use a separate directory for a system-runtime build."
        }
    }
}

# Resolve matching C++/WinRT headers, generator and libraries even outside a developer shell.
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path -LiteralPath $vswhere)) { throw 'Install Visual Studio Build Tools with x64 C++ support.' }
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'Install Visual Studio 2022 or newer with the x64 C++ build tools.' }
$version = (Get-Content -LiteralPath "$vs\VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt" -Raw).Trim()
$vc = "$vs\VC\Tools\MSVC\$version"
$tools = "$vc\bin\Hostx64\x64"
$kits = Get-ItemPropertyValue 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots' KitsRoot10
$sdk = Get-ChildItem -LiteralPath "$kits\bin" -Directory |
    Where-Object { ($_.Name -as [version]) -ge [version]'10.0.26100.0' -and (Test-Path -LiteralPath "$($_.FullName)\x64\cppwinrt.exe") } |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1 -ExpandProperty Name
if (-not $sdk) { throw 'Install Windows SDK 10.0.26100.0 or newer with C++/WinRT.' }
$headers = "$kits\Include\$sdk"
$libs = "$kits\Lib\$sdk"

# Pin the official GitHub release. Only the verified archive is reusable across builds.
$cache = Join-Path $root 'target\windows-midi-sdk'
$package = 'Windows.Devices.Midi2.0.99.107-preview.15.nupkg'
$sha256 = '267a321f3d07ab4c6702684c674cf001f4198a91cc73d5d061dd03f160ff5c3f'
$url = "https://github.com/microsoft/MIDI/releases/download/inbox-preview-15/$package"
$archive = Join-Path $cache $package
$work = Join-Path $cache ([guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($work)
try {
    $candidate = $archive
    if (-not (Test-Path -LiteralPath $archive)) {
        $ProgressPreference = 'SilentlyContinue'
        $candidate = Join-Path $work $package
        Invoke-WebRequest -Uri $url -OutFile $candidate -UseBasicParsing
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $stream = [IO.File]::OpenRead($candidate)
    try {
        if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $sha256) {
            throw "SHA-256 mismatch for $candidate. Check the package before retrying."
        }
        $stream.Position = 0
        $zip = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Read)
        try {
            $metadata = 'Windows.Devices.Midi2.winmd'
            [IO.Compression.ZipFileExtensions]::ExtractToFile($zip.GetEntry("ref/native/$metadata"), "$work\$metadata")
            if ($WithPreviewRuntime) {
                foreach ($file in $runtime) {
                    [IO.Compression.ZipFileExtensions]::ExtractToFile($zip.GetEntry("runtimes/win-x64/native/$file"), "$work\$file")
                }
            }
        } finally { $zip.Dispose() }
    } finally { $stream.Dispose() }
    if ($candidate -ne $archive) { Move-Item -LiteralPath $candidate -Destination $archive }

    & "$kits\bin\$sdk\x64\cppwinrt.exe" -input "$work\$metadata" -reference sdk -output "$work\include"
    if ($LASTEXITCODE -ne 0) { throw "cppwinrt failed with exit code $LASTEXITCODE." }

    $binary = 'opentheremin-midi-host.exe'
    & "$tools\cl.exe" /nologo /std:c++20 /EHsc /MT /O2 /bigobj /utf-8 /Zc:__cplusplus `
        "/I$work\include" "/I$vc\include" "/I$headers\cppwinrt" "/I$headers\shared" `
        "/I$headers\ucrt" "/I$headers\um" "/I$headers\winrt" `
        "/Fo$work\host.obj" "/Fe$work\$binary" $source /link `
        "/LIBPATH:$vc\lib\x64" "/LIBPATH:$libs\um\x64" "/LIBPATH:$libs\ucrt\x64" `
        windowsapp.lib winmm.lib runtimeobject.lib advapi32.lib
    if ($LASTEXITCODE -ne 0) { throw "MSVC failed with exit code $LASTEXITCODE." }
    & "$PSScriptRoot\verify-windows-static-crt.ps1" -Binary "$work\$binary" -Dumpbin "$tools\dumpbin.exe"

    [void][IO.Directory]::CreateDirectory($output)
    if ($WithPreviewRuntime) {
        Write-Warning 'Local testing only. Do not redistribute the preview DLL or PRI.'
        foreach ($file in $runtime) { Copy-Item -LiteralPath "$work\$file" -Destination $output }
    }
    Copy-Item -LiteralPath "$work\$binary" -Destination $output
    Write-Host "Built $output\$binary"
} finally {
    if ((Split-Path -Parent (Resolve-Path -LiteralPath $work).Path) -eq $cache) {
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}
