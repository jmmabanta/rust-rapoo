# rust-rapoo — Rapoo Mouse Configurator

A lightweight, native desktop app for configuring **Rapoo mice** on **Linux** and **Windows** — no browser required and no background process needed. Every change writes directly to your mouse's onboard memory so your settings persist across reboots and computers.

## Download

Grab the latest build from the **[GitHub Releases](https://github.com/jmmabanta/rust-rapoo/releases/latest)** page:

- **Linux (x86_64 AppImage)**: [rust-rapoo-x86_64.AppImage](https://github.com/jmmabanta/rust-rapoo/releases/latest/download/rust-rapoo-x86_64.AppImage)
- **Windows (x86_64 Portable EXE)**: [rust-rapoo-windows-x86_64.exe](https://github.com/jmmabanta/rust-rapoo/releases/latest/download/rust-rapoo-windows-x86_64.exe)
- **Checksums**: [SHA256SUMS.txt](https://github.com/jmmabanta/rust-rapoo/releases/latest/download/SHA256SUMS.txt)

### Getting Started on Linux

1. Download `rust-rapoo-x86_64.AppImage`.
2. Mark it as executable (right-click → **Properties** → **Permissions** → *Allow executing*, or run `chmod +x rust-rapoo-x86_64.AppImage`) and launch it.
3. On first launch, if Linux blocks access to your mouse, the app will automatically detect your exact mouse model and offer a one-click **Install udev Rule** button (scoped strictly to your mouse) so it can connect right away.

### Getting Started on Windows

1. Download `rust-rapoo-windows-x86_64.exe`.
2. Double-click to run — it is a standalone portable executable with no installer and no extra drivers required.

## Features

- **Direct Onboard Storage**: All settings are saved directly to your mouse's firmware. Close the app when you're done — nothing needs to stay running in the background.
- **Live Battery & Connection Status**: Real-time battery percentage, charging status, wired/2.4 GHz wireless mode detection, and automatic reconnection when plugging or unplugging.
- **Multi-Mouse Support**: If you have more than one Rapoo mouse connected, a device switcher appears automatically so you can pick which mouse to configure.
- **Onboard Profiles & Renaming**: Switch between your mouse's onboard profile slots (1–8 slots depending on model) and rename presets directly in mouse memory.
- **DPI Stages**: Draggable DPI sliders and quick presets matching your mouse's sensor range (up to 60,000 DPI), with independent X/Y DPI where supported.
- **Performance & Sensor Tuning** *(shown based on what your mouse supports)*:
  - Native polling rates (up to `8000 Hz`)
  - **Wireless RF Strategy** (`Adaptive` / `Maximum RF`) & **Communication Protocol** (`Turbo` / `Initial`)
  - **Sensor Rotation** (`-30°` to `+30°` slider)
  - **Lift-Off Distance** (`0.7–1.7 mm` or `1.0–2.0 mm` discrete slider)
  - Motion Sync, Angle Snapping, and Ripple Control
  - Key press & release debounce (`0–32 ms`) and wireless auto-sleep timer (`2–120 min` or Off)
- **Button Mapping**: Remap mouse buttons (including horizontal thumb wheels on MT-series mice) to mouse actions, DPI/profile controls, media keys, keyboard keys/shortcuts, or disable them, with a one-click reset to factory defaults.

## Supported Mice

Supports **93 Rapoo mouse models** from [hub.rapoo.com](https://hub.rapoo.com) across both wired and 2.4 GHz wireless connections:

- **VT Series (Gen 2, V2, Pro, Max, Air Max, Master, Gen-3, SE, RT, ULTRA V2)**: VT0, VT1, VT2, VT3, VT4, VT6, VT7, VT8, VT9, and ESM6xx series
- **MT & Office Series**: MT550L, MT560, MT750 PLUS, MT760-Infinity, MT760M, MT760L, MT770L, M510 Silent

> **Note:** Live hardware testing was performed on a **Rapoo VT3 Gen 2**. Support for all other listed models uses the official settings and ranges from `hub.rapoo.com`.

## Building from Source

If you prefer to build `rust-rapoo` yourself:

- **Linux**: Use the [Dev Container CLI](https://github.com/devcontainers/cli) (`npm install -g @devcontainers/cli`) with `.devcontainer/devcontainer.json` to get the Rust toolchain and required native libraries automatically:

  ```bash
  devcontainer up --workspace-folder .
  devcontainer exec --workspace-folder . cargo build --release
  ./target/release/rust-rapoo
  ```

  *(Run checks/tests with `devcontainer exec --workspace-folder . cargo test`, or build directly with a local Rust toolchain if the native headers from `.devcontainer/devcontainer.json` are installed.)*

- **Windows**: Install the stable Rust MSVC toolchain (`rustup`), run `cargo build --release`, and launch `.\target\release\rust-rapoo.exe`.
