pub mod worker;

use std::thread;
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice, HidError};
use log::{debug, info, warn};
use thiserror::Error;

use crate::protocol::codec::{
    FeatureAck, ProtocolError, build_read_eeprom_report, build_write_eeprom_report,
    decode_button_action, decode_dpi_stages, decode_linear_ripple, decode_profile_name,
    decode_telemetry_report, encode_button_action, encode_linear_ripple, parse_feature_ack_payload,
};
use crate::protocol::{
    ADDR_CONFIG_CURRENT, ADDR_RF_PROTOCOL, ButtonAction, CommProtocol, ConnectionMode,
    DEBOUNCE_MAX_MS, DPI_MAX_STAGES, DeviceSnapshot, DpiConfig, FEATURE_ACK_REPORT_LEN,
    PROFILE_SLOT_COUNT, PerformanceConfig, PhysicalButton, PollingRate, ProfileSlotInfo, RAPOO_VID,
    REPORT_ID_FEATURE_ACK, RfStrategy, SENSOR_ANGLE_MAX, SENSOR_ANGLE_MIN, SLEEP_TIME_MAX_MIN,
    SLEEP_TIME_MIN_MIN, SLEEP_TIME_OFF, TELEMETRY_REPORT_LEN, TelemetrySnapshot,
    VENDOR_USAGE_CONFIG, VENDOR_USAGE_PAGE, VT3_GEN2_PID_WIRED, VT3_GEN2_PID_WIRELESS, addr_button,
    addr_config_name, addr_debounce_press, addr_debounce_release, addr_dpi_cur,
    addr_dpi_enable_gear, addr_dpi_x_list, addr_dpi_y_list, addr_linear_ripple, addr_motion_sync,
    addr_polling_rate, addr_rf_strategy, addr_sensor_angle, addr_silent_height, addr_sleep_time,
    clamp_dpi,
};

