# Build a test folder, not a GitHub release. Run in x64 Node on Windows.
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$dist = Join-Path $root 'dist'
$destination = Join-Path $dist 'flect-rust-preview-windows-x64'
$staging = Join-Path $dist ('.flect-preview-' + [Guid]::NewGuid().ToString('N'))
$target = 'x86_64-pc-windows-msvc'

if (-not $IsWindows) { throw 'Run this script with PowerShell 7 on Windows.' }
if (Test-Path -LiteralPath $destination) {
    throw "Output already exists: $destination. Move it aside before rebuilding."
}
$nodePlatform = & node -p "process.platform + ' ' + process.arch"
if ($LASTEXITCODE -ne 0 -or $nodePlatform -ne 'win32 x64') {
    throw 'Building the preview requires an x64 Node.js installation.'
}
$nodeExe = & node -p 'process.execPath'
if ($LASTEXITCODE -ne 0) { throw 'Could not locate the x64 Node executable.' }
$nodeLicense = Join-Path (Split-Path -Parent $nodeExe) 'LICENSE'
if (-not (Test-Path -LiteralPath $nodeLicense -PathType Leaf)) {
    throw 'Node LICENSE is missing. Use the official Windows x64 Node distribution.'
}

New-Item -ItemType Directory -Path $staging -Force | Out-Null
try {
    $targetDir = Join-Path $root 'launcher/target'
    & cargo build --manifest-path (Join-Path $root 'launcher/Cargo.toml') --target-dir $targetDir --target $target --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust launcher build failed.' }

    foreach ($name in @('server.js', 'package.json', 'package-lock.json', 'public', 'lib', 'scrcpy-win64', 'LICENSE')) {
        Copy-Item -LiteralPath (Join-Path $root $name) -Destination $staging -Recurse
    }
    Copy-Item -LiteralPath (Join-Path $root 'docs/portable-preview.md') -Destination (Join-Path $staging 'START-HERE.md')
    $runtime = Join-Path $staging 'runtime'
    New-Item -ItemType Directory -Path $runtime | Out-Null
    Copy-Item -LiteralPath $nodeExe -Destination (Join-Path $runtime 'node.exe')
    Copy-Item -LiteralPath $nodeLicense -Destination (Join-Path $runtime 'LICENSE')
    Copy-Item -LiteralPath (Join-Path $targetDir "$target/release/flect-preview.exe") -Destination $staging

    Push-Location $staging
    try {
        & npm.cmd ci --omit=dev --ignore-scripts --no-audit --no-fund
        if ($LASTEXITCODE -ne 0) { throw 'Could not stage the locked production dependencies.' }
    } finally {
        Pop-Location
    }

    Move-Item -LiteralPath $staging -Destination $destination
    Write-Host "Preview ready: $destination"
} finally {
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
