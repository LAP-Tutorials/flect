# Build one architecture's test folder, not a GitHub release.
[CmdletBinding()]
param(
    [ValidateSet('x64', 'arm64')]
    [string]$Architecture = 'x64'
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Run this script with PowerShell 7 on Windows.' }

$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$dist = Join-Path $root 'dist'
$destination = Join-Path $dist "flect-portable-windows-$Architecture"
$staging = Join-Path $dist ('.flect-preview-' + [Guid]::NewGuid().ToString('N'))
$targetDir = Join-Path $root 'launcher/target'
# Keep this version the same across architectures. Pin the official archives
# to their GitHub release digests before extracting or using any binaries.
$scrcpyVersion = '5.0.1'
$asset = if ($Architecture -eq 'arm64') {
    @{
        Target = 'aarch64-pc-windows-msvc'
        Archive = "scrcpy-winarm64-v$scrcpyVersion"
        SHA256 = '16c3fc2068df64946f670e3504b4752073ebae47a416a45b46e79a5ab19c689b'
        Machine = 0xAA64
    }
} else {
    @{
        Target = 'x86_64-pc-windows-msvc'
        Archive = "scrcpy-win64-v$scrcpyVersion"
        SHA256 = 'b12a2c4ee8be317422451fc7dcf8ee20a71b5ea7ef9ad73ddd825a25316227a5'
        Machine = 0x8664
    }
}

function Assert-PeMachine
{
    param([string]$Path, [int]$Expected)
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Path))
    try {
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "Missing DOS header: $Path" }
        $reader.BaseStream.Position = 60
        $reader.BaseStream.Position = $reader.ReadInt32()
        if ($reader.ReadUInt32() -ne 0x4550) { throw "Missing PE header: $Path" }
        $machine = $reader.ReadUInt16()
        if ($machine -ne $Expected) { throw "Wrong executable architecture ($machine): $Path" }
    } finally {
        $reader.Dispose()
    }
}

if (Test-Path -LiteralPath $destination) {
    throw "Output already exists: $destination. Move it aside before rebuilding."
}
$nodePlatform = & node -p "process.platform + ' ' + process.arch"
if ($LASTEXITCODE -ne 0 -or $nodePlatform -ne "win32 $Architecture") {
    throw "Building this preview requires a Windows $Architecture Node.js installation."
}
$nodeExe = & node -p 'process.execPath'
if ($LASTEXITCODE -ne 0) { throw 'Could not locate the Node executable.' }
$nodeLicense = Join-Path (Split-Path -Parent $nodeExe) 'LICENSE'
if (-not (Test-Path -LiteralPath $nodeLicense -PathType Leaf)) {
    throw 'Node LICENSE is missing. Use an official Windows Node distribution.'
}
Assert-PeMachine $nodeExe $asset.Machine

New-Item -ItemType Directory -Path (Join-Path $staging 'bundle') -Force | Out-Null
try {
    $bundle = Join-Path $staging 'bundle'
    & cargo build --manifest-path (Join-Path $root 'launcher/Cargo.toml') --target-dir $targetDir --target $asset.Target --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust launcher build failed.' }

    $zip = Join-Path $staging ($asset.Archive + '.zip')
    $release = "https://github.com/Genymobile/scrcpy/releases/download/v$scrcpyVersion/"
    Invoke-WebRequest -Uri ($release + $asset.Archive + '.zip') -OutFile $zip
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ine $asset.SHA256) {
        throw "scrcpy archive checksum did not match: $($asset.Archive)"
    }
    Expand-Archive -LiteralPath $zip -DestinationPath $staging
    $scrcpy = Join-Path $staging $asset.Archive
    Assert-PeMachine (Join-Path $scrcpy 'scrcpy.exe') $asset.Machine
    if (-not (Test-Path -LiteralPath (Join-Path $scrcpy 'adb.exe') -PathType Leaf)) {
        throw 'scrcpy archive does not include adb.exe.'
    }
    Move-Item -LiteralPath $scrcpy -Destination (Join-Path $bundle 'scrcpy-runtime')

    foreach ($name in @('server.js', 'package.json', 'package-lock.json', 'public', 'lib', 'LICENSE')) {
        Copy-Item -LiteralPath (Join-Path $root $name) -Destination $bundle -Recurse
    }
    Copy-Item -LiteralPath (Join-Path $root 'docs/portable-preview.md') -Destination (Join-Path $bundle 'START-HERE.md')
    $runtime = Join-Path $bundle 'runtime'
    New-Item -ItemType Directory -Path $runtime | Out-Null
    Copy-Item -LiteralPath $nodeExe -Destination (Join-Path $runtime 'node.exe')
    Copy-Item -LiteralPath $nodeLicense -Destination (Join-Path $runtime 'LICENSE')
    $exe = Join-Path $targetDir ($asset.Target + '/release/flect-preview.exe')
    Assert-PeMachine $exe $asset.Machine
    Copy-Item -LiteralPath $exe -Destination $bundle

    Push-Location $bundle
    try {
        & npm.cmd ci --omit=dev --ignore-scripts --no-audit --no-fund
        if ($LASTEXITCODE -ne 0) { throw 'Could not stage the locked production dependencies.' }
    } finally {
        Pop-Location
    }

    Move-Item -LiteralPath $bundle -Destination $destination
    Write-Host "Portable preview ready: $destination"
} finally {
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
