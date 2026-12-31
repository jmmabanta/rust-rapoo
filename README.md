# rust-rapoo — Rapoo Mouse Firmware Configurator

A lightweight, native **Rust + GPUI** desktop application for directly configuring **Rapoo mice supported by [hub.rapoo.com](https://hub.rapoo.com)** (**93 models** across wired and 2.4 GHz wireless modes) on **Linux** and **Windows**.

All configuration changes are written directly to the mouse's onboard EEPROM/flash via Rapoo's native USB HID protocols — no OS pointer acceleration tricks, and **no background process required** for settings to persist across disconnects or reboots.

## Supported Mice & Protocol Families

Supports all **93 Rapoo mouse models** from `hub.rapoo.com` (plus a safe generic fallback for unreleased nRF54L mice):

- **`VT_nrf54L` / `LM20RT` (82 models)**: VT0, VT1, VT2, VT3, VT4, VT6, VT7, VT8, VT9 (Gen 2, V2, Pro, Max, Air Max, Master, Gen-3, RT) & ESM6xx series
- **`VT_CH584` (2 models)**: VT1 SE, VT7 SE
- **`Telink8273` (7 models)**: MT550L, MT560, MT750 PLUS, MT760-Infinity, MT760M, MT760L, MT770L
- **`Telink8373` (1 model)**: M510 Silent
- **`Telink3228C` (1 model)**: VT2 ULTRA V2

> **Note:** Live hardware verification was performed on a **Rapoo VT3 Gen 2** (`24AE:1412`). All other models use the exact protocol definitions, registers, and capability limits extracted from `hub.rapoo.com`.

## Features

- **Live Battery & Connection Status**: Real-time battery percentage, charging/discharging/full state, wired/wireless mode detection, and hot-plug / cable-switch auto-reconnection.
- **Automatic Per-Mouse Linux `udev` Setup**: If Linux denies `/dev/hidraw*` access to your connected Rapoo mouse, the app detects your exact model and prompts you to install a minimal `udev` rule scoped **only** to your mouse's VID:PID(s) via `pkexec` (with a copyable terminal fallback).
- **Onboard Profile Switching**: Dynamically displays your mouse's onboard profile slots (1–8 slots with onboard profile names).
- **DPI Stages**: Draggable DPI slider(s) + quick presets matching your sensor's exact range (up to 60,000 DPI) and independent X/Y DPI where supported.
- **Performance & Sensor Tuning** (shown according to model capabilities):
  - Native polling rates (`125–8000 Hz`, `125–1000 Hz`, or `125–500 Hz`)
  - **Wireless RF Strategy** (`Adaptive` vs. `Maximum RF`) & **Communication Protocol Settings** (`Turbo Protocol` vs. `Initial Protocol`)
  - **Sensor Rotation** (`-30°` to `+30°` draggable bipolar slider)
  - **Lift-Off Distance** (`0.7–1.7 mm` or `1.0–2.0 mm` discrete draggable slider)
  - Motion Sync, Angle Snapping (Linear Correction), Ripple Control
  - Key press & release debounce (`0–32 ms`) and wireless auto-sleep presets (`2–120 min` or Off)
- **Button Mapping**: Dynamically adapts to each model's 8–11 programmable buttons (including horizontal thumb wheels on MT-series mice), supporting Mouse actions, DPI/Device functions, Media keys, Keyboard keys/shortcuts, Disable, and Restore Defaults (with Left-Click safety lock).

## Releases (Linux AppImage & Windows Portable EXE)

Pushing a version tag (e.g. `git tag v0.1.0 && git push origin v0.1.0`) triggers [.github/workflows/release.yml](.github/workflows/release.yml), which builds and publishes:
- **Linux**: `rust-rapoo-x86_64.AppImage`
- **Windows**: `rust-rapoo-windows-x86_64.exe` (single-file portable executable, no installer)
- **Checksums**: `SHA256SUMS.txt`

You can also package the Linux AppImage locally after `cargo build --release`:
```bash
./scripts/build-appimage.sh
./dist/rust-rapoo-x86_64.AppImage
```

## Linux Setup

1. Build using the included **Dev Container** (`.devcontainer/devcontainer.json`, based on `mcr.microsoft.com/devcontainers/rust:latest`) or directly on a host with Rust installed:
   ```bash
   cargo build --release
   ```
2. Launch the compiled native binary on your host:
   ```bash
   ./target/release/rust-rapoo
   ```
   If your user does not yet have `hidraw` permissions for your mouse, the app will automatically detect your mouse model and prompt to install a per-mouse `udev` rule.
3. Optional read-only hardware diagnostic probe:
   ```bash
   ./target/release/rust-rapoo --probe
   ```

## Windows Setup

Install the stable Rust MSVC toolchain (`rustup`), then build and run normally — `hidapi` uses the native Win32 HID API (no Zadig / WinUSB driver replacement needed):

```powershell
cargo build --release
.\target\release\rust-rapoo.exe
```
