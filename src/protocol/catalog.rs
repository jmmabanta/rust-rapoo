//! Complete catalog of Rapoo mice supported by `hub.rapoo.com` (AHUB 2.0).
//!
//! Covers all 93 mouse models across the 5 Rapoo protocol families:
//! - `Nrf54L` (82 models: VT0–VT9 Gen 2/V2/Gen-3, LM20RT, ESM6xx)
//! - `Ch584` (2 models: VT1 SE, VT7 SE)
//! - `Telink8273` (7 models: MT550L, MT560, MT750 PLUS, MT760 series, MT770L)
//! - `Telink8373` (1 model: M510 Silent)
//! - `Telink3228C` (1 model: VT2 ULTRA V2)

use super::{ConnectionMode, PhysicalButton, PollingRate, RAPOO_VID};

/// Underlying HID firmware protocol family used by a Rapoo mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverKind {
    /// Nordic nRF54L15 / nRF54LM20 (Report 0x06/0x08/0x07, 8 profiles, 1024B slot stride).
    Nrf54L,
    /// WCH CH584 (Report 0x06/0x08/0x07, 4 profiles, 256B slot stride, 0..=3 polling codes).
    Ch584,
    /// Telink 8273 office/MT series (Report 0xBA/0x08/0xBB, 1 profile, 50..4000 DPI).
    Telink8273,
    /// Telink 8373 M510 series (Report 0xBA opcodes 0xA1/0xA2, 0x08 ACK, 0xBC telemetry).
    Telink8373,
    /// Telink 3228C Vision AP (Report 0x04 checksummed frames on 0xFF1C:0x0092, 8 profiles).
    Telink3228C,
}

impl DriverKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Nrf54L => "VT_nrf54L",
            Self::Ch584 => "VT_CH584",
            Self::Telink8273 => "Telink8273",
            Self::Telink8373 => "Telink8373",
            Self::Telink3228C => "Telink3228C",
        }
    }
}

/// Complete hardware specification for a supported Rapoo mouse model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseModelSpec {
    pub model: &'static str,
    pub slug: &'static str,
    pub vid: u16,
    pub wired_pid: Option<u16>,
    pub wireless_pid: Option<u16>,
    pub driver: DriverKind,
    pub usage_page: u16,
    pub usage: u16,
    pub dpi_min: u16,
    pub dpi_max: u16,
    pub dpi_step: u16,
    pub independent_xy: bool,
    /// Minimum Lift-Off Distance in tenths of a millimeter (e.g. `Some(10)` => 1.0..2.0 mm, `Some(7)` => 0.7..1.7 mm).
    pub lod_min_tenths: Option<u8>,
    pub profile_slots: u8,
    pub polling_rates: &'static [PollingRate],
    pub supports_sensor_tuning: bool,
    pub supports_rf_strategy: bool,
    pub supports_comm_protocol: bool,
    pub buttons: &'static [PhysicalButton],
}

impl MouseModelSpec {
    pub fn all_pids(&self) -> Vec<u16> {
        let mut pids = Vec::with_capacity(2);
        if let Some(p) = self.wired_pid {
            pids.push(p);
        }
        if let Some(p) = self.wireless_pid && !pids.contains(&p) {
            pids.push(p);
        }
        pids
    }

    pub fn connection_mode_for_pid(&self, pid: u16) -> Option<ConnectionMode> {
        if self.wired_pid == Some(pid) {
            Some(ConnectionMode::Wired)
        } else if self.wireless_pid == Some(pid) {
            Some(ConnectionMode::Wireless)
        } else {
            None
        }
    }
}

const POLLING_RATES_8K: &[PollingRate] = &[
    PollingRate::Hz125,
    PollingRate::Hz250,
    PollingRate::Hz500,
    PollingRate::Hz1000,
    PollingRate::Hz2000,
    PollingRate::Hz4000,
    PollingRate::Hz8000,
];

const POLLING_RATES_1K: &[PollingRate] = &[
    PollingRate::Hz125,
    PollingRate::Hz250,
    PollingRate::Hz500,
    PollingRate::Hz1000,
];

const POLLING_RATES_500: &[PollingRate] = &[
    PollingRate::Hz125,
    PollingRate::Hz250,
    PollingRate::Hz500,
];

