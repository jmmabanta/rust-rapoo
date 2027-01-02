# AGENTS.md

`rust-rapoo` is a cross-platform (Linux & Windows) Rust 2024 + GPUI desktop app that writes settings directly to Rapoo mouse onboard EEPROM over USB HID.

## Environment & Verification

- **Linux dev**: Use `devcontainer` CLI (`@devcontainers/cli`) with `.devcontainer/devcontainer.json` for the Rust toolchain and required native headers (`libhidapi-dev`, `libudev-dev`, Wayland/X11/xkbcommon/Vulkan/fontconfig):
  - Start container: `devcontainer up --workspace-folder .`
  - Run commands inside it: `devcontainer exec --workspace-folder . <command>`
- **Windows dev**: Use the stable Rust MSVC toolchain (`rustup` + Visual Studio C++ Build Tools); no extra native libraries required.
- **Verification** (run before finishing any code change; matches `.github/workflows/release.yml`; on Linux, run via `devcontainer exec --workspace-folder .` when the host lacks Rust/native headers):

```bash
cargo clippy --all-targets -- -D warnings
cargo test
```

## Architecture

- `src/main.rs` — GPUI window bootstrap and read-only `--probe` CLI diagnostic mode.
- `src/protocol/` — Pure, hardware-free layer:
  - `catalog.rs` — 93 Rapoo models (`MouseModelSpec`) across 5 drivers: `Nrf54L`, `Ch584`, `Telink8273`, `Telink8373`, `Telink3228C`.
  - `codec.rs` — HID report framing/decoding and EEPROM payload codecs.
  - `keycodes.rs` — USB HID keyboard and media consumer code tables.
- `src/device/` — Hardware I/O & OS integration:
  - `mod.rs` — `RapooDevice` enumeration, EEPROM read/write/retry, and Windows split-TLC routing.
  - `worker.rs` — Dedicated `rapoo-hid-worker` thread (`DeviceCommand` / `DeviceEvent` via `crossbeam-channel`).
  - `udev.rs` — Linux per-mouse `hidraw` permission detection and rule generation.
- `src/ui/` — GPUI views (`app.rs`, `dpi_view.rs`, `perf_view.rs`, `buttons_view.rs`), custom drag `slider.rs`, `widgets.rs`, `theme.rs`.

## Hardware & Protocol Rules

- **NEVER** trigger live EEPROM writes against hardware unless explicitly requested; run read-only `cargo run -- --probe` only when asked.
- **ALWAYS** add or update unit tests for any change to `src/protocol/` codecs, `catalog.rs`, or HID descriptor/routing logic in `src/device/mod.rs`.
- **Live-test boundary**: Only **Rapoo VT3 Gen 2** is live-hardware tested. Edits to the other 92 models must strictly match `hub.rapoo.com` (AHUB 2.0) specs—never guess PIDs, registers, or ranges.
- **Capability gating**: Gate UI controls and commands on `MouseModelSpec` fields rather than assuming uniform feature support across models.

## Architectural & Platform Invariants

- **NEVER** run HID I/O on the GPUI UI thread; serialize all device I/O through `src/device/worker.rs`.
- **NEVER** introduce a background daemon or tray service; all configuration writes directly to onboard mouse memory.
- **GPUI version pin**: Keep `gpui` and `gpui_platform` pinned to `=0.3.0`. Do not upgrade them or assume newer GPUI/Zed APIs; match existing `src/ui/` patterns.
- **Windows split-TLC HID routing**: On Windows (`hidclass.sys`), vendor Top-Level Collections (`0xFF00:0x000E`, `0x000F`, `0x0002`) expose separate PDO paths, whereas Linux (`hidraw`) shares one handle. Preserve `hid_physical_group_key` grouping and report-descriptor-based Output/Feature/Telemetry routing in `src/device/mod.rs`.
- **Linux udev rules**: **NEVER** install blanket vendor-wide rules. Keep `src/device/udev.rs` scoped strictly to the detected mouse VID:PID(s) and named `70-rapoo-<slug>.rules` (`< 73` so `TAG+="uaccess"` runs before `73-seat-late.rules`).
- **Linux & Windows parity**: Keep both targets building and `clippy -D warnings`-clean. Guard OS-specific code (`udev.rs`, `linux-native` `hidapi` assumptions) with `#[cfg(target_os = ...)]` and avoid target-only lints (e.g. Windows `redundant_clone`).
