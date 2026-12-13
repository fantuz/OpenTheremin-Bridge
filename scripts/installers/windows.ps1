[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $BinaryDir,
    [Parameter(Mandatory)][string] $Version,
    [Parameter(Mandatory)][string] $OutputDir,
    [string] $Iscc,
    [switch] $SmokeTest
)

$ErrorActionPreference = 'Stop'
$projectDir = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$binaryPath = (Resolve-Path -LiteralPath $BinaryDir).Path
$runtime = 'Windows.Devices.Midi2.dll', 'Windows.Devices.Midi2.pri'
foreach ($name in $runtime) {
    if (Test-Path -LiteralPath (Join-Path $binaryPath $name)) {
        throw "Use a clean packaging directory without the Microsoft preview runtime ($name)."
    }
}
$dist = (New-Item -ItemType Directory -Force -Path $OutputDir).FullName
$setupBase = "opentheremin-bridge-v$Version-x86_64-pc-windows-msvc-setup"
$setup = Join-Path $dist "$setupBase.exe"

if (!$Iscc) {
    $tool = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($tool) {
        $Iscc = $tool.Source
    } else {
        $Iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
    }
}
if (!(Test-Path -LiteralPath $Iscc -PathType Leaf)) {
    throw 'Inno Setup compiler not found. Set -Iscc to the path to ISCC.exe.'
}

$compilerArgs = @('/Qp', "/O$dist", "/F$setupBase", "/DBridgeVersion=$Version",
    "/DBinaryDir=$binaryPath", "/DProjectDir=$projectDir", (Join-Path $PSScriptRoot 'windows.iss'))
& $Iscc @compilerArgs
if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $setup -PathType Leaf)) {
    throw "Inno Setup build failed with exit code $LASTEXITCODE."
}

$digest = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText("$setup.sha256", "$digest  $setupBase.exe" + [char]10, [Text.UTF8Encoding]::new($false))
if (!$SmokeTest) {
    Write-Output "Installer built: $setup"
    return
}

function Invoke-CheckedProcess {
    param([string] $File, [string[]] $Arguments, [int] $TimeoutMs, [string] $Expected, [switch] $PassThru)
    $start = [Diagnostics.ProcessStartInfo]::new($File)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.Environment['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
    foreach ($argument in $Arguments) {
        $start.ArgumentList.Add($argument)
    }
    $process = [Diagnostics.Process]::Start($start)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        if (!$process.WaitForExit($TimeoutMs)) {
            $process.Kill($true)
            $process.WaitForExit()
            throw "Timed out running $File."
        }
        $output = $stdout.GetAwaiter().GetResult()
        $errorText = $stderr.GetAwaiter().GetResult()
        if ($process.ExitCode -ne 0) {
            throw "$File exited with code $($process.ExitCode). $output $errorText"
        }
        if ($Expected -and $output.Trim() -cne $Expected) {
            throw "Unexpected output from ${File}: $output $errorText"
        }
        if ($PassThru) { return $output }
    } finally {
        $process.Dispose()
    }
}

