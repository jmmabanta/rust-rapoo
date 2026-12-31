pub mod udev;
pub mod worker;

use std::ffi::CString;
use std::thread;
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice, HidError};
use log::{debug, info, warn};
use thiserror::Error;

use crate::device::udev::{PermissionBlockedDevice, detect_permission_blocked_mouse};
use crate::protocol::catalog::{
    DriverKind, GENERIC_NRF54L_SPEC, MouseModelSpec, lookup_by_vid_pid,
};
use crate::protocol::codec::{
    FeatureAck, ProtocolError, TELINK_BA_REPORT_LEN, VISION_AP_REPORT_ID,
    build_read_eeprom_report, build_telink_ba_read, build_telink_ba_write, build_vision_ap_report,
    build_write_eeprom_report, decode_button_action, decode_dpi_stages_for, decode_linear_ripple,
    decode_profile_name, decode_telemetry_report, decode_telink_8273_telemetry,
    decode_telink_8373_telemetry, encode_button_action, encode_linear_ripple,
    encode_profile_name, parse_feature_ack_payload, vision_ap_checksum,
};
use crate::protocol::{
    ADDR_CONFIG_CURRENT, ADDR_RF_PROTOCOL, BatteryStatus, ButtonAction, CommProtocol,
    ConnectionMode, DEBOUNCE_MAX_MS, DPI_MAX_STAGES, DeviceSnapshot, DiyAction, DpiAction,
    DpiConfig, DpiStage, FEATURE_ACK_REPORT_LEN, MouseButtonMask, PerformanceConfig,
    PhysicalButton, PollingRate, ProfileSlotInfo, RAPOO_VID, REPORT_ID_FEATURE_ACK, RfStrategy,
    SENSOR_ANGLE_MAX, SENSOR_ANGLE_MIN, SLEEP_TIME_MAX_MIN, SLEEP_TIME_MIN_MIN, SLEEP_TIME_OFF,
    SpecialAction, TELEMETRY_REPORT_LEN, TelemetrySnapshot, VENDOR_USAGE_CONFIG, VENDOR_USAGE_PAGE,
    WheelDirection, clamp_dpi_for,
};