const BUTTONS_LAYOUT_0: &[PhysicalButton] = &[PhysicalButton::Left, PhysicalButton::Right, PhysicalButton::Middle, PhysicalButton::Forward, PhysicalButton::Back, PhysicalButton::DpiPlus, PhysicalButton::DpiMinus, PhysicalButton::ScrollUp, PhysicalButton::ScrollDown];
const BUTTONS_LAYOUT_1: &[PhysicalButton] = &[PhysicalButton::Left, PhysicalButton::Right, PhysicalButton::Middle, PhysicalButton::Forward, PhysicalButton::Back, PhysicalButton::DpiPlus, PhysicalButton::DpiMinus, PhysicalButton::ScrollUp, PhysicalButton::ScrollDown, PhysicalButton::ScrollLeft, PhysicalButton::ScrollRight];
const BUTTONS_LAYOUT_2: &[PhysicalButton] = &[PhysicalButton::Left, PhysicalButton::Right, PhysicalButton::Middle, PhysicalButton::Forward, PhysicalButton::Back, PhysicalButton::DpiPlus, PhysicalButton::DpiMinus, PhysicalButton::ScrollUp, PhysicalButton::ScrollDown, PhysicalButton::DiyBottom];
const BUTTONS_LAYOUT_3: &[PhysicalButton] = &[PhysicalButton::Left, PhysicalButton::Right, PhysicalButton::Middle, PhysicalButton::Forward, PhysicalButton::Back, PhysicalButton::DpiMinus, PhysicalButton::ScrollUp, PhysicalButton::ScrollDown];
const BUTTONS_LAYOUT_4: &[PhysicalButton] = &[PhysicalButton::Left, PhysicalButton::Right, PhysicalButton::Middle, PhysicalButton::Forward, PhysicalButton::Back, PhysicalButton::DpiMinus, PhysicalButton::ScrollUp, PhysicalButton::ScrollDown, PhysicalButton::ScrollLeft, PhysicalButton::ScrollRight];
const BUTTONS_LAYOUT_5: &[PhysicalButton] = &[PhysicalButton::Left, PhysicalButton::Right, PhysicalButton::Middle, PhysicalButton::Forward, PhysicalButton::Back, PhysicalButton::ScrollUp, PhysicalButton::ScrollDown, PhysicalButton::DiyBottom];

/// Safe fallback spec for unrecognized future Rapoo nRF54L mice (`24AE:*` with `0xFF00:0x0002`).
pub const GENERIC_NRF54L_SPEC: MouseModelSpec = MouseModelSpec {
    model: "Rapoo Gaming Mouse",
    slug: "rapoo-mouse",
    vid: RAPOO_VID,
    wired_pid: None,
    wireless_pid: None,
    driver: DriverKind::Nrf54L,
    usage_page: 0xFF00,
    usage: 0x0002,
    dpi_min: 50,
    dpi_max: 26_000,
    dpi_step: 50,
    independent_xy: true,
    lod_min_tenths: Some(10),
    profile_slots: 8,
    polling_rates: POLLING_RATES_8K,
    supports_sensor_tuning: true,
    supports_rf_strategy: true,
    supports_comm_protocol: true,
    buttons: &[
        PhysicalButton::Left,
        PhysicalButton::Right,
        PhysicalButton::Middle,
        PhysicalButton::Forward,
        PhysicalButton::Back,
        PhysicalButton::DpiPlus,
        PhysicalButton::DpiMinus,
        PhysicalButton::ScrollUp,
        PhysicalButton::ScrollDown,
        PhysicalButton::DiyBottom,
    ],
};