$token = [guid]::NewGuid().ToString('N')
$installed = Join-Path ([IO.Path]::GetTempPath()) "OpenTheremin Bridge $token"
$group = "OpenTheremin Bridge test $token"
$startMenu = [Environment]::GetFolderPath([Environment+SpecialFolder]::Programs)
$shortcuts = @(
    (Join-Path $startMenu $group 'OpenTheremin Bridge - Phone Theremin.lnk')
    (Join-Path $startMenu $group 'OpenTheremin Bridge.lnk')
    (Join-Path $startMenu $group 'OpenTheremin Bridge - Optional MIDI Runtime.lnk')
)
$payload = @{
    'phone-theremin.html' = Join-Path $projectDir 'companion\phone-theremin.html'
    'LICENSE' = Join-Path $projectDir 'LICENSE'
    'Setup guide.md' = Join-Path $projectDir 'docs\releasing.md'
    'windows-midi-services.md' = Join-Path $projectDir 'docs\windows-midi-services.md'
}
foreach ($name in 'opentheremin-bridge.exe', 'opentheremin-bridge-gui.exe', 'opentheremin-midi-host.exe',
         'Get-MIDI-Preview.exe', 'Get-MIDI-Preview.cs') {
    $payload[$name] = Join-Path $binaryPath $name
}
$installLog = "$installed-install.log"
$uninstaller = Join-Path $installed 'unins000.exe'
$silent = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
$uninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{2E0A5FFD-19C2-4EB4-8DE1-106CD1E9A2F9}_is1'
foreach ($scope in 'CurrentUser', 'LocalMachine') {
    foreach ($view in 'Registry64', 'Registry32') {
        $baseKey = [Microsoft.Win32.RegistryKey]::OpenBaseKey($scope, $view)
        try {
            $existing = $baseKey.OpenSubKey($uninstallKey)
            if ($existing) {
                $existing.Dispose()
                throw 'Run the installer smoke test in an environment without an existing OpenTheremin Bridge installation.'
            }
        } finally {
            $baseKey.Dispose()
        }
    }
}
try {
    Invoke-CheckedProcess -File $setup -Arguments ($silent + @('/SP-', "/DIR=$installed", "/GROUP=$group", "/LOG=$installLog")) -TimeoutMs 30000
    foreach ($name in $payload.Keys) {
        $original = Get-FileHash -LiteralPath $payload[$name]
        $copy = Get-FileHash -LiteralPath (Join-Path $installed $name)
        if ($original.Hash -ne $copy.Hash) {
            throw "Installed file differs from the tested build: $name."
        }
    }
    foreach ($name in $runtime) {
        if (Test-Path -LiteralPath (Join-Path $installed $name)) {
            throw "Unexpected Microsoft preview runtime in installation: $name."
        }
    }
    foreach ($shortcut in $shortcuts) {
        if (!(Test-Path -LiteralPath $shortcut -PathType Leaf)) {
            throw "Missing current-user Start Menu shortcut: $shortcut."
        }
    }
    $cli = Join-Path $installed 'opentheremin-bridge.exe'
    Invoke-CheckedProcess -File $cli -Arguments @('--version') -TimeoutMs 10000 -Expected "opentheremin-bridge $Version"
    $list = Invoke-CheckedProcess -File $cli -Arguments @('list') -TimeoutMs 15000 -PassThru
    if ($list -notmatch '(?m)^Virtual MIDI (un)?available: ' -or $list -match 'Cannot start the Windows MIDI host') {
        throw "Installed Bridge did not reach its native MIDI host: $list"
    }
    $helper = Join-Path $installed 'Get-MIDI-Preview.exe'
    $help = Invoke-CheckedProcess -File $helper -Arguments @('--help') -TimeoutMs 10000 -PassThru
    if ($help -notmatch 'Get-MIDI-Preview\.exe .*--check') {
        throw 'Installed optional runtime helper did not report its offline check.'
    }
    $gui = Join-Path $installed 'opentheremin-bridge-gui.exe'
    Invoke-CheckedProcess -File $gui -Arguments @('--smoke-window') -TimeoutMs 15000 -Expected 'OpenTheremin Bridge GUI ready'
} catch {
    if (Test-Path -LiteralPath $installLog -PathType Leaf) {
        Get-Content -LiteralPath $installLog
    }
    throw
} finally {
    if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
        Invoke-CheckedProcess -File $uninstaller -Arguments $silent -TimeoutMs 30000
    }
}
foreach ($name in $payload.Keys) {
    if (Test-Path -LiteralPath (Join-Path $installed $name)) {
        throw "Test uninstall left a packaged file: $name."
    }
}
foreach ($shortcut in $shortcuts) {
    if (Test-Path -LiteralPath $shortcut) {
        throw "Test uninstall left a shortcut: $shortcut."
    }
}
Write-Output "Installer install, window, and uninstall smoke passed: $setup"
