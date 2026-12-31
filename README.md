# rust-rapoo — Rapoo VT3 Gen 2 Firmware Configurator

A lightweight, native **Rust + GPUI** desktop application for directly configuring the **Rapoo VT3 Gen 2** mouse firmware on **Linux** and **Windows**, supporting both **2.4 GHz wireless** (`24AE:1412`) and **wired USB-C** (`24AE:4612`) modes.

All configuration changes are written directly to the mouse's onboard EEPROM/flash via Rapoo's native `VT_nrf54L` USB HID protocol — no OS pointer acceleration tricks, and **no background process required** for settings to persist across disconnects or reboots.

## Features

- **Live Battery & Connection Status**: Real-time battery percentage, charging/discharging/full state, wired/wireless mode detection, and hot-plug / cable-switch auto-reconnection.
- **Onboard Profile Switching**: Switch between onboard profile slots `P1`–`P8`.
- **DPI Stages (PAW3398)**: Configure 1–7 active stages (`50–26,000 DPI` in `50 DPI` hardware steps) via a draggable slider and quick presets, switch active stage immediately, and toggle independent X/Y DPI.
- **Performance & Sensor Tuning**:
  - Native polling rates: `125`, `250`, `500`, `1000`, `2000`, `4000`, `8000 Hz`
  - **Wireless RF Strategy** (`Adaptive` vs. `Maximum RF`) & **Communication Protocol Settings** (`Turbo Protocol` vs. `Initial Protocol`)
  - **Sensor Rotation** (`-30°` to `+30°` draggable bipolar slider)
  - **Lift-Off Distance** (`1.0 mm` – `2.0 mm` discrete `0.1 mm` draggable slider)
  - Motion Sync, Angle Snapping (Linear Correction), Ripple Control
  - Key press & release debounce (`0–32 ms`)
  - Wireless auto-sleep timer (`2–120 min` presets or Off)
- **Button Mapping (10 Programmable Buttons)**: Remap Left, Right, Middle, Forward, Back, DPI+, DPI-, Scroll Up, Scroll Down, and Bottom DIY to Mouse actions, DPI/Device functions, Media keys, Keyboard keys/shortcuts, Disable, or Restore Defaults (with Left-Click safety lock).

## Linux Setup

1. Install udev rules for non-root HID access:
   ```bash
   sudo cp 99-rapoo-vt3.rules /etc/udev/rules.d/
   sudo udevadm control --reload-rules && sudo udevadm trigger
   ```
   Unplug and replug the wireless receiver / cable once after applying.

2. Build & run using the included **Dev Container** (`.devcontainer/devcontainer.json`, based on `mcr.microsoft.com/devcontainers/rust:latest`) or directly on a host with Rust installed:
   ```bash
   # Inside the devcontainer (VS Code / Dev Containers CLI / Podman):
   cargo build --release
   ```
   Then launch the compiled native binary on your host:
   ```bash
   ./target/release/rust-rapoo
   ```

3. Read-only hardware diagnostic probe:
   ```bash
   ./target/release/rust-rapoo --probe
   ```

## Windows Setup

Install the stable Rust MSVC toolchain (`rustup`), then build and run normally — `hidapi` uses the native Win32 HID API (no Zadig / WinUSB driver replacement needed):

```powershell
cargo build --release
.\target\release\rust-rapoo.exe
```
