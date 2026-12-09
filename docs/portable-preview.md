# Flect Rust launcher previews for Windows

The same Flect dashboard ships in two forms for each architecture. Flect's
launcher is written in Rust. The ZIP and installer both bundle Node and npm's
locked production dependencies; end users don't install or run Node or npm.

| PC | Portable download | Installer download |
| --- | --- | --- |
| Windows x64 (Intel or AMD) | `flect-portable-windows-x64` | `flect-installer-windows-x64` |
| Windows 11 ARM64 | `flect-portable-windows-arm64` | `flect-installer-windows-arm64` |

The launcher, Node, and scrcpy are native for the specified architecture. The
upstream ARM64 scrcpy archive still runs its bundled Windows ADB through
emulation. Test pairing and mirroring rather than assuming that ARM64 support
changes their performance.

## Try both versions

Download from **Checks → Windows preview packages → Artifacts** on the pull
request. These are unsigned test artifacts, not a GitHub release.

- **Portable:** extract the entire ZIP to a writable folder and run
  `flect-preview.exe` from there. Recordings and data stay with the folder.
- **Installer:** extract the downloaded artifact, open the MSI, then launch
  **Flect Preview** from Start. This installs for your current user. Recordings,
  screenshots, and Flect's device cache are stored in `%LOCALAPPDATA%\Flect\Preview`
  and are not removed on uninstall. Remove the app via Windows Installed apps.

Close any running Flect first to free port 3000. Keep the console window open and
use **http://localhost:3000** if the browser doesn't open. Try pairing, mirroring,
and recording on each PC. If testing an install over a previous preview, close
Flect before installing. Preview builds bundle a fixed scrcpy version; to change
it, download a newer preview rather than updating it inside the app.

The existing `run.bat` and manual release workflow remain unchanged.

## Build locally

Use PowerShell 7, Rust with the architecture's MSVC target and Visual Studio C++
build tools, .NET SDK 8 for WiX, and the official Windows Node.js 22 distribution
for your target architecture.

```powershell
# Use arm64 and aarch64-pc-windows-msvc on a Windows ARM64 development PC.
$arch = 'x64'
rustup target add x86_64-pc-windows-msvc
pwsh -File scripts/build-portable-windows.ps1 -Architecture $arch
pwsh -File scripts/build-preview-msi.ps1 -Architecture $arch -BundlePath "dist/flect-portable-windows-$arch" -OutputFile "dist/flect-installer-windows-$arch.msi"
```

The portable folder is in `dist`. Move an existing build aside before rebuilding
so you don't lose any recordings stored in it.
