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
$startMenu = Join-Path $env:APPDATA 'Microsoft/Windows/Start Menu/Programs'
$shortcut = Join-Path $startMenu 'Flect.lnk'
$oldShortcut = Join-Path $startMenu 'Flect Preview.lnk'
$data = Join-Path $env:LOCALAPPDATA 'Flect/Preview'
$marker = 'installed-preview.flag'
$sentinel = Join-Path $data ('smoke-test-' + [Guid]::NewGuid().ToString('N') + '.txt')

function Test-Dashboard
{
    param([string]$Folder, [string]$Label, [switch]$OccupyDefaultPort)
    $out = Join-Path $env:RUNNER_TEMP "flect-$Label.out"
    $err = Join-Path $env:RUNNER_TEMP "flect-$Label.err"
    $blocker = $null
    $proc = $null
    $unrelated = $null
    $originalAdbSocket = $env:ADB_SERVER_SOCKET
    try {
        # An inherited ADB socket belongs to another app. Flect must neither
        # reuse it nor close it; use an unrelated loopback listener as a fixture.
        $unrelated = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
        $unrelated.Start()
        $otherPort = $unrelated.LocalEndpoint.Port
        $env:ADB_SERVER_SOCKET = "tcp:127.0.0.1:$otherPort"
        if ($OccupyDefaultPort) {
            $blocker = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 3000)
            $blocker.Start()
        }
        $proc = Start-Process -FilePath (Join-Path $Folder 'flect-preview.exe') -ArgumentList @('--no-pause', '--no-browser') -WorkingDirectory $env:RUNNER_TEMP -RedirectStandardOutput $out -RedirectStandardError $err -PassThru
        $ready = $false
        $port = $null
        $lastProbe = 'The launcher did not print a dashboard URL.'
        for ($i = 0; $i -lt 20; $i++) {
            $proc.Refresh()
            if ($proc.HasExited) { break }
            if (-not $port) {
                $message = Get-Content -LiteralPath $out -Raw -ErrorAction SilentlyContinue
                if ($message -match 'Flect is running at http://127\.0\.0\.1:(\d+)') {
                    $port = [int]$Matches[1]
                } else {
                    Start-Sleep -Seconds 1
                    continue
                }
            }
            try {
                $response = Invoke-WebRequest -Uri "http://127.0.0.1:${port}/" -TimeoutSec 2 -NoProxy
                if ($response.StatusCode -eq 200 -and $response.Content -match '<title>[^<]*Flect') {
                    $ready = $true
                    break
                }
                $lastProbe = "HTTP $($response.StatusCode) did not contain the Flect dashboard."
            } catch {
                $lastProbe = $_.Exception.Message
            }
            Start-Sleep -Seconds 1
        }
        if (-not $ready) { throw "The $Label launcher did not start the Flect dashboard. Last probe: $lastProbe" }
        if ($OccupyDefaultPort -and $port -eq 3000) { throw 'Expected Flect to use a different port.' }
        if (-not $OccupyDefaultPort -and $port -ne 3000) { throw 'Expected Flect to prefer port 3000.' }
        $status = Invoke-RestMethod -Uri "http://127.0.0.1:${port}/api/status" -TimeoutSec 12 -NoProxy
        if (-not $status.scrcpyInstalled -or -not $status.adbRunning -or -not $status.canTurnOff -or $null -eq $status.devices -or $null -eq $status.autoDiscovery) {
            throw "The $Label native dashboard did not expose the expected device status."
        }
        $proc.Refresh()
        Write-Host "$Label dashboard on port ${port}: $([Math]::Round($proc.WorkingSet64 / 1MB, 1)) MiB (runner sample, no phone)"
        $adbMessage = Get-Content -LiteralPath $out -Raw
        if ($adbMessage -notmatch 'Flect-owned ADB listening at 127\.0\.0\.1:(\d+)') {
            throw "The $Label launcher did not start its own ADB server."
        }
        $adbPort = [int]$Matches[1]
        if ($adbPort -eq $otherPort) { throw 'Flect reused the unrelated ADB socket.' }
        $bad = Invoke-WebRequest -Uri "http://127.0.0.1:${port}/api/shutdown" -Method Post -TimeoutSec 3 -NoProxy -SkipHttpErrorCheck
        if ($bad.StatusCode -ne 403 -or $proc.HasExited) { throw 'Flect accepted shutdown without a dashboard request.' }
        $closed = Invoke-RestMethod -Uri "http://127.0.0.1:${port}/api/shutdown" -Method Post -Headers @{ 'X-Flect-Shutdown' = 'turn-off' } -TimeoutSec 12 -NoProxy
        if (-not $closed.success -or -not $proc.WaitForExit(12000) -or $proc.ExitCode -ne 0) {
            throw "The $Label launcher did not turn off cleanly."
        }
        foreach ($closedPort in @($port, $adbPort)) {
            $probe = [Net.Sockets.TcpClient]::new()
            try {
                try { $probe.Connect([Net.IPAddress]::Loopback, $closedPort) } catch [Net.Sockets.SocketException] {}
                if ($probe.Connected) { throw "Flect left port $closedPort open." }
            } finally {
                $probe.Dispose()
            }
        }
        $otherProbe = [Net.Sockets.TcpClient]::new()
        try { $otherProbe.Connect([Net.IPAddress]::Loopback, $otherPort) } finally { $otherProbe.Dispose() }
        Write-Host "$Label Turn off stopped the dashboard and Flect's own ADB, leaving the other listener running."
    } finally {
        if ($proc) {
            $proc.Refresh()
            if (-not $proc.HasExited) { taskkill.exe /T /F /PID $proc.Id | Out-Host }
        }
        if ($blocker) { $blocker.Stop() }
        if ($unrelated) { $unrelated.Stop() }
        $env:ADB_SERVER_SOCKET = $originalAdbSocket
        Get-Content -ErrorAction SilentlyContinue $out, $err
    }
}

