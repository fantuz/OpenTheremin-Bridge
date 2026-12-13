# Build only the optional downloader. Never fetch or redistribute preview binaries here.
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateNotNullOrEmpty()]
    [string] $OutputDir
)

$ErrorActionPreference = 'Stop'
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir)
$framework = Join-Path $env:windir 'Microsoft.NET\Framework64\v4.0.30319'
$compiler = Join-Path $framework 'csc.exe'
if (-not (Test-Path -LiteralPath $compiler -PathType Leaf)) {
    throw 'The .NET Framework x64 C# compiler is required to build the preview helper.'
}

$source = Join-Path $PSScriptRoot 'Get-MIDI-Preview.cs'
$binary = Join-Path $output 'Get-MIDI-Preview.exe'
[void][IO.Directory]::CreateDirectory($output)
& $compiler /nologo /platform:x64 /optimize+ /warnaserror+ `
    "/r:$framework\System.IO.Compression.dll" "/r:$framework\System.Management.dll" `
    "/r:$framework\System.Net.Http.dll" "/out:$binary" $source
if ($LASTEXITCODE -ne 0) { throw "C# compiler exited with $LASTEXITCODE." }

Copy-Item -LiteralPath $source -Destination $output
$help = & $binary --help
if ($LASTEXITCODE -ne 0 -or -not ($help -match 'Get-MIDI-Preview.exe .*--check')) {
    throw 'The preview helper failed its offline startup check.'
}
Write-Host "Built $binary"