pub const MOUSE_CATALOG: &[MouseModelSpec] = &[
    MouseModelSpec { model: "ESM612ACE", slug: "esm612ace", vid: 0x24AE, wired_pid: Some(0x464D), wireless_pid: None, driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "ESM612MAX", slug: "esm612max", vid: 0x24AE, wired_pid: Some(0x4681), wireless_pid: None, driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "ESM612PRO", slug: "esm612pro", vid: 0x24AE, wired_pid: Some(0x4631), wireless_pid: None, driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "ESM622MAX", slug: "esm622max", vid: 0x24AE, wired_pid: Some(0x4637), wireless_pid: None, driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "ESM622PRO", slug: "esm622pro", vid: 0x24AE, wired_pid: Some(0x4632), wireless_pid: None, driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "ESM652PRO", slug: "esm652pro", vid: 0x24AE, wired_pid: Some(0x4633), wireless_pid: None, driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "ESM672MAX", slug: "esm672max", vid: 0x24AE, wired_pid: Some(0x4640), wireless_pid: None, driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "ESM672PRO", slug: "esm672pro", vid: 0x24AE, wired_pid: Some(0x4635), wireless_pid: None, driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "M510 Silent", slug: "m510-silent", vid: 0x24AE, wired_pid: None, wireless_pid: Some(0x18DF), driver: DriverKind::Telink8373, usage_page: 0xFF00, usage: 0x000E, dpi_min: 50, dpi_max: 4000, dpi_step: 10, independent_xy: false, lod_min_tenths: None, profile_slots: 2, polling_rates: POLLING_RATES_500, supports_sensor_tuning: false, supports_rf_strategy: false, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_3 },
    MouseModelSpec { model: "MT550L", slug: "mt550l", vid: 0x24AE, wired_pid: Some(0x4506), wireless_pid: Some(0x1874), driver: DriverKind::Telink8273, usage_page: 0xFF00, usage: 0x000E, dpi_min: 50, dpi_max: 4000, dpi_step: 50, independent_xy: false, lod_min_tenths: None, profile_slots: 1, polling_rates: POLLING_RATES_1K, supports_sensor_tuning: false, supports_rf_strategy: false, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_0 },
    MouseModelSpec { model: "MT560", slug: "mt560", vid: 0x24AE, wired_pid: Some(0x4504), wireless_pid: Some(0x1872), driver: DriverKind::Telink8273, usage_page: 0xFF00, usage: 0x000E, dpi_min: 50, dpi_max: 4000, dpi_step: 50, independent_xy: false, lod_min_tenths: None, profile_slots: 1, polling_rates: POLLING_RATES_1K, supports_sensor_tuning: false, supports_rf_strategy: false, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_4 },
    MouseModelSpec { model: "MT750 PLUS", slug: "mt750-plus", vid: 0x24AE, wired_pid: Some(0x4507), wireless_pid: Some(0x1876), driver: DriverKind::Telink8273, usage_page: 0xFF00, usage: 0x000E, dpi_min: 50, dpi_max: 4000, dpi_step: 50, independent_xy: false, lod_min_tenths: None, profile_slots: 1, polling_rates: POLLING_RATES_1K, supports_sensor_tuning: false, supports_rf_strategy: false, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_4 },
    MouseModelSpec { model: "MT760-Infinity", slug: "mt760-infinity", vid: 0x24AE, wired_pid: Some(0x4520), wireless_pid: Some(0x186C), driver: DriverKind::Telink8273, usage_page: 0xFF00, usage: 0x000E, dpi_min: 50, dpi_max: 4000, dpi_step: 50, independent_xy: false, lod_min_tenths: None, profile_slots: 1, polling_rates: POLLING_RATES_1K, supports_sensor_tuning: false, supports_rf_strategy: false, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_1 },
    MouseModelSpec { model: "MT760M", slug: "mt760m", vid: 0x24AE, wired_pid: Some(0x4503), wireless_pid: Some(0x1871), driver: DriverKind::Telink8273, usage_page: 0xFF00, usage: 0x000E, dpi_min: 50, dpi_max: 4000, dpi_step: 50, independent_xy: false, lod_min_tenths: None, profile_slots: 1, polling_rates: POLLING_RATES_1K, supports_sensor_tuning: false, supports_rf_strategy: false, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_1 },
    MouseModelSpec { model: "MT760L", slug: "mt760l", vid: 0x24AE, wired_pid: Some(0x4500), wireless_pid: Some(0x1870), driver: DriverKind::Telink8273, usage_page: 0xFF00, usage: 0x000E, dpi_min: 50, dpi_max: 4000, dpi_step: 50, independent_xy: false, lod_min_tenths: None, profile_slots: 1, polling_rates: POLLING_RATES_1K, supports_sensor_tuning: false, supports_rf_strategy: false, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_1 },
    MouseModelSpec { model: "MT770L", slug: "mt770l", vid: 0x24AE, wired_pid: Some(0x4C00), wireless_pid: Some(0x1C00), driver: DriverKind::Telink8273, usage_page: 0xFF00, usage: 0x000E, dpi_min: 50, dpi_max: 4000, dpi_step: 50, independent_xy: false, lod_min_tenths: None, profile_slots: 1, polling_rates: POLLING_RATES_1K, supports_sensor_tuning: false, supports_rf_strategy: false, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_4 },
    MouseModelSpec { model: "VT0 MAX MASTER", slug: "vt0-max-master", vid: 0x24AE, wired_pid: Some(0x464A), wireless_pid: Some(0x144A), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT0 MAX", slug: "vt0-max", vid: 0x24AE, wired_pid: Some(0x4620), wireless_pid: Some(0x1420), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT0", slug: "vt0", vid: 0x24AE, wired_pid: Some(0x4610), wireless_pid: Some(0x1410), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT0 Air MAX", slug: "vt0-air-max", vid: 0x24AE, wired_pid: Some(0x46A1), wireless_pid: Some(0x14A1), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT1 MAX", slug: "vt1-max", vid: 0x24AE, wired_pid: Some(0x4644), wireless_pid: Some(0x1444), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT1 SE", slug: "vt1-se", vid: 0x24AE, wired_pid: Some(0x4A11), wireless_pid: Some(0x1A11), driver: DriverKind::Ch584, usage_page: 0xFF00, usage: 0x000F, dpi_min: 50, dpi_max: 12000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 4, polling_rates: POLLING_RATES_1K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT1", slug: "vt1", vid: 0x24AE, wired_pid: Some(0x4615), wireless_pid: Some(0x1415), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT1S MAX V2", slug: "vt1s-max-v2", vid: 0x24AE, wired_pid: Some(0x4B0A), wireless_pid: Some(0x1B0A), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT1S V2", slug: "vt1s-v2", vid: 0x24AE, wired_pid: Some(0x466A), wireless_pid: Some(0x146A), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2 MAX GEN-3", slug: "vt2-max-gen-3", vid: 0x24AE, wired_pid: Some(0x4B17), wireless_pid: Some(0x1B17), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT2 MAX MASTER V2", slug: "vt2-max-master-v2", vid: 0x24AE, wired_pid: Some(0x4675), wireless_pid: Some(0x1475), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2 MAX V2", slug: "vt2-max-v2", vid: 0x24AE, wired_pid: Some(0x4B09), wireless_pid: Some(0x1B09), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2 MAX", slug: "vt2-max", vid: 0x24AE, wired_pid: Some(0x4623), wireless_pid: Some(0x1423), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT2 RT MASTER V2", slug: "vt2-rt-master-v2", vid: 0x24AE, wired_pid: Some(0x4B21), wireless_pid: Some(0x1B21), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2 RT V2", slug: "vt2-rt-v2", vid: 0x24AE, wired_pid: Some(0x4B20), wireless_pid: Some(0x1B20), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2 ULTRA V2", slug: "vt2-ultra-v2", vid: 0x24AE, wired_pid: Some(0x4672), wireless_pid: Some(0x1472), driver: DriverKind::Telink3228C, usage_page: 0xFF1C, usage: 0x0092, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2 V2", slug: "vt2-v2", vid: 0x24AE, wired_pid: Some(0x4668), wireless_pid: Some(0x1468), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2", slug: "vt2", vid: 0x24AE, wired_pid: Some(0x4622), wireless_pid: Some(0x1422), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT2 Air MAX V2", slug: "vt2-air-max-v2", vid: 0x24AE, wired_pid: Some(0x4B12), wireless_pid: Some(0x1B12), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2K MAX", slug: "vt2k-max", vid: 0x24AE, wired_pid: Some(0x46A4), wireless_pid: Some(0x14A4), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT2S MAX MASTER V2", slug: "vt2s-max-master-v2", vid: 0x24AE, wired_pid: Some(0x4676), wireless_pid: Some(0x1476), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2S MAX V2", slug: "vt2s-max-v2", vid: 0x24AE, wired_pid: Some(0x4B04), wireless_pid: Some(0x1B04), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2S V2", slug: "vt2s-v2", vid: 0x24AE, wired_pid: Some(0x465D), wireless_pid: Some(0x145D), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT2S Air MAX V2", slug: "vt2s-air-max-v2", vid: 0x24AE, wired_pid: Some(0x4B13), wireless_pid: Some(0x1B13), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT3 MAX GEN-3", slug: "vt3-max-gen-3", vid: 0x24AE, wired_pid: Some(0x4B18), wireless_pid: Some(0x1B18), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT3 MAX MASTER V2", slug: "vt3-max-master-v2", vid: 0x24AE, wired_pid: Some(0x466D), wireless_pid: Some(0x146D), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT3 MAX V2", slug: "vt3-max-v2", vid: 0x24AE, wired_pid: Some(0x4B06), wireless_pid: Some(0x1B06), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT3 MAX", slug: "vt3-max", vid: 0x24AE, wired_pid: Some(0x4617), wireless_pid: Some(0x1417), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT3 PRO V2", slug: "vt3-pro-v2", vid: 0x24AE, wired_pid: Some(0x46A5), wireless_pid: Some(0x14A5), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT3 V2", slug: "vt3-v2", vid: 0x24AE, wired_pid: Some(0x4662), wireless_pid: Some(0x1462), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT3", slug: "vt3", vid: 0x24AE, wired_pid: Some(0x4612), wireless_pid: Some(0x1412), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT3 Air MAX V2", slug: "vt3-air-max-v2", vid: 0x24AE, wired_pid: Some(0x4B0C), wireless_pid: Some(0x1B0C), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT3S MAX MASTER V2", slug: "vt3s-max-master-v2", vid: 0x24AE, wired_pid: Some(0x466E), wireless_pid: Some(0x146E), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT3S MAX MASTER", slug: "vt3s-max-master", vid: 0x24AE, wired_pid: Some(0x464B), wireless_pid: Some(0x144B), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT3S MAX V2", slug: "vt3s-max-v2", vid: 0x24AE, wired_pid: Some(0x4B07), wireless_pid: Some(0x1B07), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT3S MAX", slug: "vt3s-max", vid: 0x24AE, wired_pid: Some(0x4621), wireless_pid: Some(0x1421), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT3S PRO V2", slug: "vt3s-pro-v2", vid: 0x24AE, wired_pid: Some(0x46A6), wireless_pid: Some(0x14A6), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT3S V2", slug: "vt3s-v2", vid: 0x24AE, wired_pid: Some(0x4664), wireless_pid: Some(0x1464), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT3S", slug: "vt3s", vid: 0x24AE, wired_pid: Some(0x4611), wireless_pid: Some(0x1411), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT3S Air MAX V2", slug: "vt3s-air-max-v2", vid: 0x24AE, wired_pid: Some(0x4B0D), wireless_pid: Some(0x1B0D), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT3S Air Max", slug: "vt3s-air-max", vid: 0x24AE, wired_pid: Some(0x46A2), wireless_pid: Some(0x14A2), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT4 MAX MASTER V2", slug: "vt4-max-master-v2", vid: 0x24AE, wired_pid: Some(0x4677), wireless_pid: Some(0x1477), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT4 MAX V2", slug: "vt4-max-v2", vid: 0x24AE, wired_pid: Some(0x4B03), wireless_pid: Some(0x1B03), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT4 V2", slug: "vt4-v2", vid: 0x24AE, wired_pid: Some(0x465B), wireless_pid: Some(0x145B), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT4 Air MAX V2", slug: "vt4-air-max-v2", vid: 0x24AE, wired_pid: Some(0x4B14), wireless_pid: Some(0x1B14), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT6 MAX", slug: "vt6-max", vid: 0x24AE, wired_pid: Some(0x4652), wireless_pid: Some(0x1452), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT6", slug: "vt6", vid: 0x24AE, wired_pid: Some(0x4651), wireless_pid: Some(0x1451), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT7 MAX GEN-3", slug: "vt7-max-gen-3", vid: 0x24AE, wired_pid: Some(0x4B19), wireless_pid: Some(0x1B19), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT7 MAX MASTER V2", slug: "vt7-max-master-v2", vid: 0x24AE, wired_pid: Some(0x4670), wireless_pid: Some(0x1470), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT7 MAX V2", slug: "vt7-max-v2", vid: 0x24AE, wired_pid: Some(0x4B05), wireless_pid: Some(0x1B05), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT7 MAX", slug: "vt7-max", vid: 0x24AE, wired_pid: Some(0x4616), wireless_pid: Some(0x1416), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT7 PRO V2", slug: "vt7-pro-v2", vid: 0x24AE, wired_pid: Some(0x46A7), wireless_pid: Some(0x14A7), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT7 SE", slug: "vt7-se", vid: 0x24AE, wired_pid: Some(0x4A00), wireless_pid: Some(0x1A00), driver: DriverKind::Ch584, usage_page: 0xFF00, usage: 0x000F, dpi_min: 50, dpi_max: 12000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 4, polling_rates: POLLING_RATES_1K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: false, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT7 V2", slug: "vt7-v2", vid: 0x24AE, wired_pid: Some(0x4660), wireless_pid: Some(0x1460), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT7", slug: "vt7", vid: 0x24AE, wired_pid: Some(0x4613), wireless_pid: Some(0x1413), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT7 Air MAX V2", slug: "vt7-air-max-v2", vid: 0x24AE, wired_pid: Some(0x4B0E), wireless_pid: Some(0x1B0E), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT7S MAX MASTER V2", slug: "vt7s-max-master-v2", vid: 0x24AE, wired_pid: Some(0x4671), wireless_pid: Some(0x1471), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT7S MAX V2", slug: "vt7s-max-v2", vid: 0x24AE, wired_pid: Some(0x4B02), wireless_pid: Some(0x1B02), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT7S PRO V2", slug: "vt7s-pro-v2", vid: 0x24AE, wired_pid: Some(0x46A8), wireless_pid: Some(0x14A8), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT7S V2", slug: "vt7s-v2", vid: 0x24AE, wired_pid: Some(0x4659), wireless_pid: Some(0x1459), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT7S Air MAX V2", slug: "vt7s-air-max-v2", vid: 0x24AE, wired_pid: Some(0x4B0F), wireless_pid: Some(0x1B0F), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT8 MAX MASTER V2", slug: "vt8-max-master-v2", vid: 0x24AE, wired_pid: Some(0x4678), wireless_pid: Some(0x1478), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT8 MAX V2", slug: "vt8-max-v2", vid: 0x24AE, wired_pid: Some(0x4B0B), wireless_pid: Some(0x1B0B), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT8 V2", slug: "vt8-v2", vid: 0x24AE, wired_pid: Some(0x466C), wireless_pid: Some(0x146C), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT8 Air MAX V2", slug: "vt8-air-max-v2", vid: 0x24AE, wired_pid: Some(0x4B15), wireless_pid: Some(0x1B15), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT9 MAX MASTER V2", slug: "vt9-max-master-v2", vid: 0x24AE, wired_pid: Some(0x4673), wireless_pid: Some(0x1473), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT9 MAX V2", slug: "vt9-max-v2", vid: 0x24AE, wired_pid: Some(0x4B08), wireless_pid: Some(0x1B08), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT9 MAX", slug: "vt9-max", vid: 0x24AE, wired_pid: Some(0x4618), wireless_pid: Some(0x1418), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT9 PRO V2", slug: "vt9-pro-v2", vid: 0x24AE, wired_pid: Some(0x46A9), wireless_pid: Some(0x14A9), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT9 V2", slug: "vt9-v2", vid: 0x24AE, wired_pid: Some(0x4666), wireless_pid: Some(0x1466), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT9", slug: "vt9", vid: 0x24AE, wired_pid: Some(0x4614), wireless_pid: Some(0x1414), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 50, dpi_max: 26000, dpi_step: 50, independent_xy: true, lod_min_tenths: Some(10), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT9 Air MAX V2", slug: "vt9-air-max-v2", vid: 0x24AE, wired_pid: Some(0x4B10), wireless_pid: Some(0x1B10), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_2 },
    MouseModelSpec { model: "VT9S MAX MASTER V2", slug: "vt9s-max-master-v2", vid: 0x24AE, wired_pid: Some(0x4674), wireless_pid: Some(0x1474), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT9S MAX V2", slug: "vt9s-max-v2", vid: 0x24AE, wired_pid: Some(0x4B01), wireless_pid: Some(0x1B01), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT9S PRO V2", slug: "vt9s-pro-v2", vid: 0x24AE, wired_pid: Some(0x46AA), wireless_pid: Some(0x14AA), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT9S V2", slug: "vt9s-v2", vid: 0x24AE, wired_pid: Some(0x4653), wireless_pid: Some(0x1453), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 10, dpi_max: 45000, dpi_step: 10, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
    MouseModelSpec { model: "VT9S Air MAX V2", slug: "vt9s-air-max-v2", vid: 0x24AE, wired_pid: Some(0x4B11), wireless_pid: Some(0x1B11), driver: DriverKind::Nrf54L, usage_page: 0xFF00, usage: 0x0002, dpi_min: 1, dpi_max: 60000, dpi_step: 1, independent_xy: true, lod_min_tenths: Some(7), profile_slots: 8, polling_rates: POLLING_RATES_8K, supports_sensor_tuning: true, supports_rf_strategy: true, supports_comm_protocol: true, buttons: BUTTONS_LAYOUT_5 },
];

/// Look up a known Rapoo mouse model and connection mode by USB VID & PID.
pub fn lookup_by_vid_pid(vid: u16, pid: u16) -> Option<(&'static MouseModelSpec, ConnectionMode)> {
    if vid != RAPOO_VID {
        return None;
    }
    for spec in MOUSE_CATALOG {
        if let Some(mode) = spec.connection_mode_for_pid(pid) {
            return Some((spec, mode));
        }
    }
    None
}