# Query Windows Installer instead of assuming the registration lives in one
# specific registry hive/view on both x64 and ARM64.
Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
using System.Text;
public static class FlectMsi {
    [DllImport("msi.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    public static extern uint MsiGetProductInfoW(string product, string property, StringBuilder value, ref uint size);
}
'@
function Get-InstalledProductName([string]$ProductCode) {
    [uint32]$size = 512
    $value = [Text.StringBuilder]::new([int]$size)
    $code = [FlectMsi]::MsiGetProductInfoW($ProductCode, 'InstalledProductName', $value, [ref]$size)
    if ($code -eq 1605) { return $null } # Product is not installed.
    if ($code -ne 0) { throw "Windows Installer product lookup failed (error $code)." }
    return $value.ToString()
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
if ((Test-Path -LiteralPath $installed) -or (Test-Path -LiteralPath $shortcut) -or (Test-Path -LiteralPath $oldShortcut)) {
    throw 'The smoke runner must start without an installed Flect preview.'
}

& (Join-Path $portable 'scrcpy-runtime/scrcpy.exe') --version
if ($LASTEXITCODE -ne 0) { throw 'Bundled scrcpy did not start.' }
& (Join-Path $portable 'scrcpy-runtime/adb.exe') version
if ($LASTEXITCODE -ne 0) { throw 'Bundled ADB did not start.' }
Test-Dashboard $portable 'portable' -OccupyDefaultPort
New-Item -ItemType Directory -Path $data -Force | Out-Null
Set-Content -LiteralPath $sentinel -Value 'must survive install and uninstall'
Invoke-Installer '/i' 'install'
try {
    if (-not (Test-Path -LiteralPath (Join-Path $installed $marker) -PathType Leaf)) {
        throw 'The MSI did not install the launcher marker.'
    }
    if (-not (Test-Path -LiteralPath $shortcut -PathType Leaf)) {
        throw 'The MSI did not create the Flect Start menu shortcut.'
    }
    if (Test-Path -LiteralPath $oldShortcut) {
        throw 'The MSI created a legacy Flect Preview shortcut.'
    }
    $installLog = Get-Content -LiteralPath (Join-Path $env:RUNNER_TEMP 'flect-msi-install.log') -Raw
    if ($installLog -notmatch '(?im)^Property\([SC]\):\s*ProductCode\s*=\s*(\{[0-9A-F-]{36}\})') {
        throw 'The installer log did not report a ProductCode.'
    }
    $productCode = $Matches[1]
    $installedName = Get-InstalledProductName $productCode
    if ($installedName -cne 'Flect') {
        throw "Expected the installed app name to be Flect, found '$installedName'."
    }
    $app = [Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $installed 'flect-preview.exe'))
    if ($app.ProductName -cne 'Flect' -or $app.FileDescription -cne 'Flect') {
        throw 'The launcher still has outdated product details.'
    }
    Test-Dashboard $installed 'installed'
    if (-not (Test-Path -LiteralPath $data -PathType Container)) {
        throw 'The installed preview did not initialize its separate user-data directory.'
    }
    if ((Get-Content -LiteralPath $sentinel -Raw).Trim() -ne 'must survive install and uninstall') {
        throw 'The MSI changed existing Flect data during install.'
    }
    Write-Host 'Installed apps, Start menu, and executable details show Flect.'
} finally {
    Invoke-Installer '/x' 'uninstall'
}
if ((Test-Path -LiteralPath (Join-Path $installed 'flect-preview.exe')) -or (Test-Path -LiteralPath $shortcut)) {
    throw 'The MSI uninstall did not remove the launcher and shortcut.'
}
if (Get-InstalledProductName $productCode) {
    throw 'The MSI uninstall left the Installed apps entry behind.'
}
if (-not (Test-Path -LiteralPath $sentinel -PathType Leaf)) {
    throw 'The MSI uninstall removed user data.'
}
Remove-Item -LiteralPath $sentinel -Force
