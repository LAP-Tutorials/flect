# This exercise installs and removes the preview; run only in temporary CI.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$BundlePath,
    [Parameter(Mandatory)][string]$InstallerPath
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows -or $env:GITHUB_ACTIONS -ne 'true') {
    throw 'Run the install/uninstall smoke test only on a Windows GitHub Actions runner.'
}

$portable = (Resolve-Path -LiteralPath $BundlePath).Path
$msi = (Resolve-Path -LiteralPath $InstallerPath).Path
$installed = Join-Path $env:LOCALAPPDATA 'Programs/Flect Preview'
$shortcut = Join-Path $env:APPDATA 'Microsoft/Windows/Start Menu/Programs/Flect Preview.lnk'
$data = Join-Path $env:LOCALAPPDATA 'Flect/Preview'
$marker = 'installed-preview.flag'
$sentinel = Join-Path $data ('smoke-test-' + [Guid]::NewGuid().ToString('N') + '.txt')

function Test-Dashboard
{
    param([string]$Folder, [string]$Label)
    $out = Join-Path $env:RUNNER_TEMP "flect-$Label.out"
    $err = Join-Path $env:RUNNER_TEMP "flect-$Label.err"
    $proc = Start-Process -FilePath (Join-Path $Folder 'flect-preview.exe') -ArgumentList @('--no-pause', '--no-browser') -WorkingDirectory $env:RUNNER_TEMP -RedirectStandardOutput $out -RedirectStandardError $err -PassThru
    try {
        $ready = $false
        for ($i = 0; $i -lt 20; $i++) {
            $proc.Refresh()
            if ($proc.HasExited) { break }
            try {
                $response = Invoke-WebRequest -Uri 'http://localhost:3000/' -TimeoutSec 2
                if ($response.StatusCode -eq 200 -and $response.Content -match '<title>[^<]*Flect') {
                    $ready = $true
                    break
                }
            } catch {
                Start-Sleep -Seconds 1
            }
        }
        if (-not $ready) { throw "The $Label launcher did not start the Flect dashboard." }
        $status = Invoke-RestMethod -Uri 'http://localhost:3000/api/status' -TimeoutSec 12
        if (-not $status.scrcpyInstalled -or $null -eq $status.devices -or $null -eq $status.autoDiscovery) {
            throw "The $Label native dashboard did not expose the expected device status."
        }
        $proc.Refresh()
        Write-Host "$Label native dashboard working set: $([Math]::Round($proc.WorkingSet64 / 1MB, 1)) MiB (runner sample, no phone)"
    } finally {
        $proc.Refresh()
        if (-not $proc.HasExited) { taskkill.exe /T /F /PID $proc.Id | Out-Host }
        Get-Content -ErrorAction SilentlyContinue $out, $err
    }
}

function Invoke-Installer
{
    param([string]$Operation, [string]$Label)
    $log = Join-Path $env:RUNNER_TEMP "flect-msi-$Label.log"
    $arg = @($Operation, ('"{0}"' -f $msi), '/qn', '/norestart', '/l*v', ('"{0}"' -f $log))
    $p = Start-Process -FilePath 'msiexec.exe' -ArgumentList $arg -PassThru -Wait
    if ($p.ExitCode -ne 0) {
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 100 | Out-Host }
        throw "MSI $Label failed with exit code $($p.ExitCode)."
    }
}

if (Test-Path -LiteralPath (Join-Path $portable $marker)) {
    throw 'The portable preview unexpectedly contains the installer marker.'
}
if ((Test-Path -LiteralPath $installed) -or (Test-Path -LiteralPath $shortcut)) {
    throw 'The smoke runner must start without an installed Flect preview.'
}

& (Join-Path $portable 'scrcpy-runtime/scrcpy.exe') --version
if ($LASTEXITCODE -ne 0) { throw 'Bundled scrcpy did not start.' }
& (Join-Path $portable 'scrcpy-runtime/adb.exe') version
if ($LASTEXITCODE -ne 0) { throw 'Bundled ADB did not start.' }
Test-Dashboard $portable 'portable'
Invoke-Installer '/i' 'install'
try {
    if (-not (Test-Path -LiteralPath (Join-Path $installed $marker) -PathType Leaf)) {
        throw 'The MSI did not install the launcher marker.'
    }
    if (-not (Test-Path -LiteralPath $shortcut -PathType Leaf)) {
        throw 'The MSI did not create the Start menu shortcut.'
    }
    Test-Dashboard $installed 'installed'
    if (-not (Test-Path -LiteralPath $data -PathType Container)) {
        throw 'The installed preview did not initialize its separate user-data directory.'
    }
    Set-Content -LiteralPath $sentinel -Value 'must survive uninstall'
} finally {
    Invoke-Installer '/x' 'uninstall'
}
if ((Test-Path -LiteralPath (Join-Path $installed 'flect-preview.exe')) -or (Test-Path -LiteralPath $shortcut)) {
    throw 'The MSI uninstall did not remove the launcher and shortcut.'
}
if (-not (Test-Path -LiteralPath $sentinel -PathType Leaf)) {
    throw 'The MSI uninstall removed user data.'
}
Remove-Item -LiteralPath $sentinel -Force
