# Flect Rust launcher previews for Windows

The same Flect dashboard ships in two forms for each architecture. Flect's
launcher and local dashboard server are written in Rust. These test packages
do not contain or launch Node or npm. The browser UI remains web-based.

| PC | Portable download | Installer download |
| --- | --- | --- |
| Windows x64 (Intel or AMD) | `flect-portable-windows-x64` | `flect-installer-windows-x64.msi` |
| Windows 11 ARM64 | `flect-portable-windows-arm64` | `flect-installer-windows-arm64.msi` |

The Flect executable and scrcpy are native for the specified architecture. The
upstream ARM64 scrcpy archive still runs its bundled Windows ADB through
emulation. Test pairing and mirroring rather than assuming that ARM64 support
changes their performance.

## Connect a phone by QR

In Flect, choose **Pair with QR code**, then scan from **Wireless debugging**
on the phone. Flect tries to connect automatically and selects the phone when
it is ready. Select **Start Mirroring** in Step 4 to open the mirror, or use
the existing settings first. If Flect can pair but not connect, it fills the
phone's IP in Step 4. Enter only the port from **IP address & Port** on the
phone's main **Wireless debugging** screen, not the temporary pairing port.
Click **Connect Wirelessly**, then **Start Mirroring**.

## Try both versions

Download from **Checks → Windows preview packages → Artifacts** on the pull
request. These are unsigned test artifacts, not a GitHub release.

- **Portable:** extract the entire ZIP to a writable folder and run
  `flect-preview.exe` from there. Recordings and data stay with the folder.
- **Installer:** download and double-click the standalone `.msi`. No extraction
  needed. Then launch **Flect** from Start. This installs for your current user. Recordings,
  screenshots, and Flect's device cache are stored in `%LOCALAPPDATA%\Flect\Preview`
  and are not removed on uninstall. Remove the app via Windows Installed apps.

Flect prefers port 3000, then chooses a free localhost port if it is busy. Keep
the console window open and use the address printed there if the browser doesn't
open. Use **Turn off** in the dashboard to stop Flect, end mirroring, and
close its private ADB server. Other apps' ADB servers are not stopped. If scrcpy
cannot finish an active recording automatically, close its window to save the
recording and try **Turn off** again. The browser tab remains open with a status
message. Close an older Flect instance before switching versions. Try pairing, mirroring,
and recording on each PC. If testing an install over a previous preview, close
Flect before installing. Preview builds bundle a fixed scrcpy version; to change
it, download a newer matching package instead. The dashboard's **Check for updates**
button checks official stable GitHub Releases. When a newer matching package is
available, **Download and install** verifies its size and GitHub-published
SHA-256 before applying it. Stop mirroring/recording first. The MSI updates the
installed copy; a portable update opens a new sibling folder and leaves the old
folder and its recordings intact. No update is installed without a click. PR
artifacts and prereleases are not offered as updates. If a release has no
compatible verified package, use the release-page link instead.

The existing `run.bat` remains available. The manual release workflow also builds
and tests these Windows packages. Future GitHub releases attach the installer
as a standalone `.msi` and the portable build as a ZIP. Pushing the branch does
not publish a release.

## Build locally

Use PowerShell 7, Rust with the architecture's MSVC target and Visual Studio C++
build tools, and .NET SDK 8 for WiX. The Windows SDK resource compiler is needed
to embed the Flect icon.

```powershell
# Use arm64 and aarch64-pc-windows-msvc on a Windows ARM64 development PC.
$arch = 'x64'
rustup target add x86_64-pc-windows-msvc
pwsh -File scripts/build-portable-windows.ps1 -Architecture $arch
pwsh -File scripts/build-preview-msi.ps1 -Architecture $arch -BundlePath "dist/flect-portable-windows-$arch" -OutputFile "dist/flect-installer-windows-$arch.msi"
```

The portable folder is in `dist`. Move an existing build aside before rebuilding
so you don't lose any recordings stored in it.
