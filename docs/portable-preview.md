# Flect Rust launcher preview (Windows x64)

This experiment bundles the existing Flect dashboard, its Node runtime, its npm dependencies, and scrcpy/ADB. The Rust launcher starts that bundle directly. There is no Node/npm setup on the test PC, and the regular `run.bat` and release ZIP remain unchanged. This is not a Rust port of the dashboard or mirroring engine.

## Try the preview

1. Open the pull request’s **Checks** tab, then the **Portable Windows preview** workflow run. Download the `flect-rust-preview-windows-x64` artifact.
2. Extract the entire ZIP to a writable folder. Stop any other Flect dashboard first so port 3000 is free.
3. Double-click `flect-preview.exe`. Keep its window open and use **http://localhost:3000** if the browser does not open.
4. Try QR or manual pairing, screen mirroring, and starting and stopping a recording. Compare time to the first usable dashboard with `run.bat`, and note whether setup on a clean PC is easier.

The preview contains unsigned x64 executables. Windows 11 on ARM can run x64 apps through emulation; this is not a native ARM64 bundle. Real-device pairing and recording should still be verified on each PC. Open PowerShell in the extracted folder and run `.\flect-preview.exe --no-pause` to see startup errors if the window closes.

## Build the test folder locally

On Windows, use PowerShell 7, an official x64 Node.js 22 distribution with npm, and Rust with the x64 MSVC toolchain (including the Visual Studio C++ build tools). Run from the repo:

```powershell
rustup target add x86_64-pc-windows-msvc
pwsh -File scripts/build-portable-windows.ps1
```

The result is `dist/flect-rust-preview-windows-x64/`. Use the executable inside that directory, not the raw Cargo output. To build again, move the previous preview folder aside first so recordings or screenshots aren't overwritten.
