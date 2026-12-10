# Requires Windows PowerShell 7 and the .NET 8 SDK.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('x64', 'arm64')][string]$Architecture,
    [Parameter(Mandatory)][string]$BundlePath,
    [Parameter(Mandatory)][string]$OutputFile
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Build the MSI with PowerShell 7 on Windows.' }
$bundle = (Resolve-Path -LiteralPath $BundlePath).Path
$output = [IO.Path]::GetFullPath($OutputFile)
if ([IO.Path]::GetExtension($output) -ine '.msi') { throw 'OutputFile must end in .msi.' }
if ($output.StartsWith($bundle + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw 'OutputFile must be outside the portable bundle.'
}
if (Test-Path -LiteralPath $output) { throw "Output already exists: $output" }

$required = @('flect-preview.exe', 'public/index.html', 'public/favicon.ico', 'package.json')
foreach ($file in $required) {
    if (-not (Test-Path -LiteralPath (Join-Path $bundle $file) -PathType Leaf)) {
        throw "Portable bundle is missing $file."
    }
}
if (Test-Path -LiteralPath (Join-Path $bundle 'installed-preview.flag')) {
    throw 'BundlePath must point to a portable, not installed, bundle.'
}
$version = (Get-Content -LiteralPath (Join-Path $bundle 'package.json') -Raw | ConvertFrom-Json).version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Not an MSI version: $version" }

function Get-PathKey([string]$value) {
    $bytes = [Text.Encoding]::UTF8.GetBytes($value.ToLowerInvariant())
    return [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).Substring(0, 32)
}
function ConvertTo-XmlAttribute([string]$value) {
    return [Security.SecurityElement]::Escape($value)
}
function New-FileComponent([string]$relative, [string]$name) {
    $key = Get-PathKey ("file:" + $relative)
    $guid = [Guid]::ParseExact($key, 'N').ToString('B')
    $source = ConvertTo-XmlAttribute ("!(bindpath.Payload)\" + $relative)
    $nameXml = ConvertTo-XmlAttribute $name
    return @"
<Component Id="C$key" Guid="$guid">
  <File Id="F$key" Name="$nameXml" Source="$source" />
  <RegistryValue Root="HKCU" Key="Software\LAP\FlectPreview\Installer\Payload" Name="F$key" Type="integer" Value="1" KeyPath="yes" />
</Component>
"@
}
function New-PayloadDirectory([IO.DirectoryInfo]$directory, [string]$base, [bool]$isRoot) {
    $relative = [IO.Path]::GetRelativePath($base, $directory.FullName)
    $key = Get-PathKey ("directory:" + $relative)
    $id = if ($isRoot) { 'INSTALLFOLDER' } else { "D$key" }
    $guid = [Guid]::ParseExact($key, 'N').ToString('B')
    $nameXml = ConvertTo-XmlAttribute $directory.Name
    if ($isRoot) { "<DirectoryRef Id=""$id"">" }
    else { "<Directory Id=""$id"" Name=""$nameXml"">" }

    @"
<Component Id="C$key" Guid="$guid">
  <RemoveFolder Id="R$key" Directory="$id" On="uninstall" />
  <RegistryValue Root="HKCU" Key="Software\LAP\FlectPreview\Installer\Payload" Name="D$key" Type="integer" Value="1" KeyPath="yes" />
</Component>
"@
    foreach ($entry in (Get-ChildItem -LiteralPath $directory.FullName -Force | Sort-Object Name)) {
        if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw "Unexpected link or junction in preview bundle: $($entry.FullName)"
        }
        if ($entry.PSIsContainer) { New-PayloadDirectory $entry $base $false }
        else { New-FileComponent ([IO.Path]::GetRelativePath($base, $entry.FullName)) $entry.Name }
    }

    if ($isRoot) { '</DirectoryRef>' } else { '</Directory>' }
}

$buildRoot = Join-Path ([IO.Path]::GetTempPath()) ('flect-msi-' + [Guid]::NewGuid().ToString('N').Substring(0, 12))
$stage = Join-Path $buildRoot 'payload'
$toolPath = Join-Path $buildRoot 'tools'
$generated = Join-Path $buildRoot 'Payload.wxs'
$oldRollForward = $env:DOTNET_ROLL_FORWARD

New-Item -ItemType Directory -Path $buildRoot | Out-Null
try {
    Copy-Item -LiteralPath $bundle -Destination $stage -Recurse
    New-Item -ItemType File -Path (Join-Path $stage 'installed-preview.flag') | Out-Null
    $xml = New-PayloadDirectory (Get-Item -LiteralPath $stage) $stage $true
    $components = [regex]::Matches(($xml -join "\n"), '<Component Id="(C[0-9A-F]+)"')
    $refs = foreach ($component in $components) {
        '<ComponentRef Id="' + $component.Groups[1].Value + '" />'
    }
    @"
<?xml version="1.0" encoding="utf-8"?>
<Wix xmlns="http://wixtoolset.org/schemas/v4/wxs">
  <Fragment>
$($xml -join "\n")
    <ComponentGroup Id="PreviewPayload">
$($refs -join "\n")
    </ComponentGroup>
  </Fragment>
</Wix>
"@ | Set-Content -LiteralPath $generated -Encoding utf8

    # WiX is a .NET 6 tool. On the preview runners use the supported .NET 8 runtime.
    $env:DOTNET_ROLL_FORWARD = 'Major'
    & dotnet tool install wix --version 5.0.2 --tool-path $toolPath --source 'https://api.nuget.org/v3/index.json'
    if ($LASTEXITCODE -ne 0) { throw 'Could not install the pinned WiX tool.' }
    $source = Join-Path $PSScriptRoot '../installer/FlectPreview.wxs'
    $msi = Join-Path $buildRoot 'flect-preview.msi'
    $icon = Join-Path $stage 'public/favicon.ico'
    & (Join-Path $toolPath 'wix.exe') build -arch $Architecture -d "Version=$version" -d "IconPath=$icon" -b "Payload=$stage" -o $msi $source $generated
    if ($LASTEXITCODE -ne 0) { throw 'WiX MSI build failed.' }
    New-Item -ItemType Directory -Path (Split-Path -Parent $output) -Force | Out-Null
    Move-Item -LiteralPath $msi -Destination $output
    Write-Host "Preview MSI ready: $output"
} finally {
    $env:DOTNET_ROLL_FORWARD = $oldRollForward
    Remove-Item -LiteralPath $buildRoot -Recurse -Force
}