const MAX_RETRIES: usize = 6;
const BUSY_BACKOFF_MS: u64 = 80;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Error)]
pub enum DeviceError {
    #[error("No supported Rapoo mouse found")]
    NotFound,
    #[error("HID permission denied for Rapoo {} ({})", .0.model_name, .0.pid_summary())]
    PermissionBlocked(Box<PermissionBlockedDevice>),
    #[error("HID I/O error: {0}")]
    Hid(#[from] HidError),
    #[error("protocol error: {0}")]
    Protocol(#[from] ProtocolError),
    #[error("firmware command timed out waiting for ACK")]
    Timeout,
    #[error("unsupported setting for this mouse model: {0}")]
    Unsupported(&'static str),
}

/// Register offset layout for Report `0x06`/`0x08`/`0x07` mice (`Nrf54L` and `Ch584`).
#[derive(Debug, Clone, Copy)]
struct Eeprom06Layout {
    slot_stride: u32,
    slot_count: u8,
    polling_rate_off: u32,
    lod_off: u32,
    motion_sync_off: u32,
    dpi_x_off: u32,
    dpi_enable_off: u32,
    dpi_cur_off: u32,
    debounce_press_off: u32,
    debounce_release_off: u32,
    sleep_time_off: u32,
    linear_ripple_off: u32,
    sensor_angle_off: u32,
    dpi_y_off: u32,
    rf_strategy_off: u32,
    config_name_off: u32,
    ch584_polling_codes: bool,
}

impl Eeprom06Layout {
    const NRF54L: Self = Self {
        slot_stride: 1024,
        slot_count: 8,
        polling_rate_off: 640,
        lod_off: 644,
        motion_sync_off: 645,
        dpi_x_off: 648,
        dpi_enable_off: 662,
        dpi_cur_off: 664,
        debounce_press_off: 704,
        debounce_release_off: 705,
        sleep_time_off: 706,
        linear_ripple_off: 707,
        sensor_angle_off: 708,
        dpi_y_off: 712,
        rf_strategy_off: 728,
        config_name_off: 1004,
        ch584_polling_codes: false,
    };

    const CH584: Self = Self {
        slot_stride: 256,
        slot_count: 4,
        polling_rate_off: 64,
        lod_off: 68,
        motion_sync_off: 69,
        dpi_x_off: 72,
        dpi_enable_off: 86,
        dpi_cur_off: 88,
        debounce_press_off: 128,
        debounce_release_off: 129,
        sleep_time_off: 130,
        linear_ripple_off: 131,
        sensor_angle_off: 132,
        dpi_y_off: 136,
        rf_strategy_off: 152,
        config_name_off: 236,
        ch584_polling_codes: true,
    };

    const fn base(self, slot: u8) -> u32 {
        let clamped = if slot >= self.slot_count { 0 } else { slot as u32 };
        1536 + clamped * self.slot_stride
    }
}

/// A connected Rapoo mouse interface discovered during USB/HID enumeration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedDevice {
    pub path: String,
    pub spec: &'static MouseModelSpec,
    pub mode: ConnectionMode,
    pub pid: u16,
    pub is_known: bool,
}

impl DetectedDevice {
    /// Produce concise, disambiguated display labels for a list of detected mice.
    pub fn display_labels(devices: &[Self]) -> Vec<String> {
        let mut counts: std::collections::HashMap<(&'static str, ConnectionMode), usize> =
            std::collections::HashMap::new();
        for d in devices {
            *counts.entry((d.spec.model, d.mode)).or_insert(0) += 1;
        }
        let mut model_counts: std::collections::HashMap<&'static str, usize> =
            std::collections::HashMap::new();
        for d in devices {
            *model_counts.entry(d.spec.model).or_insert(0) += 1;
        }

        let mut seen: std::collections::HashMap<(&'static str, ConnectionMode), usize> =
            std::collections::HashMap::new();
        devices
            .iter()
            .map(|d| {
                let mode_short = match d.mode {
                    ConnectionMode::Wired => "Wired",
                    ConnectionMode::Wireless => "2.4G",
                };
                let same_model_and_mode = counts[&(d.spec.model, d.mode)];
                let same_model = model_counts[&d.spec.model];
                if same_model_and_mode > 1 {
                    let n = seen.entry((d.spec.model, d.mode)).or_insert(0);
                    *n += 1;
                    format!("Rapoo {} ({} #{})", d.spec.model, mode_short, *n)
                } else if same_model > 1 {
                    format!("Rapoo {} ({})", d.spec.model, mode_short)
                } else {
                    format!("Rapoo {} · {}", d.spec.model, mode_short)
                }
            })
            .collect()
    }
}

/// Active connection to any supported Rapoo mouse across all 5 `hub.rapoo.com` protocol families.
pub struct RapooDevice {
    device: HidDevice,
    spec: &'static MouseModelSpec,
    mode: ConnectionMode,
    pid: u16,
    path: String,
}

impl RapooDevice {
    /// Enumerate all connected supported Rapoo mice (sorted: known first, wired first, then model & path).
    pub fn enumerate(api: &mut HidApi) -> Result<Vec<DetectedDevice>, DeviceError> {
        api.refresh_devices()?;

        struct RawCandidate {
            dev: DetectedDevice,
            usage_rank: u8,
        }

        let mut by_path: std::collections::HashMap<String, RawCandidate> =
            std::collections::HashMap::new();

        for info in api.device_list() {
            if info.vendor_id() != RAPOO_VID {
                continue;
            }
            let pid = info.product_id();
            let path = info.path().to_string_lossy().into_owned();

            let matched = if let Some((spec, mode)) = lookup_by_vid_pid(RAPOO_VID, pid) {
                let usage_rank =
                    if info.usage_page() == spec.usage_page && info.usage() == spec.usage {
                        0
                    } else if info.usage_page() == 0 && info.interface_number() == 1 {
                        1
                    } else {
                        continue;
                    };
                Some((spec, mode, true, usage_rank))
            } else if info.usage_page() == VENDOR_USAGE_PAGE && info.usage() == VENDOR_USAGE_CONFIG
            {
                let mode = if pid >= 0x4000 {
                    ConnectionMode::Wired
                } else {
                    ConnectionMode::Wireless
                };
                Some((&GENERIC_NRF54L_SPEC, mode, false, 2))
            } else {
                None
            };

            if let Some((spec, mode, is_known, usage_rank)) = matched {
                let replace = by_path
                    .get(&path)
                    .is_none_or(|existing| usage_rank < existing.usage_rank);
                if replace {
                    by_path.insert(
                        path.clone(),
                        RawCandidate {
                            dev: DetectedDevice {
                                path,
                                spec,
                                mode,
                                pid,
                                is_known,
                            },
                            usage_rank,
                        },
                    );
                }
            }
        }

        let mut devices: Vec<RawCandidate> = by_path.into_values().collect();
        devices.sort_by(|a, b| {
            let ka = (!a.dev.is_known, a.dev.mode != ConnectionMode::Wired, a.usage_rank);
            let kb = (!b.dev.is_known, b.dev.mode != ConnectionMode::Wired, b.usage_rank);
            ka.cmp(&kb)
                .then_with(|| a.dev.spec.model.cmp(b.dev.spec.model))
                .then_with(|| a.dev.path.cmp(&b.dev.path))
        });

        Ok(devices.into_iter().map(|c| c.dev).collect())
    }

    /// Discover and open a connected Rapoo mouse (preferring `preferred_path` if still attached).
    pub fn open_preferred(
        api: &mut HidApi,
        preferred_path: Option<&str>,
    ) -> Result<(Self, Vec<DetectedDevice>), DeviceError> {
        let devices = Self::enumerate(api)?;
        if devices.is_empty() {
            if let Some(blocked) = detect_permission_blocked_mouse() {
                return Err(DeviceError::PermissionBlocked(Box::new(blocked)));
            }
            return Err(DeviceError::NotFound);
        }

        let selected = preferred_path
            .and_then(|p| devices.iter().find(|d| d.path == p))
            .unwrap_or(&devices[0])
            .clone();

        let c_path = CString::new(selected.path.as_str()).map_err(|_| DeviceError::NotFound)?;
        let device = api.open_path(&c_path).map_err(|err| {
            let msg = err.to_string().to_lowercase();
            if msg.contains("permission") || msg.contains("eacces") || msg.contains("access") {
                let known_spec = if selected.is_known {
                    Some(selected.spec)
                } else {
                    None
                };
                DeviceError::PermissionBlocked(Box::new(
                    PermissionBlockedDevice::from_spec_or_pid(known_spec, selected.pid),
                ))
            } else {
                DeviceError::Hid(err)
            }
        })?;

        info!(
            "Opened Rapoo {} ({:?}, driver={:?}, PID=0x{:04X}, path={})",
            selected.spec.model, selected.mode, selected.spec.driver, selected.pid, selected.path
        );

        let dev = Self {
            device,
            spec: selected.spec,
            mode: selected.mode,
            pid: selected.pid,
            path: selected.path,
        };
        Ok((dev, devices))
    }

    /// Discover and open the first connected supported Rapoo mouse.
    pub fn open(api: &mut HidApi) -> Result<Self, DeviceError> {
        let (dev, _) = Self::open_preferred(api, None)?;
        Ok(dev)
    }

    pub fn spec(&self) -> &'static MouseModelSpec {
        self.spec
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

    fn eeprom06_layout(&self) -> Eeprom06Layout {
        match self.spec.driver {
            DriverKind::Ch584 => Eeprom06Layout::CH584,
            _ => Eeprom06Layout::NRF54L,
        }
    }

    // -------------------------------------------------------------------------
    // Low-level Transport Primitives
    // -------------------------------------------------------------------------

    /// Output Report `0x06` + Feature Report `0x08` poll (`Nrf54L` / `Ch584`).
    fn exchange_feature08(
        &self,
        report: &[u8],
        expected_data_len: usize,
        poll_delay_ms: u64,
    ) -> Result<Vec<u8>, DeviceError> {
        self.device.write(report)?;

        let started = Instant::now();
        let mut last_err: Option<DeviceError> = None;

        for attempt in 0..MAX_RETRIES {
            if started.elapsed() > COMMAND_TIMEOUT {
                return Err(DeviceError::Timeout);
            }
            thread::sleep(Duration::from_millis(poll_delay_ms));

            let mut buf = [0u8; FEATURE_ACK_REPORT_LEN];
            buf[0] = REPORT_ID_FEATURE_ACK;

            match self.device.get_feature_report(&mut buf) {
                Ok(n) if n > 0 => {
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
                            warn!(
                                "Feature report ACK parse error (attempt {}): {}",
                                attempt + 1,
                                err
                            );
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

    fn read_eeprom_06(&self, addr: u32, length: u8) -> Result<Vec<u8>, DeviceError> {
        let cmd = build_read_eeprom_report(self.mode, addr, length)?;
        self.exchange_feature08(&cmd, length as usize, self.mode.poll_delay_ms())
    }

    fn write_eeprom_06(&self, addr: u32, data: &[u8]) -> Result<(), DeviceError> {
        let cmd = build_write_eeprom_report(self.mode, addr, data)?;
        self.exchange_feature08(&cmd, 0, self.mode.poll_delay_ms())?;
        Ok(())
    }

    /// Telink 8273 (`0xBA` + `0xA4`/`0xA5`) and Telink 8373 (`0xBA` + `0xA1`/`0xA2`).
    fn read_telink_ba(&self, addr: u32, length: u8) -> Result<Vec<u8>, DeviceError> {
        let (prefix, cmd_op, delay) = match self.spec.driver {
            DriverKind::Telink8373 => (0xA5, 0xA1, 30),
            _ => (
                self.mode.command_routing_byte(),
                0xA4,
                if self.mode == ConnectionMode::Wireless {
                    60
                } else {
                    10
                },
            ),
        };
        let frame: [u8; TELINK_BA_REPORT_LEN] = build_telink_ba_read(prefix, cmd_op, addr, length)?;
        self.exchange_feature08(&frame, length as usize, delay)
    }

    fn write_telink_ba(&self, addr: u32, data: &[u8]) -> Result<(), DeviceError> {
        let (prefix, cmd_op, delay) = match self.spec.driver {
            DriverKind::Telink8373 => (0xA5, 0xA2, 30),
            _ => (
                self.mode.command_routing_byte(),
                0xA5,
                if self.mode == ConnectionMode::Wireless {
                    60
                } else {
                    10
                },
            ),
        };
        let frame: [u8; TELINK_BA_REPORT_LEN] = build_telink_ba_write(prefix, cmd_op, addr, data)?;
        self.exchange_feature08(&frame, 0, delay)?;
        Ok(())
    }

    /// Vision AP (`Telink3228C` — VT2 ULTRA V2): Report ID `0x04` 64B request/response over IN pipe.
    fn vision_ap_request(
        &self,
        cmd: u8,
        len: u8,
        addr: u16,
        data: Option<&[u8]>,
    ) -> Result<Vec<u8>, DeviceError> {
        let frame = build_vision_ap_report(cmd, len, addr, data)?;
        self.device.write(&frame)?;

        let deadline = Instant::now() + COMMAND_TIMEOUT;
        let mut buf = [0u8; 64];
        while Instant::now() < deadline {
            let n = self.device.read_timeout(&mut buf, 120)?;
            if n < 8 || buf[0] != VISION_AP_REPORT_ID {
                continue;
            }
            let payload = &buf[1..n];
            let got_sum = u16::from_le_bytes([payload[0], payload[1]]);
            if got_sum != vision_ap_checksum(payload) {
                continue;
            }
            if payload[2] != cmd {
                continue;
            }
            let ack = payload[6];
            if ack != 0 {
                return Err(DeviceError::Protocol(ProtocolError::UnexpectedAck(ack)));
            }
            let data_len = (payload[3] as usize).min(payload.len().saturating_sub(7));
            return Ok(payload[7..7 + data_len].to_vec());
        }
        Err(DeviceError::Timeout)
    }

    fn vision_ap_read_area(&self, cmd: u8, base_addr: u16) -> Result<[u8; 128], DeviceError> {
        let mut out = [0u8; 128];
        let mut off = 0usize;
        for chunk_len in [56usize, 56, 16] {
            let chunk = self.vision_ap_request(cmd, chunk_len as u8, base_addr + off as u16, None)?;
            if chunk.len() < chunk_len {
                return Err(DeviceError::Protocol(ProtocolError::ResponseTooShort {
                    expected: chunk_len,
                    actual: chunk.len(),
                }));
            }
            out[off..off + chunk_len].copy_from_slice(&chunk[..chunk_len]);
            off += chunk_len;
        }
        Ok(out)
    }

    fn vision_ap_write_area(&self, cmd: u8, base_addr: u16, area: &[u8; 128]) -> Result<(), DeviceError> {
        let mut off = 0usize;
        for chunk_len in [56usize, 56, 16] {
            self.vision_ap_request(
                cmd,
                chunk_len as u8,
                base_addr + off as u16,
                Some(&area[off..off + chunk_len]),
            )?;
            off += chunk_len;
        }
        Ok(())
    }

    /// Poll for an incoming asynchronous telemetry report (`0x07`, `0xBB`, or `0xBC`), or actively
    /// query battery on `Telink3228C`.
    pub fn poll_telemetry(&self, timeout_ms: i32) -> Result<Option<TelemetrySnapshot>, DeviceError> {
        if self.spec.driver == DriverKind::Telink3228C {
            // Vision AP exposes an active battery query command (`0xAD` / 173).
            thread::sleep(Duration::from_millis(timeout_ms.max(0) as u64));
            return Ok(None);
        }

        let mut buf = [0u8; 64];
        let n = self.device.read_timeout(&mut buf, timeout_ms)?;
        if n == 0 {
            return Ok(None);
        }
        if n >= TELEMETRY_REPORT_LEN {
            debug!("HID IN report ({}B): {:02X?}", n, &buf[..n.min(20)]);
        }

        let decoded = match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => decode_telemetry_report(&buf[..n]),
            DriverKind::Telink8273 => decode_telink_8273_telemetry(&buf[..n]),
            DriverKind::Telink8373 => decode_telink_8373_telemetry(&buf[..n]),
            DriverKind::Telink3228C => None,
        };
        Ok(decoded)
    }

    /// Actively query battery on devices that support active battery polling (e.g. `Telink3228C`).
    pub fn query_active_battery(&self) -> Result<Option<TelemetrySnapshot>, DeviceError> {
        if self.spec.driver != DriverKind::Telink3228C {
            return Ok(None);
        }
        let data = self.vision_ap_request(173, 6, 0, None)?;
        if data.len() < 2 {
            return Ok(None);
        }
        Ok(Some(TelemetrySnapshot {
            con_protocol: if self.mode == ConnectionMode::Wired { 2 } else { 0 },
            active_dpi_stage: 0,
            active_x_dpi: 0,
            active_y_dpi: 0,
            battery_status: if data[1] == 1 {
                BatteryStatus::Charging
            } else {
                BatteryStatus::Discharging
            },
            battery_percent: data[0].min(100),
            polling_rate: None,
            active_profile: None,
            rf_connected: Some(true),
        }))
    }

    // -------------------------------------------------------------------------
    // Onboard Profiles
    // -------------------------------------------------------------------------

    pub fn read_active_profile(&self) -> Result<u8, DeviceError> {
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let data = self.read_eeprom_06(ADDR_CONFIG_CURRENT, 1)?;
                Ok(data[0].min(self.spec.profile_slots.saturating_sub(1)))
            }
            DriverKind::Telink8273 => Ok(0),
            DriverKind::Telink8373 => {
                let data = self.read_telink_ba(12, 4)?;
                Ok(data[0].min(1))
            }
            DriverKind::Telink3228C => {
                let area = self.vision_ap_read_area(164, 0)?;
                Ok(area[0].min(7))
            }
        }
    }

    pub fn set_active_profile(&self, slot: u8) -> Result<(), DeviceError> {
        let clamped = slot.min(self.spec.profile_slots.saturating_sub(1));
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                self.write_eeprom_06(ADDR_CONFIG_CURRENT, &[clamped, clamped])
            }
            DriverKind::Telink8273 => Ok(()),
            DriverKind::Telink8373 => {
                let mut blk = self.read_telink_ba(12, 4)?;
                blk[0] = clamped;
                self.write_telink_ba(12, &blk)
            }
            DriverKind::Telink3228C => {
                let mut area = self.vision_ap_read_area(164, 0)?;
                area[0] = clamped;
                self.vision_ap_write_area(165, 0, &area)
            }
        }
    }

    pub fn read_profiles(&self) -> Result<Vec<ProfileSlotInfo>, DeviceError> {
        let count = self.spec.profile_slots;
        let mut profiles = Vec::with_capacity(count as usize);
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let layout = self.eeprom06_layout();
                for slot in 0..count {
                    let raw = self.read_eeprom_06(layout.base(slot) + layout.config_name_off, 16)?;
                    profiles.push(ProfileSlotInfo {
                        index: slot,
                        name: decode_profile_name(&raw, slot),
                    });
                }
            }
            DriverKind::Telink8273 => {
                profiles.push(ProfileSlotInfo {
                    index: 0,
                    name: "Default".to_string(),
                });
            }
            DriverKind::Telink8373 => {
                for slot in 0..count {
                    let base = 16 + (slot as u32) * 72;
                    let raw = self.read_telink_ba(base + 56, 16)?;
                    profiles.push(ProfileSlotInfo {
                        index: slot,
                        name: decode_profile_name(&raw, slot),
                    });
                }
            }
            DriverKind::Telink3228C => {
                for slot in 0..count {
                    let name = self
                        .vision_ap_request(187, 16, (slot as u16) * 16, None)
                        .ok()
                        .map(|raw| decode_profile_name(&raw, slot))
                        .unwrap_or_else(|| format!("Profile {}", slot + 1));
                    profiles.push(ProfileSlotInfo { index: slot, name });
                }
            }
        }
        Ok(profiles)
    }

    /// Write a custom name (up to 16 UTF-8 bytes) to an onboard profile slot's EEPROM.
    /// Passing an empty string clears the slot back to its default `"Profile N"` label.
    pub fn write_profile_name(&self, slot: u8, name: &str) -> Result<String, DeviceError> {
        let clamped = slot.min(self.spec.profile_slots.saturating_sub(1));
        let encoded = encode_profile_name(name);
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let layout = self.eeprom06_layout();
                self.write_eeprom_06(layout.base(clamped) + layout.config_name_off, &encoded)?;
            }
            DriverKind::Telink8273 => {
                return Err(DeviceError::Unsupported("onboard profile renaming"));
            }
            DriverKind::Telink8373 => {
                let base = 16 + (clamped.min(1) as u32) * 72;
                self.write_telink_ba(base + 56, &encoded)?;
            }
            DriverKind::Telink3228C => {
                self.vision_ap_request(188, 16, (clamped.min(7) as u16) * 16, Some(&encoded))?;
            }
        }
        Ok(decode_profile_name(&encoded, clamped))
    }

    // -------------------------------------------------------------------------
    // DPI Configuration
    // -------------------------------------------------------------------------

    pub fn read_dpi_config(&self, slot: u8) -> Result<DpiConfig, DeviceError> {
        let (dmin, dmax, dstep) = (self.spec.dpi_min, self.spec.dpi_max, self.spec.dpi_step);
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                let b = l.base(slot);
                let x_bytes = self.read_eeprom_06(b + l.dpi_x_off, (DPI_MAX_STAGES * 2) as u8)?;
                let y_bytes = self.read_eeprom_06(b + l.dpi_y_off, (DPI_MAX_STAGES * 2) as u8)?;
                let enable_raw = self.read_eeprom_06(b + l.dpi_enable_off, 1)?;
                let cur_raw = self.read_eeprom_06(b + l.dpi_cur_off, 1)?;
                let stages = decode_dpi_stages_for(&x_bytes, &y_bytes, dmin, dmax, dstep);
                let enabled_count = (enable_raw[0].saturating_add(1)).clamp(1, DPI_MAX_STAGES as u8);
                let active_stage = cur_raw[0].min(enabled_count - 1);
                Ok(DpiConfig {
                    stages,
                    enabled_count,
                    active_stage,
                })
            }
            DriverKind::Telink8273 => {
                let raw = self.read_telink_ba(1592, 24)?;
                let enabled_count = (raw[14].saturating_add(1)).clamp(1, DPI_MAX_STAGES as u8);
                let active_stage = raw[16].min(enabled_count - 1);
                let mut stages = [DpiStage { x: 800, y: 800 }; DPI_MAX_STAGES];
                for (i, st) in stages.iter_mut().enumerate() {
                    let scaled = u16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]);
                    let val = clamp_dpi_for(scaled.saturating_mul(50), dmin, dmax, dstep);
                    st.x = val;
                    st.y = val;
                }
                Ok(DpiConfig {
                    stages,
                    enabled_count,
                    active_stage,
                })
            }
            DriverKind::Telink8373 => {
                let base = 16 + (slot.min(1) as u32) * 72;
                let raw = self.read_telink_ba(base + 40, 16)?;
                let enabled_count = (raw[0].saturating_add(1)).clamp(1, DPI_MAX_STAGES as u8);
                let active_stage = raw[1].min(enabled_count - 1);
                let mut stages = [DpiStage { x: 800, y: 800 }; DPI_MAX_STAGES];
                for (i, st) in stages.iter_mut().enumerate() {
                    let val = u16::from_le_bytes([raw[2 + i * 2], raw[3 + i * 2]]);
                    let clamped = clamp_dpi_for(val, dmin, dmax, dstep);
                    st.x = clamped;
                    st.y = clamped;
                }
                Ok(DpiConfig {
                    stages,
                    enabled_count,
                    active_stage,
                })
            }
            DriverKind::Telink3228C => {
                let area = self.vision_ap_read_area(164, (slot.min(7) as u16) * 128)?;
                let mut stages = [DpiStage { x: 800, y: 800 }; DPI_MAX_STAGES];
                let mut enabled_count = 0u8;
                for (i, st) in stages.iter_mut().enumerate() {
                    let off = 14 + i * 9;
                    if area[off] == 1 {
                        enabled_count += 1;
                    }
                    let x = u16::from_le_bytes([area[off + 2], area[off + 3]]).saturating_add(1);
                    let y = u16::from_le_bytes([area[off + 4], area[off + 5]]).saturating_add(1);
                    st.x = clamp_dpi_for(x, dmin, dmax, dstep);
                    st.y = clamp_dpi_for(y, dmin, dmax, dstep);
                }
                let enabled_count = enabled_count.clamp(1, DPI_MAX_STAGES as u8);
                let active_stage = area[12].min(enabled_count - 1);
                Ok(DpiConfig {
                    stages,
                    enabled_count,
                    active_stage,
                })
            }
        }
    }

    pub fn write_dpi_stage(
        &self,
        slot: u8,
        stage_index: u8,
        x: u16,
        y: u16,
    ) -> Result<(), DeviceError> {
        let idx = (stage_index as usize).min(DPI_MAX_STAGES - 1);
        let (dmin, dmax, dstep) = (self.spec.dpi_min, self.spec.dpi_max, self.spec.dpi_step);
        let xc = clamp_dpi_for(x, dmin, dmax, dstep);
        let yc = if self.spec.independent_xy {
            clamp_dpi_for(y, dmin, dmax, dstep)
        } else {
            xc
        };

        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                let b = l.base(slot);
                self.write_eeprom_06(b + l.dpi_x_off + (idx as u32) * 2, &xc.to_le_bytes())?;
                self.write_eeprom_06(b + l.dpi_y_off + (idx as u32) * 2, &yc.to_le_bytes())?;
                Ok(())
            }
            DriverKind::Telink8273 => {
                let mut raw = self.read_telink_ba(1592, 24)?;
                let scaled = (xc / 50).to_le_bytes();
                raw[idx * 2] = scaled[0];
                raw[idx * 2 + 1] = scaled[1];
                self.write_telink_ba(1592, &raw[..20])
            }
            DriverKind::Telink8373 => {
                let base = 16 + (slot.min(1) as u32) * 72;
                let mut raw = self.read_telink_ba(base + 40, 16)?;
                let bytes = xc.to_le_bytes();
                raw[2 + idx * 2] = bytes[0];
                raw[3 + idx * 2] = bytes[1];
                self.write_telink_ba(base + 40, &raw)
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                let off = 14 + idx * 9;
                let xb = xc.saturating_sub(1).to_le_bytes();
                let yb = yc.saturating_sub(1).to_le_bytes();
                area[off + 2] = xb[0];
                area[off + 3] = xb[1];
                area[off + 4] = yb[0];
                area[off + 5] = yb[1];
                self.vision_ap_write_area(165, base, &area)
            }
        }
    }

    pub fn write_active_dpi_stage(&self, slot: u8, stage_index: u8) -> Result<(), DeviceError> {
        let idx = stage_index.min((DPI_MAX_STAGES - 1) as u8);
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                self.write_eeprom_06(l.base(slot) + l.dpi_cur_off, &[idx])
            }
            DriverKind::Telink8273 => {
                let mut raw = self.read_telink_ba(1608, 4)?;
                raw[0] = idx;
                self.write_telink_ba(1608, &raw)
            }
            DriverKind::Telink8373 => {
                let base = 16 + (slot.min(1) as u32) * 72;
                let mut raw = self.read_telink_ba(base + 40, 16)?;
                raw[1] = idx;
                self.write_telink_ba(base + 40, &raw)
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                area[12] = idx;
                self.vision_ap_write_area(165, base, &area)
            }
        }
    }

    pub fn write_enabled_dpi_count(&self, slot: u8, count: u8) -> Result<(), DeviceError> {
        let c = count.clamp(1, DPI_MAX_STAGES as u8);
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                self.write_eeprom_06(l.base(slot) + l.dpi_enable_off, &[c - 1])
            }
            DriverKind::Telink8273 => {
                let mut raw = self.read_telink_ba(1592, 24)?;
                raw[14] = c - 1;
                if raw[16] >= c {
                    raw[16] = c - 1;
                }
                self.write_telink_ba(1592, &raw[..20])
            }
            DriverKind::Telink8373 => {
                let base = 16 + (slot.min(1) as u32) * 72;
                let mut raw = self.read_telink_ba(base + 40, 16)?;
                raw[0] = c - 1;
                if raw[1] >= c {
                    raw[1] = c - 1;
                }
                self.write_telink_ba(base + 40, &raw)
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                for i in 0..DPI_MAX_STAGES {
                    let off = 14 + i * 9;
                    area[off] = if (i as u8) < c { 1 } else { 0 };
                }
                if area[12] >= c {
                    area[12] = c - 1;
                }
                self.vision_ap_write_area(165, base, &area)
            }
        }
    }

    // -------------------------------------------------------------------------
    // Performance, Polling Rate, Wireless RF, Sensor Rotation & Toggles
    // -------------------------------------------------------------------------

    pub fn read_performance_config(&self, slot: u8) -> Result<PerformanceConfig, DeviceError> {
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                let b = l.base(slot);
                let comm_protocol = if self.spec.supports_comm_protocol {
                    self.read_eeprom_06(ADDR_RF_PROTOCOL, 1)
                        .ok()
                        .and_then(|v| v.first().copied())
                        .map(CommProtocol::from_protocol)
                        .unwrap_or(CommProtocol::Turbo)
                } else {
                    CommProtocol::Turbo
                };
                let blk1 = self.read_eeprom_06(b + l.polling_rate_off, 8)?;
                let blk2 = self.read_eeprom_06(b + l.debounce_press_off, 6)?;
                let rf_strategy = if self.spec.supports_rf_strategy {
                    self.read_eeprom_06(b + l.rf_strategy_off, 1)
                        .ok()
                        .and_then(|v| v.first().copied())
                        .map(RfStrategy::from_protocol)
                        .unwrap_or(RfStrategy::Adaptive)
                } else {
                    RfStrategy::Adaptive
                };

                let polling_rate = if l.ch584_polling_codes {
                    PollingRate::from_ch584(blk1[0]).unwrap_or(PollingRate::Hz1000)
                } else {
                    PollingRate::from_protocol(blk1[0]).unwrap_or(PollingRate::Hz1000)
                };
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
            DriverKind::Telink8273 => {
                let raw = self.read_telink_ba(1584, 8)?;
                let byte = if self.mode == ConnectionMode::Wireless {
                    raw[1]
                } else {
                    raw[0]
                };
                Ok(PerformanceConfig {
                    polling_rate: PollingRate::from_protocol(byte).unwrap_or(PollingRate::Hz1000),
                    ..Default::default()
                })
            }
            DriverKind::Telink8373 => {
                let base = 16 + (slot.min(1) as u32) * 72;
                let raw = self.read_telink_ba(base + 36, 4)?;
                Ok(PerformanceConfig {
                    polling_rate: PollingRate::from_protocol(raw[0]).unwrap_or(PollingRate::Hz500),
                    ..Default::default()
                })
            }
            DriverKind::Telink3228C => {
                let area = self.vision_ap_read_area(164, (slot.min(7) as u16) * 128)?;
                let polling_rate =
                    PollingRate::from_3228c(area[11]).unwrap_or(PollingRate::Hz1000);
                let sleep_time_min = if area[77] == 250 {
                    SLEEP_TIME_OFF
                } else {
                    area[77].saturating_add(5)
                };
                Ok(PerformanceConfig {
                    polling_rate,
                    rf_strategy: RfStrategy::from_protocol(area[90]),
                    comm_protocol: CommProtocol::Turbo,
                    lod_step: area[78].saturating_add(1).clamp(1, 11),
                    motion_sync: area[81] != 0,
                    angle_snapping: area[79] != 0,
                    ripple_control: area[80] != 0,
                    sensor_angle: (area[82] as i16 - 30).clamp(-30, 30) as i8,
                    debounce_press_ms: area[92].saturating_sub(2).min(DEBOUNCE_MAX_MS),
                    debounce_release_ms: area[93].saturating_sub(2).min(DEBOUNCE_MAX_MS),
                    sleep_time_min,
                })
            }
        }
    }

    pub fn write_polling_rate(&self, slot: u8, rate: PollingRate) -> Result<(), DeviceError> {
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                let code = if l.ch584_polling_codes {
                    rate.to_ch584()
                } else {
                    rate.to_protocol()
                };
                self.write_eeprom_06(l.base(slot) + l.polling_rate_off, &[code])
            }
            DriverKind::Telink8273 => {
                let raw = self.read_telink_ba(1584, 8)?;
                let code = rate.to_protocol();
                self.write_telink_ba(1584, &[code, code, raw[2], raw[3]])
            }
            DriverKind::Telink8373 => {
                let base = 16 + (slot.min(1) as u32) * 72;
                let mut raw = self.read_telink_ba(base + 36, 4)?;
                raw[0] = rate.to_protocol();
                self.write_telink_ba(base + 36, &raw)
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                area[11] = rate.to_3228c();
                self.vision_ap_write_area(165, base, &area)
            }
        }
    }

    pub fn write_rf_strategy(&self, slot: u8, strategy: RfStrategy) -> Result<(), DeviceError> {
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                self.write_eeprom_06(l.base(slot) + l.rf_strategy_off, &[strategy.to_protocol()])
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                area[90] = strategy.to_protocol();
                self.vision_ap_write_area(165, base, &area)
            }
            _ => Err(DeviceError::Unsupported("Wireless RF Strategy")),
        }
    }

    pub fn write_comm_protocol(&self, protocol: CommProtocol) -> Result<(), DeviceError> {
        match self.spec.driver {
            DriverKind::Nrf54L => self.write_eeprom_06(ADDR_RF_PROTOCOL, &[protocol.to_protocol()]),
            _ => Err(DeviceError::Unsupported("Communication Protocol Settings")),
        }
    }

    pub fn write_lod_step(&self, slot: u8, lod_step: u8) -> Result<(), DeviceError> {
        let clamped = lod_step.clamp(1, 11);
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                self.write_eeprom_06(l.base(slot) + l.lod_off, &[clamped])
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                area[78] = clamped - 1;
                self.vision_ap_write_area(165, base, &area)
            }
            _ => Err(DeviceError::Unsupported("Lift-Off Distance")),
        }
    }

    pub fn write_motion_sync(&self, slot: u8, enabled: bool) -> Result<(), DeviceError> {
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                self.write_eeprom_06(l.base(slot) + l.motion_sync_off, &[u8::from(enabled)])
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                area[81] = u8::from(enabled);
                self.vision_ap_write_area(165, base, &area)
            }
            _ => Err(DeviceError::Unsupported("Motion Sync")),
        }
    }

    pub fn write_linear_ripple(
        &self,
        slot: u8,
        angle_snapping: bool,
        ripple_control: bool,
    ) -> Result<(), DeviceError> {
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                let byte = encode_linear_ripple(angle_snapping, ripple_control);
                self.write_eeprom_06(l.base(slot) + l.linear_ripple_off, &[byte])
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                area[79] = u8::from(angle_snapping);
                area[80] = u8::from(ripple_control);
                self.vision_ap_write_area(165, base, &area)
            }
            _ => Err(DeviceError::Unsupported("Angle Snapping / Ripple Control")),
        }
    }

    pub fn write_sensor_angle(&self, slot: u8, angle: i8) -> Result<(), DeviceError> {
        let clamped = angle.clamp(SENSOR_ANGLE_MIN, SENSOR_ANGLE_MAX);
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                self.write_eeprom_06(l.base(slot) + l.sensor_angle_off, &[clamped as u8])
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                area[82] = (clamped as i16 + 30) as u8;
                self.vision_ap_write_area(165, base, &area)
            }
            _ => Err(DeviceError::Unsupported("Sensor Rotation")),
        }
    }

    pub fn write_debounce_press(&self, slot: u8, ms: u8) -> Result<(), DeviceError> {
        let clamped = ms.min(DEBOUNCE_MAX_MS);
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                self.write_eeprom_06(l.base(slot) + l.debounce_press_off, &[clamped])
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                area[92] = clamped.saturating_add(2);
                self.vision_ap_write_area(165, base, &area)
            }
            _ => Err(DeviceError::Unsupported("Press Debounce")),
        }
    }

    pub fn write_debounce_release(&self, slot: u8, ms: u8) -> Result<(), DeviceError> {
        let clamped = ms.min(DEBOUNCE_MAX_MS);
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                self.write_eeprom_06(l.base(slot) + l.debounce_release_off, &[clamped])
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                area[93] = clamped.saturating_add(2);
                self.vision_ap_write_area(165, base, &area)
            }
            _ => Err(DeviceError::Unsupported("Release Debounce")),
        }
    }

    pub fn write_sleep_time(&self, slot: u8, minutes: u8) -> Result<(), DeviceError> {
        let value = if minutes == SLEEP_TIME_OFF {
            SLEEP_TIME_OFF
        } else {
            minutes.clamp(SLEEP_TIME_MIN_MIN, SLEEP_TIME_MAX_MIN)
        };
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                self.write_eeprom_06(l.base(slot) + l.sleep_time_off, &[value])
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let mut area = self.vision_ap_read_area(164, base)?;
                area[77] = if value == SLEEP_TIME_OFF {
                    250
                } else {
                    value.clamp(5, 120).saturating_sub(5)
                };
                self.vision_ap_write_area(165, base, &area)
            }
            _ => Err(DeviceError::Unsupported("Wireless Sleep Timer")),
        }
    }

    // -------------------------------------------------------------------------
    // Button Mapping
    // -------------------------------------------------------------------------

    pub fn read_button_map(
        &self,
        slot: u8,
    ) -> Result<Vec<(PhysicalButton, ButtonAction)>, DeviceError> {
        let mut out = Vec::with_capacity(self.spec.buttons.len());
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                let b = l.base(slot);
                for &button in self.spec.buttons {
                    let idx = button.hardware_index();
                    let raw = self.read_eeprom_06(b + (idx as u32) * 4, 4)?;
                    let action = decode_button_action([raw[0], raw[1], raw[2], raw[3]], idx);
                    out.push((button, action));
                }
            }
            DriverKind::Telink8273 => {
                for &button in self.spec.buttons {
                    let idx = button.hardware_index();
                    let raw = self.read_telink_ba(1536 + (idx as u32) * 4, 4)?;
                    let action = decode_telink_8273_button([raw[0], raw[1], raw[2], raw[3]], idx);
                    out.push((button, action));
                }
            }
            DriverKind::Telink8373 => {
                let base = 16 + (slot.min(1) as u32) * 72;
                for &button in self.spec.buttons {
                    let idx = button.hardware_index();
                    if let Some(pos) = telink_8373_key_slot(idx) {
                        let raw = self.read_telink_ba(base + (pos as u32) * 4, 4)?;
                        let action =
                            decode_telink_8273_button([raw[0], raw[1], raw[2], raw[3]], idx);
                        out.push((button, action));
                    }
                }
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let area = self.vision_ap_read_area(167, base)?;
                for &button in self.spec.buttons {
                    let idx = button.hardware_index();
                    let action = if let Some(key_slot) = vision_ap_key_slot(idx) {
                        let off = key_slot * 4;
                        decode_vision_ap_button([
                            area[off],
                            area[off + 1],
                            area[off + 2],
                            area[off + 3],
                        ])
                    } else {
                        ButtonAction::Default
                    };
                    out.push((button, action));
                }
            }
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
        match self.spec.driver {
            DriverKind::Nrf54L | DriverKind::Ch584 => {
                let l = self.eeprom06_layout();
                let bytes = encode_button_action(action, idx);
                self.write_eeprom_06(l.base(slot) + (idx as u32) * 4, &bytes)
            }
            DriverKind::Telink8273 => {
                let bytes = encode_telink_8273_button(action, idx);
                self.write_telink_ba(1536 + (idx as u32) * 4, &bytes)
            }
            DriverKind::Telink8373 => {
                let base = 16 + (slot.min(1) as u32) * 72;
                let Some(pos) = telink_8373_key_slot(idx) else {
                    return Err(DeviceError::Unsupported("Button index"));
                };
                let bytes = encode_telink_8273_button(action, idx);
                self.write_telink_ba(base + (pos as u32) * 4, &bytes)
            }
            DriverKind::Telink3228C => {
                let base = (slot.min(7) as u16) * 128;
                let Some(key_slot) = vision_ap_key_slot(idx) else {
                    return Err(DeviceError::Unsupported("Button index"));
                };
                let mut area = self.vision_ap_read_area(167, base)?;
                let encoded = encode_vision_ap_button(action);
                let off = key_slot * 4;
                area[off..off + 4].copy_from_slice(&encoded);
                self.vision_ap_write_area(168, base, &area)
            }
        }
    }

    pub fn reset_all_buttons(&self, slot: u8) -> Result<(), DeviceError> {
        for &button in self.spec.buttons {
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
        let telemetry = match telemetry {
            Some(t) => Some(t),
            None => self.query_active_battery().ok().flatten(),
        };

        Ok(DeviceSnapshot {
            path: self.path.clone(),
            spec: self.spec,
            pid: self.pid,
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

// -----------------------------------------------------------------------------
// Telink 8273 / 8373 & Vision AP Button Codecs
// -----------------------------------------------------------------------------

fn telink_8373_key_slot(hw_idx: u8) -> Option<u8> {
    match hw_idx {
        0 => Some(0),
        1 => Some(1),
        2 => Some(2),
        4 => Some(3),
        5 => Some(4),
        6 => Some(5),
        9 => Some(6),
        10 => Some(7),
        _ => None,
    }
}

fn decode_telink_8273_button(bytes: [u8; 4], button_index: u8) -> ButtonAction {
    match bytes[0] {
        2 => ButtonAction::KeyCombo {
            modifiers: bytes[2],
            key1: bytes[3],
            key2: 0,
        },
        _ => decode_button_action(bytes, button_index),
    }
}

fn encode_telink_8273_button(action: ButtonAction, button_index: u8) -> [u8; 4] {
    match action {
        ButtonAction::KeyCombo {
            modifiers, key1, ..
        } => [2, 0, modifiers, key1],
        ButtonAction::Mouse { mask, double_click } => [3, 0, mask, u8::from(double_click)],
        other => encode_button_action(other, button_index),
    }
}

fn vision_ap_key_slot(hw_idx: u8) -> Option<usize> {
    match hw_idx {
        0 => Some(0),
        1 => Some(2),
        2 => Some(1),
        3 => Some(5),
        4 => Some(6),
        5 => Some(4),
        6 => Some(3),
        9 => Some(8),
        10 => Some(9),
        13 => Some(7),
        _ => None,
    }
}

fn decode_vision_ap_button(b: [u8; 4]) -> ButtonAction {
    match b[0] {
        1 => {
            if b[1] == 0 {
                ButtonAction::Disable
            } else {
                let mask = match b[1] {
                    1 => MouseButtonMask::LEFT,
                    2 => MouseButtonMask::RIGHT,
                    4 => MouseButtonMask::MIDDLE,
                    8 => MouseButtonMask::BACK,
                    16 => MouseButtonMask::FORWARD,
                    _ => b[1] & 0x1F,
                };
                ButtonAction::Mouse {
                    mask,
                    double_click: false,
                }
            }
        }
        2 => ButtonAction::HorizontalWheel {
            direction: if b[2] == 255 {
                WheelDirection::DownOrRight
            } else {
                WheelDirection::UpOrLeft
            },
        },
        3 => ButtonAction::VerticalWheel {
            direction: if b[2] == 255 {
                WheelDirection::DownOrRight
            } else {
                WheelDirection::UpOrLeft
            },
        },
        4 => match b[1] {
            1 => ButtonAction::Dpi(DpiAction::CycleUp),
            2 => ButtonAction::Dpi(DpiAction::Increase),
            3 => ButtonAction::Dpi(DpiAction::Decrease),
            4 => ButtonAction::Dpi(DpiAction::CycleDown),
            _ => ButtonAction::Raw(b),
        },
        5 => ButtonAction::Special {
            action: SpecialAction::Fire,
            fire_type: u8::from(b[2] != 2),
        },
        6 => ButtonAction::Diy(DiyAction::PollingRateSwitch),
        7 => ButtonAction::Keyboard { hid_key: b[1] },
        9 | 10 => ButtonAction::Media {
            consumer_code: u16::from_le_bytes([b[1], b[2]]),
        },
        13 => ButtonAction::KeyCombo {
            modifiers: b[1],
            key1: b[2],
            key2: b[3],
        },
        14 => ButtonAction::Special {
            action: SpecialAction::Sniper,
            fire_type: 0,
        },
        16 if b[1] == 3 => ButtonAction::Diy(DiyAction::ProfileCycle),
        _ => ButtonAction::Default,
    }
}

fn encode_vision_ap_button(action: ButtonAction) -> [u8; 4] {
    match action {
        ButtonAction::Disable => [1, 0, 0, 0],
        ButtonAction::Mouse { mask, .. } => [1, mask & 0x1F, 0, 0],
        ButtonAction::HorizontalWheel { direction } => [
            2,
            0,
            if direction == WheelDirection::DownOrRight {
                255
            } else {
                1
            },
            0,
        ],
        ButtonAction::VerticalWheel { direction } => [
            3,
            0,
            if direction == WheelDirection::DownOrRight {
                255
            } else {
                1
            },
            0,
        ],
        ButtonAction::Dpi(dpi) => {
            let code = match dpi {
                DpiAction::CycleUp => 1,
                DpiAction::Increase => 2,
                DpiAction::Decrease => 3,
                DpiAction::CycleDown => 4,
            };
            [4, code, 0, 0]
        }
        ButtonAction::Special {
            action: SpecialAction::Fire,
            fire_type,
        } => [5, 0, if fire_type == 0 { 2 } else { 3 }, 0],
        ButtonAction::Special {
            action: SpecialAction::Sniper,
            ..
        } => [14, 0, 0, 0],
        ButtonAction::Diy(DiyAction::PollingRateSwitch) => [6, 0, 0, 0],
        ButtonAction::Diy(DiyAction::ProfileCycle) => [16, 3, 0, 0],
        ButtonAction::Keyboard { hid_key } => [7, hid_key, 0, 0],
        ButtonAction::Media { consumer_code } => {
            let [lo, hi] = consumer_code.to_le_bytes();
            [9, lo, hi, 0]
        }
        ButtonAction::KeyCombo {
            modifiers,
            key1,
            key2,
        } => [13, modifiers, key1, key2],
        ButtonAction::Default => [0, 0, 0, 0],
        ButtonAction::Raw(b) => b,
    }
}

/// Read-only diagnostic probe for `--probe` CLI verification.
pub fn run_cli_probe() -> Result<(), DeviceError> {
    let mut api = HidApi::new()?;
    println!("Scanning for supported Rapoo mice (VID=0x{:04X})...", RAPOO_VID);

    let dev = RapooDevice::open(&mut api)?;
    println!(
        "Connected: Rapoo {} ({}, driver {}, PID 0x{:04X}, path: {})",
        dev.spec().model,
        dev.mode().label(),
        dev.spec().driver.label(),
        dev.pid(),
        dev.path()
    );

    let snap = dev.read_full_snapshot(None)?;
    println!(
        "\nActive Profile: Slot {} ({})",
        snap.active_profile + 1,
        snap.profiles[snap.active_profile as usize].name
    );
    println!("Profiles:");
    for p in &snap.profiles {
        let marker = if p.index == snap.active_profile { "*" } else { " " };
        println!("  [{}] Slot {}: {}", marker, p.index + 1, p.name);
    }

    println!(
        "\nDPI Stages (range {}–{} step {}, enabled: {}, active: Stage {}):",
        snap.spec.dpi_min,
        snap.spec.dpi_max,
        snap.spec.dpi_step,
        snap.dpi.enabled_count,
        snap.dpi.active_stage + 1
    );
    for (i, st) in snap.dpi.stages.iter().enumerate() {
        let active = if i as u8 == snap.dpi.active_stage { "<-- active" } else { "" };
        let enabled = if (i as u8) < snap.dpi.enabled_count { "ON " } else { "OFF" };
        println!("  Stage {} [{}]: X={} Y={} {}", i + 1, enabled, st.x, st.y, active);
    }

    let perf = snap.performance;
    println!("\nPerformance & Sensor:");
    println!("  Polling Rate:     {}", perf.polling_rate);
    if snap.spec.supports_rf_strategy {
        println!("  RF Strategy:      {}", perf.rf_strategy.label());
    }
    if snap.spec.supports_comm_protocol {
        println!("  Comm Protocol:    {}", perf.comm_protocol.label());
    }
    if let Some(min_tenths) = snap.spec.lod_min_tenths {
        println!(
            "  Lift-Off Dist:    {:.1} mm (step {})",
            perf.lod_mm_for(min_tenths),
            perf.lod_step
        );
    }
    if snap.spec.supports_sensor_tuning {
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
    }

    println!("\nButton Mappings ({} buttons):", snap.buttons.len());
    for (btn, act) in &snap.buttons {
        println!("  {:18} (idx {:2}): {}", btn.label(), btn.hardware_index(), act.display_label());
    }

    if let Some(t) = snap.telemetry {
        println!(
            "\nBattery: {}% ({})",
            t.battery_percent,
            t.battery_status.label()
        );
    } else {
        println!("\nWaiting up to 4 seconds for passive telemetry...");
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
            println!("No passive telemetry packet arrived in 4s (move mouse or press DPI button to trigger).");
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detected_device_labels_disambiguate_duplicates() {
        let (vt3, _) = lookup_by_vid_pid(RAPOO_VID, 0x1412).unwrap();
        let (mt760, _) = lookup_by_vid_pid(RAPOO_VID, 0x1870).unwrap();

        // Two distinct models
        let mixed = vec![
            DetectedDevice {
                path: "/dev/hidraw6".into(),
                spec: vt3,
                mode: ConnectionMode::Wireless,
                pid: 0x1412,
                is_known: true,
            },
            DetectedDevice {
                path: "/dev/hidraw9".into(),
                spec: mt760,
                mode: ConnectionMode::Wired,
                pid: 0x4500,
                is_known: true,
            },
        ];
        assert_eq!(
            DetectedDevice::display_labels(&mixed),
            vec!["Rapoo VT3 · 2.4G", "Rapoo MT760L · Wired"]
        );

        // Same model wired + wireless
        let dual_mode = vec![
            DetectedDevice {
                path: "/dev/hidraw6".into(),
                spec: vt3,
                mode: ConnectionMode::Wired,
                pid: 0x4612,
                is_known: true,
            },
            DetectedDevice {
                path: "/dev/hidraw8".into(),
                spec: vt3,
                mode: ConnectionMode::Wireless,
                pid: 0x1412,
                is_known: true,
            },
        ];
        assert_eq!(
            DetectedDevice::display_labels(&dual_mode),
            vec!["Rapoo VT3 (Wired)", "Rapoo VT3 (2.4G)"]
        );

        // Two identical mice in the same mode
        let twin = vec![
            DetectedDevice {
                path: "/dev/hidraw6".into(),
                spec: vt3,
                mode: ConnectionMode::Wireless,
                pid: 0x1412,
                is_known: true,
            },
            DetectedDevice {
                path: "/dev/hidraw9".into(),
                spec: vt3,
                mode: ConnectionMode::Wireless,
                pid: 0x1412,
                is_known: true,
            },
        ];
        assert_eq!(
            DetectedDevice::display_labels(&twin),
            vec!["Rapoo VT3 (2.4G #1)", "Rapoo VT3 (2.4G #2)"]
        );
    }
}
