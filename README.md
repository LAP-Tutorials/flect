<div align="center">

<img src="docs/logo.png" alt="Flect" width="96">

# Flect

*Wireless Android screen mirroring for Windows — from your browser.*

[![License: Non-Commercial](https://img.shields.io/badge/License-Non--Commercial-purple?style=flat-square)](LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Llewellyn500/flect/ci.yml?branch=main&style=flat-square&label=build)](https://github.com/Llewellyn500/flect/actions/workflows/ci.yml)
[![Issues](https://img.shields.io/github/issues/Llewellyn500/flect?style=flat-square)](https://github.com/Llewellyn500/flect/issues)
[![PRs welcome](https://img.shields.io/badge/PRs-welcome-brightgreen?style=flat-square)](CONTRIBUTING.md)

[Download](#download) · [Preview](#preview) · [Showcase](#showcase) · [Features](#features) · [Getting started](#getting-started) · [Usage](#usage) · [Scripts](#scripts) · [Contributing](#contributing)

</div>

---

**Flect** is an open-source local web dashboard for [scrcpy](https://github.com/Genymobile/scrcpy) on Windows. Pair over Wi‑Fi, connect in a click, mirror your screen, tweak quality live, record sessions, and capture previews — no USB cable required.

> **Note:** Flect runs on `localhost` only. It is a desktop companion app, not a hosted service.

<br>

## Download

For the opt-in Rust launcher experiment, see the [portable Windows preview](docs/portable-preview.md).

For the easiest Windows install, visit the **[GitHub Releases page](https://github.com/LAP-Tutorials/flect/releases/latest)** and download the latest `flect-windows.zip` file.

Extract the zip, open the folder, and double-click `run.bat`. The Windows release includes Flect and the bundled `scrcpy`/`adb` tools. You still need [Node.js 18+](https://nodejs.org/) installed.

<br>

## Preview

<p align="center">
  <img src="public/images/screenshot.png" alt="Flect dashboard showing wireless Android mirroring controls" width="900">
</p>

<br>

## Showcase

https://github.com/user-attachments/assets/f3303a33-21b9-41c9-b441-f745132f3007

## Features

- **Bundled scrcpy** — Official Windows scrcpy + adb binaries included in `scrcpy-win64/`
- **QR and pairing-code setup** — Scan a one-time QR code or use the 6-digit `adb pair` flow
- **Device discovery** — Auto-scan the network for wireless debugging endpoints + manual rescan
- **Full mirroring controls** — Resolution, bitrate, FPS, stay awake, turn screen off, always on top, touch indicators, audio toggle
- **Live settings** — Apply supported options while a session is already running
- **Screen recording** — Save MP4s directly in Windows **Videos** in the installed app, or in `./recordings` in the portable bundle. Stop gracefully so files stay playable.
- **Screen preview** — Capture a still snapshot in the phone mockup; auto-saved to `./screenshots`
- **Device memory** — Remembers human-readable device names across reconnects
- **Real-time dashboard** — Dark UI, toast notifications, and live logs over SSE

<br>

## Getting started

### Prerequisites

| Requirement | Details |
|-------------|---------|
| **OS** | Windows 10/11 |
| **Runtime** | [Node.js 18+](https://nodejs.org/) |
| **Network** | PC and phone on the same Wi‑Fi |
| **Phone** | Android 11+ with **Wireless debugging** enabled |

Enable wireless debugging on your phone:

`Settings → Developer options → Wireless debugging`

### Install

**Option A - Windows release zip (recommended)**

Download the latest `flect-windows.zip` from the **[GitHub Releases page](https://github.com/LAP-Tutorials/flect/releases/latest)**, extract it, then double-click `run.bat`. It installs dependencies if needed and starts the server.

**Option B — Git clone**

```bash
git clone https://github.com/Llewellyn500/flect.git
cd flect
npm install
npm start
```

Open **[http://localhost:3000](http://localhost:3000)** in your browser.

<br>

## Usage

### 1. Pair your phone (first time only)

In Flect, click **Generate Pairing QR Code**. On your phone, open *Wireless debugging → Pair device with QR code* and scan it. Flect pairs the phone, fills its IP address, and takes you straight to **Step 4: Connect and Mirror**.

You can also use the pairing-code method:

1. On your phone: *Wireless debugging → Pair device with pairing code*
2. Enter the IP, port, and 6-digit code shown on your phone in Flect
3. Click **Pair Device**

Keep the phone's pairing-code dialog open until pairing finishes. Reopening it generates new details; update Flect before retrying. Pairing times out after 30 seconds, and the dashboard also stops waiting if the local server does not respond.

**Ethernet and two routers:** A wired PC can pair with a Wi-Fi phone. The second router should normally use **Access Point/Bridge mode**, with guest/client isolation disabled for these devices. In Router mode, its separate subnet, NAT or firewall may block access from the main router's LAN. Both devices having internet access does not prove they can reach each other. As a quick check, connect the phone to the main router's Wi-Fi and retry with fresh pairing details.

Automatic discovery uses mDNS and may not cross subnets. If discovery is empty, enter the phone's IP and ports manually; this still requires a working network route. See [Android's wireless ADB troubleshooting](https://developer.android.com/tools/adb#wireless-android11-command-line).

QR pairing also relies on mDNS to find the phone after it scans the code. If the PC and phone are separated by two routers, use Access Point/Bridge mode or connect both to the main router for pairing.

### 2. Connect wirelessly

1. On your phone’s main **Wireless debugging** screen, look under **IP address & Port**. The number after the colon is the connection port, not the one from the pairing-code pop-up.
2. In **Step 4: Connect and Mirror**, enter that port. If you paired using the QR code, Flect already filled in the IP.
3. Click **Connect Wirelessly**. When the phone is online, **Start Mirroring** appears in the same section.

### 3. Start mirroring

1. Select your device in **Active ADB Devices**
2. Adjust settings (quality preset, stay awake, record, etc.)
3. Click **Start Mirroring**

Recordings land in `./recordings`. Preview captures land in `./screenshots`.

<br>

## Scripts

| Command | Description |
|---------|-------------|
| `npm start` | Start the Flect web dashboard |
| `npm run check` | Syntax-check server, client, and scripts |
| `npm run update:scrcpy` | Update `scrcpy-win64/` to the latest official release |

<br>

## How it works

<details>
<summary><strong>Headless session escape</strong></summary>

<br>

Background Node processes can spawn GUI apps in Windows Session 0 (invisible to the user). Flect launches scrcpy through `explorer.exe` and a temporary `_flect_launch.bat`, forcing the mirror window onto your interactive desktop. It now verifies the real scrcpy process before reporting success and preserves startup diagnostics when Windows blocks the launch.

</details>

<details>
<summary><strong>TLS target resolution</strong></summary>

<br>

Android wireless debugging advertises both IP:port and mDNS TLS endpoints. Flect resolves TLS-style device IDs to their working IP:port before launching scrcpy.

</details>

<details>
<summary><strong>Pairing handshake</strong></summary>

<br>

Flect passes the 6-digit code through ADB's supported non-interactive pairing command. This avoids console/stdin compatibility problems when Windows runs the bundled ADB binary through emulation on ARM64 PCs.

The bundled Windows runtime uses scrcpy 4.1 with SDL3 and ADB 37.0.0 for current Windows and ARM64-emulation compatibility.

</details>

<details>
<summary><strong>Recording finalization</strong></summary>

<br>

Stopping a recording closes the scrcpy window gracefully (with a longer grace period) so the MP4 `moov` atom is written and files stay playable.

</details>

<br>

## Project structure

```
flect/
├── public/              # Dashboard (HTML, CSS, JS, icons)
│   └── images/logo.png  # Canonical logo — run generate:assets after edits
├── server.js            # Express API + ADB/scrcpy process manager
├── scripts/
│   ├── update-scrcpy.js
│   ├── generate-brand-assets.js
│   └── release.js         # Validates and starts a release
├── run.bat              # Windows one-click launcher
├── scrcpy-win64/        # Bundled scrcpy + adb binaries
├── recordings/          # Session MP4s (gitignored)
└── screenshots/         # Preview PNGs (gitignored)
```

<br>

## Development

```bash
git clone https://github.com/Llewellyn500/flect.git
cd flect
npm install
npm start
```

Run checks before opening a PR:

```bash
npm run check
```

See **[CONTRIBUTING.md](CONTRIBUTING.md)** for the full workflow, code guidelines, and issue templates.
Maintainers can publish a tested version with `npm run release`; see **[RELEASING.md](RELEASING.md)**.

<br>

## Contributing

Contributions are welcome — bugs, features, docs, and UI polish.

- [Report a bug](https://github.com/Llewellyn500/flect/issues/new?template=bug_report.yml)
- [Request a feature](https://github.com/Llewellyn500/flect/issues/new?template=feature_request.yml)
- [Read the contributing guide](CONTRIBUTING.md)
- [Code of Conduct](CODE_OF_CONDUCT.md)

If Flect saves you time, consider **starring the repo** — it helps others discover the project.

<br>

## Security

Flect is designed for **local use only**. Do not expose port `3000` to the public internet or bind it to `0.0.0.0` without understanding the risks.

To report a vulnerability privately, see **[SECURITY.md](SECURITY.md)**.

<br>

## Acknowledgements

Flect is built on top of excellent open-source tools:

- [scrcpy](https://github.com/Genymobile/scrcpy) by Genymobile — screen mirroring engine
- [Android Debug Bridge (adb)](https://developer.android.com/tools/adb) — device communication

<br>

## License

[Flect Non-Commercial License v1.0](LICENSE) © 2026 [Llewellyn Adonteng Paintsil](https://github.com/Llewellyn500)

**You may** use, modify, and share Flect for personal, educational, and non-commercial open-source projects.

**You may not** sell Flect or use it in paid products or commercial services without written permission. For commercial licensing, contact **Llewellynpaintsil34@gmail.com**.

> Flect builds on [scrcpy](https://github.com/Genymobile/scrcpy) and other third-party tools, which remain under their own licenses.
