[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string] $Binary,

    [string] $Dumpbin
)

$ErrorActionPreference = 'Stop'

$resolvedBinary = (Resolve-Path -LiteralPath $Binary).Path

if (-not $Dumpbin) {
    $dumpbinCommand = Get-Command dumpbin.exe -ErrorAction SilentlyContinue
    if ($dumpbinCommand) {
        $Dumpbin = $dumpbinCommand.Source
    }
}

if (-not $Dumpbin) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $vswhere) {
        $Dumpbin = @(
            & $vswhere `
                -latest `
                -products '*' `
                -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
                -find 'VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe' `
                2>$null
        ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
    }
}

if (-not $Dumpbin) {
    throw 'dumpbin.exe was not found. Install the Visual C++ x64 build tools or pass -Dumpbin explicitly.'
}

$resolvedDumpbin = (Resolve-Path -LiteralPath $Dumpbin).Path
$dumpOutput = @(& $resolvedDumpbin /NOLOGO /DEPENDENTS $resolvedBinary 2>&1)
$dumpExitCode = $LASTEXITCODE

if ($dumpExitCode -ne 0) {
    throw "dumpbin.exe failed with exit code $dumpExitCode.`n$($dumpOutput -join "`n")"
}

$dependencies = @(
    foreach ($line in $dumpOutput) {
        if ($line -match '^\s*([A-Za-z0-9._+-]+\.dll)\s*$') {
            $Matches[1].ToUpperInvariant()
        }
    }
) | Sort-Object -Unique

if ($dependencies.Count -eq 0) {
    throw 'No PE dependencies were parsed from dumpbin output; refusing a false pass.'
}

$forbidden = @(
    $dependencies | Where-Object {
        $_ -match '^(?:VCRUNTIME|MSVCP|CONCRT|MFC|ATL)[A-Z0-9_]*\.DLL$'
    }
)

Write-Host "PE dependencies for $resolvedBinary"
$dependencies | ForEach-Object { Write-Host "  $_" }

if ($forbidden.Count -gt 0) {
    throw "The Windows release imports Visual C++ Redistributable DLLs: $($forbidden -join ', '). Build x86_64-pc-windows-msvc with crt-static enabled."
}

Write-Host 'Static CRT verification passed: no VCRUNTIME, MSVCP, CONCRT, MFC or ATL imports.'
