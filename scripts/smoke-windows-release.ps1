[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string] $Binary,

    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string] $ChecksumFile
)

$ErrorActionPreference = 'Stop'

$resolvedBinary = (Resolve-Path -LiteralPath $Binary).Path
$checksumPath = [System.IO.Path]::GetFullPath($ChecksumFile)
$tempRoot = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath())
$tempPrefix = $tempRoot.TrimEnd([System.IO.Path]::DirectorySeparatorChar) +
    [System.IO.Path]::DirectorySeparatorChar
$scratch = Join-Path $tempRoot (
    'OpenTheremin Bridge static CRT smoke ' + [guid]::NewGuid().ToString('N')
)
$candidate = Join-Path $scratch 'opentheremin-bridge.exe'
$savedPath = $env:PATH
$scratchCreated = $false
$locationPushed = $false

try {
    New-Item -ItemType Directory -Path $scratch -ErrorAction Stop | Out-Null
    $scratchCreated = $true
    Copy-Item -LiteralPath $resolvedBinary -Destination $candidate -ErrorAction Stop

    $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
    Push-Location -LiteralPath $scratch
    $locationPushed = $true
    try {
        $versionOutput = @(& $candidate --version 2>&1)
        if ($LASTEXITCODE -ne 0) {
            throw "--version failed.`n$($versionOutput -join "`n")"
        }

        $helpOutput = @(& $candidate --help 2>&1)
        if ($LASTEXITCODE -ne 0) {
            throw "--help failed.`n$($helpOutput -join "`n")"
        }

        $listOutput = @(& $candidate list 2>&1)
        if ($LASTEXITCODE -ne 0) {
            throw "list failed.`n$($listOutput -join "`n")"
        }

        Write-Host ($versionOutput -join "`n")
        Write-Host ($listOutput -join "`n")
    }
    finally {
        if ($locationPushed) {
            Pop-Location
            $locationPushed = $false
        }
    }
}
finally {
    if ($locationPushed) {
        Pop-Location
    }
    $env:PATH = $savedPath

    if ($scratchCreated -and (Test-Path -LiteralPath $scratch)) {
        $resolvedScratch = (Resolve-Path -LiteralPath $scratch).Path
        if (-not $resolvedScratch.StartsWith(
            $tempPrefix,
            [System.StringComparison]::OrdinalIgnoreCase
        )) {
            throw "Refusing to clean a smoke-test path outside the temporary directory: $resolvedScratch"
        }

        Remove-Item -LiteralPath $resolvedScratch -Recurse -Force
    }
}

$hash = (Get-FileHash -LiteralPath $resolvedBinary -Algorithm SHA256).Hash
$checksumDirectory = Split-Path -Parent $checksumPath
if ($checksumDirectory -and -not (Test-Path -LiteralPath $checksumDirectory)) {
    New-Item -ItemType Directory -Path $checksumDirectory -Force | Out-Null
}

[System.IO.File]::WriteAllText(
    $checksumPath,
    "$hash *$([System.IO.Path]::GetFileName($resolvedBinary))`n",
    [System.Text.UTF8Encoding]::new($false)
)

Write-Host "Portable CLI smoke passed; SHA-256 $hash"