const MAX_RETRIES: usize = 6;
const BUSY_BACKOFF_MS: u64 = 80;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Error)]
pub enum DeviceError {
    #[error("Rapoo VT3 Gen 2 not found (wired 24AE:4612 or wireless 24AE:1412)")]
    NotFound,
    #[error("HID permission denied — install 99-rapoo-vt3.rules udev rule on Linux: {0}")]
    PermissionDenied(String),
    #[error("HID I/O error: {0}")]
    Hid(#[from] HidError),
    #[error("protocol error: {0}")]
    Protocol(#[from] ProtocolError),
    #[error("firmware command timed out waiting for ACK")]
    Timeout,
}

/// Active connection to a Rapoo VT3 Gen 2 mouse over its vendor HID interface (`0xFF00:0x0002`).
pub struct Vt3Device {
    device: HidDevice,
    mode: ConnectionMode,
    pid: u16,
    path: String,
}

impl Vt3Device {
    /// Discover and open a connected Rapoo VT3 Gen 2 (wired preferred over wireless if both present).
    pub fn open(api: &mut HidApi) -> Result<Self, DeviceError> {
        api.refresh_devices()?;

        // Collect all candidate interfaces for VT3 Gen 2 (wired or wireless).
        let mut candidates: Vec<_> = api
            .device_list()
            .filter(|info| {
                info.vendor_id() == RAPOO_VID && ConnectionMode::from_pid(info.product_id()).is_some()
            })
            .collect();

        if candidates.is_empty() {
            return Err(DeviceError::NotFound);
        }

        // Score candidates:
        // 1. Wired (0x4612) preferred over Wireless (0x1412) if cable is plugged in while dongle stays attached.
        // 2. Exact match on Usage Page 0xFF00 & Usage 0x0002 (required on Windows, ideal on Linux).
        // 3. Fallback to USB interface 1 (hidraw6 on Linux where usage_page may be 0 on older hidapi).
        candidates.sort_by_key(|info| {
            let mode_rank = if info.product_id() == VT3_GEN2_PID_WIRED {
                0
            } else {
                1
            };
            let usage_rank = if info.usage_page() == VENDOR_USAGE_PAGE
                && info.usage() == VENDOR_USAGE_CONFIG
            {
                0
            } else if info.interface_number() == 1 {
                1
            } else {
                2
            };
            (mode_rank, usage_rank)
        });

        let selected = candidates
            .into_iter()
            .find(|info| {
                (info.usage_page() == VENDOR_USAGE_PAGE && info.usage() == VENDOR_USAGE_CONFIG)
                    || info.interface_number() == 1
            })
            .ok_or(DeviceError::NotFound)?;

        let pid = selected.product_id();
        let mode = ConnectionMode::from_pid(pid).ok_or(DeviceError::NotFound)?;
        let path = selected.path().to_string_lossy().into_owned();

        let device = selected.open_device(api).map_err(|err| {
            let msg = err.to_string();
            if msg.to_lowercase().contains("permission") || msg.contains("EACCES") {
                DeviceError::PermissionDenied(msg)
            } else {
                DeviceError::Hid(err)
            }
        })?;

        info!(
            "Opened Rapoo VT3 Gen 2 ({:?}, PID=0x{:04X}, path={}, usage={:04X}:{:04X}, iface={})",
            mode,
            pid,
            path,
            selected.usage_page(),
            selected.usage(),
            selected.interface_number()
        );

        Ok(Self {
            device,
            mode,
            pid,
            path,
        })
    }

    pub fn mode(&self) -> ConnectionMode {
        self.mode
    }

    pub fn pid(&self) -> u16 {
        self.pid
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// Check whether a wired VT3 Gen 2 (`0x4612`) is currently enumerated.
    pub fn is_wired_present(api: &mut HidApi) -> bool {
        if api.refresh_devices().is_err() {
            return false;
        }
        api.device_list().any(|info| {
            info.vendor_id() == RAPOO_VID && info.product_id() == VT3_GEN2_PID_WIRED
        })
    }

    /// Check whether our currently connected PID is still present in USB enumeration.
    pub fn is_pid_present(api: &mut HidApi, pid: u16) -> bool {
        if api.refresh_devices().is_err() {
            return false;
        }
        api.device_list()
            .any(|info| info.vendor_id() == RAPOO_VID && info.product_id() == pid)
    }

    /// Execute a raw Output Report `0x06` command and poll Feature Report `0x08` until ACK.
    fn send_and_wait(&self, report: &[u8], expected_data_len: usize) -> Result<Vec<u8>, DeviceError> {
        self.device.write(report)?;

        let started = Instant::now();
        let mut last_err: Option<DeviceError> = None;

        for attempt in 0..MAX_RETRIES {
            if started.elapsed() > COMMAND_TIMEOUT {
                return Err(DeviceError::Timeout);
            }
            thread::sleep(Duration::from_millis(self.mode.poll_delay_ms()));

            let mut buf = [0u8; FEATURE_ACK_REPORT_LEN];
            buf[0] = REPORT_ID_FEATURE_ACK;

            match self.device.get_feature_report(&mut buf) {
                Ok(n) if n > 0 => {
                    // hidapi keeps Report ID 0x08 in buf[0] on both Linux hidraw and Windows.
                    let payload = if buf[0] == REPORT_ID_FEATURE_ACK && n > 1 {
                        &buf[1..n]
                    } else {
                        &buf[..n]
                    };

                    match parse_feature_ack_payload(payload, expected_data_len) {
                        Ok(FeatureAck::Ok(data)) => return Ok(data.to_vec()),
                        Ok(FeatureAck::Busy) => {
                            debug!("Firmware busy ACK (attempt {}), backing off", attempt + 1);
                            thread::sleep(Duration::from_millis(BUSY_BACKOFF_MS));
                        }
                        Err(err) => {
                            warn!("Feature report ACK parse error (attempt {}): {}", attempt + 1, err);
                            last_err = Some(DeviceError::Protocol(err));
                            thread::sleep(Duration::from_millis(BUSY_BACKOFF_MS));
                        }
                    }
                }
                Ok(_) => {
                    last_err = Some(DeviceError::Timeout);
                    thread::sleep(Duration::from_millis(BUSY_BACKOFF_MS));
                }
                Err(err) => {
                    warn!("get_feature_report error (attempt {}): {}", attempt + 1, err);
                    last_err = Some(DeviceError::Hid(err));
                    thread::sleep(Duration::from_millis(BUSY_BACKOFF_MS));
                }
            }
        }

        Err(last_err.unwrap_or(DeviceError::Timeout))
    }

    /// Read `length` bytes from onboard mouse EEPROM at `addr`.
    pub fn read_eeprom(&self, addr: u32, length: u8) -> Result<Vec<u8>, DeviceError> {
        let cmd = build_read_eeprom_report(self.mode, addr, length)?;
        self.send_and_wait(&cmd, length as usize)
    }

    /// Write `data` directly to onboard mouse EEPROM at `addr`.
    pub fn write_eeprom(&self, addr: u32, data: &[u8]) -> Result<(), DeviceError> {
        let cmd = build_write_eeprom_report(self.mode, addr, data)?;
        self.send_and_wait(&cmd, 0)?;
        Ok(())
    }

    /// Poll for a passive Report ID `0x07` telemetry packet with timeout (milliseconds).
    pub fn poll_telemetry(&self, timeout_ms: i32) -> Result<Option<TelemetrySnapshot>, DeviceError> {
        let mut buf = [0u8; 64];
        let n = self.device.read_timeout(&mut buf, timeout_ms)?;
        if n == 0 {
            return Ok(None);
        }
        if n >= TELEMETRY_REPORT_LEN {
            debug!("HID IN report ({}B): {:02X?}", n, &buf[..n.min(20)]);
        }
        Ok(decode_telemetry_report(&buf[..n]))
    }

    // -------------------------------------------------------------------------
    // Onboard Profiles (Slots 0..7)
    // -------------------------------------------------------------------------

    pub fn read_active_profile(&self) -> Result<u8, DeviceError> {
        let data = self.read_eeprom(ADDR_CONFIG_CURRENT, 1)?;
        Ok(data[0].min((PROFILE_SLOT_COUNT - 1) as u8))
    }

    pub fn set_active_profile(&self, slot: u8) -> Result<(), DeviceError> {
        let s = slot.min((PROFILE_SLOT_COUNT - 1) as u8);
        // AHUB writes [slot, slot] to ADDR_CONFIG_CURRENT.
        self.write_eeprom(ADDR_CONFIG_CURRENT, &[s, s])
    }

    pub fn read_profiles(&self) -> Result<Vec<ProfileSlotInfo>, DeviceError> {
        let mut profiles = Vec::with_capacity(PROFILE_SLOT_COUNT);
        for slot in 0..PROFILE_SLOT_COUNT as u8 {
            let raw = self.read_eeprom(addr_config_name(slot), 16)?;
            profiles.push(ProfileSlotInfo {
                index: slot,
                name: decode_profile_name(&raw, slot),
            });
        }
        Ok(profiles)
    }

    // -------------------------------------------------------------------------
    // DPI Configuration
    // -------------------------------------------------------------------------

    pub fn read_dpi_config(&self, slot: u8) -> Result<DpiConfig, DeviceError> {
        let x_bytes = self.read_eeprom(addr_dpi_x_list(slot), (DPI_MAX_STAGES * 2) as u8)?;
        let y_bytes = self.read_eeprom(addr_dpi_y_list(slot), (DPI_MAX_STAGES * 2) as u8)?;
        let enable_raw = self.read_eeprom(addr_dpi_enable_gear(slot), 1)?;
        let cur_raw = self.read_eeprom(addr_dpi_cur(slot), 1)?;

        let stages = decode_dpi_stages(&x_bytes, &y_bytes);
        let enabled_count = (enable_raw[0].saturating_add(1)).clamp(1, DPI_MAX_STAGES as u8);
        let active_stage = cur_raw[0].min(enabled_count - 1);

        Ok(DpiConfig {
            stages,
            enabled_count,
            active_stage,
        })
    }

    pub fn write_dpi_stage(
        &self,
        slot: u8,
        stage_index: u8,
        x: u16,
        y: u16,
    ) -> Result<(), DeviceError> {
        let idx = (stage_index as usize).min(DPI_MAX_STAGES - 1) as u32;
        let x_clamped = clamp_dpi(x);
        let y_clamped = clamp_dpi(y);
        self.write_eeprom(addr_dpi_x_list(slot) + idx * 2, &x_clamped.to_le_bytes())?;
        self.write_eeprom(addr_dpi_y_list(slot) + idx * 2, &y_clamped.to_le_bytes())?;
        Ok(())
    }

    pub fn write_active_dpi_stage(&self, slot: u8, stage_index: u8) -> Result<(), DeviceError> {
        let idx = stage_index.min((DPI_MAX_STAGES - 1) as u8);
        self.write_eeprom(addr_dpi_cur(slot), &[idx])
    }

    pub fn write_enabled_dpi_count(&self, slot: u8, count: u8) -> Result<(), DeviceError> {
        let c = count.clamp(1, DPI_MAX_STAGES as u8);
        self.write_eeprom(addr_dpi_enable_gear(slot), &[c - 1])
    }

    // -------------------------------------------------------------------------
    // Performance, Polling Rate, Sensor Rotation & Hardware Toggles
    // -------------------------------------------------------------------------

    pub fn read_performance_config(&self, slot: u8) -> Result<PerformanceConfig, DeviceError> {
        // Global communication protocol register (`0x0060`): 0 = Turbo, 2 = Initial.
        // Fall back gracefully if a wired-mode firmware doesn't answer the wireless protocol register.
        let comm_protocol = self
            .read_eeprom(ADDR_RF_PROTOCOL, 1)
            .ok()
            .and_then(|b| b.first().copied())
            .map(CommProtocol::from_protocol)
            .unwrap_or(CommProtocol::Turbo);
        // Block 1 (8 bytes starting at +640):
        // +0: reportRate, +1: keyScanRate, +4: silentHeight (LOD), +5: motionSync
        let blk1 = self.read_eeprom(addr_polling_rate(slot), 8)?;
        // Block 2 (6 bytes starting at +704):
        // +0: pressDebounce, +1: releaseDebounce, +2: sleepTime, +3: linear|ripple, +4: sensorAngle(i8), +5: glass
        let blk2 = self.read_eeprom(addr_debounce_press(slot), 6)?;
        // Block 3 (+728): rfBoostSwitch (0 = Adaptive, 1 = Max RF)
        let rf_strategy = self
            .read_eeprom(addr_rf_strategy(slot), 1)
            .ok()
            .and_then(|b| b.first().copied())
            .map(RfStrategy::from_protocol)
            .unwrap_or(RfStrategy::Adaptive);

        let polling_rate = PollingRate::from_protocol(blk1[0]).unwrap_or(PollingRate::Hz1000);
        let lod_step = blk1[4].clamp(1, 11);
        let motion_sync = blk1[5] != 0;

        let debounce_press_ms = blk2[0].min(DEBOUNCE_MAX_MS);
        let debounce_release_ms = blk2[1].min(DEBOUNCE_MAX_MS);
        let sleep_time_min = blk2[2];
        let (angle_snapping, ripple_control) = decode_linear_ripple(blk2[3]);
        let sensor_angle = (blk2[4] as i8).clamp(SENSOR_ANGLE_MIN, SENSOR_ANGLE_MAX);

        Ok(PerformanceConfig {
            polling_rate,
            rf_strategy,
            comm_protocol,
            lod_step,
            motion_sync,
            angle_snapping,
            ripple_control,
            sensor_angle,
            debounce_press_ms,
            debounce_release_ms,
            sleep_time_min,
        })
    }

    pub fn write_polling_rate(&self, slot: u8, rate: PollingRate) -> Result<(), DeviceError> {
        self.write_eeprom(addr_polling_rate(slot), &[rate.to_protocol()])
    }

    pub fn write_rf_strategy(&self, slot: u8, strategy: RfStrategy) -> Result<(), DeviceError> {
        self.write_eeprom(addr_rf_strategy(slot), &[strategy.to_protocol()])
    }

    pub fn write_comm_protocol(&self, protocol: CommProtocol) -> Result<(), DeviceError> {
        self.write_eeprom(ADDR_RF_PROTOCOL, &[protocol.to_protocol()])
    }

    pub fn write_lod_step(&self, slot: u8, lod_step: u8) -> Result<(), DeviceError> {
        self.write_eeprom(addr_silent_height(slot), &[lod_step.clamp(1, 11)])
    }

    pub fn write_motion_sync(&self, slot: u8, enabled: bool) -> Result<(), DeviceError> {
        self.write_eeprom(addr_motion_sync(slot), &[u8::from(enabled)])
    }

    pub fn write_linear_ripple(
        &self,
        slot: u8,
        angle_snapping: bool,
        ripple_control: bool,
    ) -> Result<(), DeviceError> {
        let byte = encode_linear_ripple(angle_snapping, ripple_control);
        self.write_eeprom(addr_linear_ripple(slot), &[byte])
    }

    pub fn write_sensor_angle(&self, slot: u8, angle: i8) -> Result<(), DeviceError> {
        let clamped = angle.clamp(SENSOR_ANGLE_MIN, SENSOR_ANGLE_MAX);
        self.write_eeprom(addr_sensor_angle(slot), &[clamped as u8])
    }

    pub fn write_debounce_press(&self, slot: u8, ms: u8) -> Result<(), DeviceError> {
        self.write_eeprom(addr_debounce_press(slot), &[ms.min(DEBOUNCE_MAX_MS)])
    }

    pub fn write_debounce_release(&self, slot: u8, ms: u8) -> Result<(), DeviceError> {
        self.write_eeprom(addr_debounce_release(slot), &[ms.min(DEBOUNCE_MAX_MS)])
    }

    pub fn write_sleep_time(&self, slot: u8, minutes: u8) -> Result<(), DeviceError> {
        let value = if minutes == SLEEP_TIME_OFF {
            SLEEP_TIME_OFF
        } else {
            minutes.clamp(SLEEP_TIME_MIN_MIN, SLEEP_TIME_MAX_MIN)
        };
        self.write_eeprom(addr_sleep_time(slot), &[value])
    }

    // -------------------------------------------------------------------------
    // Button Mapping
    // -------------------------------------------------------------------------

    pub fn read_button_map(
        &self,
        slot: u8,
    ) -> Result<[(PhysicalButton, ButtonAction); 10], DeviceError> {
        let mut out = [(PhysicalButton::Left, ButtonAction::Default); 10];
        for (i, button) in PhysicalButton::ALL.iter().enumerate() {
            let idx = button.hardware_index();
            let raw = self.read_eeprom(addr_button(slot, idx), 4)?;
            let bytes = [raw[0], raw[1], raw[2], raw[3]];
            out[i] = (*button, decode_button_action(bytes, idx));
        }
        Ok(out)
    }

    pub fn write_button_action(
        &self,
        slot: u8,
        button: PhysicalButton,
        action: ButtonAction,
    ) -> Result<(), DeviceError> {
        let idx = button.hardware_index();
        let bytes = encode_button_action(action, idx);
        self.write_eeprom(addr_button(slot, idx), &bytes)
    }

    pub fn reset_all_buttons(&self, slot: u8) -> Result<(), DeviceError> {
        for button in PhysicalButton::ALL {
            self.write_button_action(slot, button, button.default_action())?;
        }
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Full Snapshot Read
    // -------------------------------------------------------------------------

    pub fn read_full_snapshot(
        &self,
        telemetry: Option<TelemetrySnapshot>,
    ) -> Result<DeviceSnapshot, DeviceError> {
        let active_profile = self.read_active_profile()?;
        let profiles = self.read_profiles()?;
        let dpi = self.read_dpi_config(active_profile)?;
        let performance = self.read_performance_config(active_profile)?;
        let buttons = self.read_button_map(active_profile)?;

        Ok(DeviceSnapshot {
            connection_mode: self.mode,
            active_profile,
            profiles,
            dpi,
            performance,
            buttons,
            telemetry,
        })
    }
}

/// Read-only diagnostic probe for `--probe` CLI verification.
pub fn run_cli_probe() -> Result<(), DeviceError> {
    let mut api = HidApi::new()?;
    println!("Scanning for Rapoo VT3 Gen 2 (VID=0x{:04X}, PIDs=0x{:04X}/0x{:04X})...",
        RAPOO_VID, VT3_GEN2_PID_WIRELESS, VT3_GEN2_PID_WIRED);

    let dev = Vt3Device::open(&mut api)?;
    println!(
        "Connected: {} (PID 0x{:04X}, path: {})",
        dev.mode().label(),
        dev.pid(),
        dev.path()
    );

    let snap = dev.read_full_snapshot(None)?;
    println!("\nActive Profile: Slot {} ({})", snap.active_profile + 1, snap.profiles[snap.active_profile as usize].name);
    println!("Profiles:");
    for p in &snap.profiles {
        let marker = if p.index == snap.active_profile { "*" } else { " " };
        println!("  [{}] Slot {}: {}", marker, p.index + 1, p.name);
    }

    println!("\nDPI Stages (enabled: {}, active: Stage {}):", snap.dpi.enabled_count, snap.dpi.active_stage + 1);
    for (i, st) in snap.dpi.stages.iter().enumerate() {
        let active = if i as u8 == snap.dpi.active_stage { "<-- active" } else { "" };
        let enabled = if (i as u8) < snap.dpi.enabled_count { "ON " } else { "OFF" };
        println!("  Stage {} [{}]: X={} Y={} {}", i + 1, enabled, st.x, st.y, active);
    }

    let perf = snap.performance;
    println!("\nPerformance & Sensor:");
    println!("  Polling Rate:     {}", perf.polling_rate);
    println!("  RF Strategy:      {}", perf.rf_strategy.label());
    println!("  Comm Protocol:    {}", perf.comm_protocol.label());
    println!("  Lift-Off Dist:    {:.1} mm (step {})", perf.lod_mm(), perf.lod_step);
    println!("  Sensor Rotation:  {} deg", perf.sensor_angle);
    println!("  Motion Sync:      {}", perf.motion_sync);
    println!("  Angle Snapping:   {}", perf.angle_snapping);
    println!("  Ripple Control:   {}", perf.ripple_control);
    println!("  Debounce Press:   {} ms", perf.debounce_press_ms);
    println!("  Debounce Release: {} ms", perf.debounce_release_ms);
    if perf.sleep_time_min == SLEEP_TIME_OFF {
        println!("  Sleep Timer:      Off");
    } else {
        println!("  Sleep Timer:      {} min", perf.sleep_time_min);
    }

    println!("\nButton Mappings:");
    for (btn, act) in &snap.buttons {
        println!("  {:14} (idx {:2}): {}", btn.label(), btn.hardware_index(), act.display_label());
    }

    println!("\nWaiting up to 4 seconds for passive telemetry (Report ID 0x07)...");
    let start = Instant::now();
    let mut got_telemetry = false;
    while start.elapsed() < Duration::from_secs(4) {
        if let Some(t) = dev.poll_telemetry(250)? {
            println!(
                "Telemetry: Battery {}% ({}) | Active DPI Stage {} ({}x{}) | Polling {:?} | RF Connected {:?}",
                t.battery_percent,
                t.battery_status.label(),
                t.active_dpi_stage + 1,
                t.active_x_dpi,
                t.active_y_dpi,
                t.polling_rate,
                t.rf_connected
            );
            got_telemetry = true;
            break;
        }
    }
    if !got_telemetry {
        println!("No passive 0x07 packet arrived in 4s (move mouse or press DPI button to trigger).");
    }

    Ok(())
}
