pub mod catalog;
pub mod codec;
pub mod keycodes;

use std::fmt;

use self::catalog::MouseModelSpec;

/// Rapoo USB Vendor ID.
pub const RAPOO_VID: u16 = 0x24AE;

/// Vendor-defined HID Usage Page used for VT_nrf54L configuration & telemetry.
pub const VENDOR_USAGE_PAGE: u16 = 0xFF00;

/// Secondary configuration/telemetry Usage ID (matches AHUB `type: "default"` filter).
pub const VENDOR_USAGE_CONFIG: u16 = 0x0002;

/// Output command collection Usage ID on split-TLC interfaces (Report `0x06` / `0xBA`).
pub const VENDOR_USAGE_OUTPUT: u16 = 0x000E;

/// Feature ACK collection Usage ID on split-TLC interfaces (Report `0x08`).
pub const VENDOR_USAGE_FEATURE: u16 = 0x000F;

/// HID Report IDs on interface 1 (`0xFF00:0x0002`).
pub const REPORT_ID_COMMAND: u8 = 0x06;
pub const REPORT_ID_TELEMETRY: u8 = 0x07;
pub const REPORT_ID_FEATURE_ACK: u8 = 0x08;

/// Exact HID packet sizes including the 1-byte Report ID prefix.
pub const COMMAND_REPORT_LEN: usize = 33; // 1B report ID + 32B payload
pub const FEATURE_ACK_REPORT_LEN: usize = 33; // 1B report ID + 32B payload
pub const TELEMETRY_REPORT_LEN: usize = 19; // 1B report ID + 18B payload

/// EEPROM command opcodes.
pub const CMD_READ_EEPROM: u8 = 0xA4;
pub const CMD_WRITE_EEPROM: u8 = 0xA5;

/// Feature report ACK status bytes.
pub const ACK_OK: u8 = 0x01;
pub const ACK_BUSY: u8 = 0x02;

pub const DPI_MAX_STAGES: usize = 7;

pub const SENSOR_ANGLE_MIN: i8 = -30;
pub const SENSOR_ANGLE_MAX: i8 = 30;
pub const DEBOUNCE_MAX_MS: u8 = 32;
pub const SLEEP_TIME_MIN_MIN: u8 = 2;
pub const SLEEP_TIME_MAX_MIN: u8 = 120;
pub const SLEEP_TIME_OFF: u8 = 255;

/// Global EEPROM address for the active onboard profile index (`0..=7`).
pub const ADDR_CONFIG_CURRENT: u32 = 0x0000_010C; // [12, 1, 0, 0]

/// Global EEPROM address for Wireless Communication Protocol (`0` = Turbo, `2` = Initial).
pub const ADDR_RF_PROTOCOL: u32 = 0x0000_0060; // [96, 0, 0, 0]

#[cfg(test)]
pub const fn slot_base(slot: u8) -> u32 {
    let clamped = if slot >= 8 { 0 } else { slot as u32 };
    1536 + clamped * 1024
}

#[cfg(test)]
pub const fn addr_button(slot: u8, button_index: u8) -> u32 {
    slot_base(slot) + (button_index as u32) * 4
}

#[cfg(test)]
pub const fn addr_polling_rate(slot: u8) -> u32 {
    slot_base(slot) + 640
}

#[cfg(test)]
pub const fn addr_dpi_x_list(slot: u8) -> u32 {
    slot_base(slot) + 648
}

#[cfg(test)]
pub const fn addr_rf_strategy(slot: u8) -> u32 {
    slot_base(slot) + 728
}

/// Active transport mode of the VT3 Gen 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConnectionMode {
    Wireless,
    Wired,
}

impl ConnectionMode {
    /// Routing byte placed in byte 0 of Report ID `0x06` commands.
    pub const fn command_routing_byte(self) -> u8 {
        match self {
            Self::Wireless => 0xA5, // 165
            Self::Wired => 0xFF,    // 255
        }
    }

    /// Inter-poll wait in milliseconds between Output Report `0x06` and Feature Report `0x08`.
    pub const fn poll_delay_ms(self) -> u64 {
        match self {
            Self::Wireless => 10,
            Self::Wired => 1,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Wireless => "2.4 GHz Wireless",
            Self::Wired => "Wired USB-C",
        }
    }
}

/// Native hardware polling rates supported by the VT3 Gen 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PollingRate {
    Hz125,
    Hz250,
    Hz500,
    Hz1000,
    Hz2000,
    Hz4000,
    Hz8000,
}

impl PollingRate {
    #[cfg(test)]
    pub const ALL: [Self; 7] = [
        Self::Hz125,
        Self::Hz250,
        Self::Hz500,
        Self::Hz1000,
        Self::Hz2000,
        Self::Hz4000,
        Self::Hz8000,
    ];

    pub const fn to_protocol(self) -> u8 {
        match self {
            Self::Hz125 => 8,
            Self::Hz250 => 4,
            Self::Hz500 => 2,
            Self::Hz1000 => 1,
            Self::Hz2000 => 132,
            Self::Hz4000 => 130,
            Self::Hz8000 => 129,
        }
    }

    pub const fn from_protocol(byte: u8) -> Option<Self> {
        match byte {
            8 => Some(Self::Hz125),
            4 => Some(Self::Hz250),
            2 => Some(Self::Hz500),
            1 => Some(Self::Hz1000),
            132 => Some(Self::Hz2000),
            130 => Some(Self::Hz4000),
            129 => Some(Self::Hz8000),
            _ => None,
        }
    }

    /// CH584 driver polling rate encoding (`0..=3`).
    pub const fn to_ch584(self) -> u8 {
        match self {
            Self::Hz125 => 0,
            Self::Hz250 => 1,
            Self::Hz500 => 2,
            Self::Hz1000 | Self::Hz2000 | Self::Hz4000 | Self::Hz8000 => 3,
        }
    }

    pub const fn from_ch584(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::Hz125),
            1 => Some(Self::Hz250),
            2 => Some(Self::Hz500),
            3 => Some(Self::Hz1000),
            _ => None,
        }
    }

    /// Telink 3228C Vision AP polling rate slot (`0..=6`).
    pub const fn to_3228c(self) -> u8 {
        match self {
            Self::Hz125 => 0,
            Self::Hz250 => 1,
            Self::Hz500 => 2,
            Self::Hz1000 => 3,
            Self::Hz2000 => 4,
            Self::Hz4000 => 5,
            Self::Hz8000 => 6,
        }
    }

    pub const fn from_3228c(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::Hz125),
            1 => Some(Self::Hz250),
            2 => Some(Self::Hz500),
            3 => Some(Self::Hz1000),
            4 => Some(Self::Hz2000),
            5 => Some(Self::Hz4000),
            6 => Some(Self::Hz8000),
            _ => None,
        }
    }

    pub const fn hz(self) -> u16 {
        match self {
            Self::Hz125 => 125,
            Self::Hz250 => 250,
            Self::Hz500 => 500,
            Self::Hz1000 => 1000,
            Self::Hz2000 => 2000,
            Self::Hz4000 => 4000,
            Self::Hz8000 => 8000,
        }
    }

    pub const fn latency_label(self) -> &'static str {
        match self {
            Self::Hz125 => "8.0 ms",
            Self::Hz250 => "4.0 ms",
            Self::Hz500 => "2.0 ms",
            Self::Hz1000 => "1.0 ms",
            Self::Hz2000 => "0.5 ms",
            Self::Hz4000 => "0.25 ms",
            Self::Hz8000 => "0.125 ms",
        }
    }

    pub const fn battery_hint(self) -> &'static str {
        match self {
            Self::Hz125 | Self::Hz250 => "Max battery",
            Self::Hz500 | Self::Hz1000 => "Balanced",
            Self::Hz2000 => "High draw",
            Self::Hz4000 => "Very high draw",
            Self::Hz8000 => "Ultra draw",
        }
    }
}

impl fmt::Display for PollingRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} Hz", self.hz())
    }
}

/// Clamp and snap a DPI value to arbitrary sensor bounds `(min, max, step)`.
pub fn clamp_dpi_for(val: u16, min: u16, max: u16, step: u16) -> u16 {
    let clamped = val.clamp(min, max);
    if step <= 1 {
        return clamped;
    }
    let offset = clamped.saturating_sub(min);
    let snapped = min.saturating_add(((offset + step / 2) / step) * step);
    snapped.clamp(min, max)
}

/// Clamp and snap a DPI value to default PAW3398 bounds (50..=26000, step 50).
#[cfg(test)]
pub fn clamp_dpi(val: u16) -> u16 {
    clamp_dpi_for(val, 50, 26_000, 50)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpiStage {
    pub x: u16,
    pub y: u16,
}

impl DpiStage {
    pub fn independent_xy(&self) -> bool {
        self.x != self.y
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DpiConfig {
    pub stages: [DpiStage; DPI_MAX_STAGES],
    /// Number of enabled stages (`1..=7`).
    pub enabled_count: u8,
    /// Currently active stage index (`0..=6`).
    pub active_stage: u8,
}

impl Default for DpiConfig {
    fn default() -> Self {
        Self {
            stages: [
                DpiStage { x: 400, y: 400 },
                DpiStage { x: 800, y: 800 },
                DpiStage { x: 1200, y: 1200 },
                DpiStage { x: 1600, y: 1600 },
                DpiStage { x: 3200, y: 3200 },
                DpiStage { x: 6400, y: 6400 },
                DpiStage { x: 26000, y: 26000 },
            ],
            enabled_count: 5,
            active_stage: 1,
        }
    }
}

/// Wireless RF transmit power strategy (`RF_STRENGTHEN_SWITCH`, per profile slot).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RfStrategy {
    Adaptive, // 0
    MaxRf,    // 1
}

impl RfStrategy {
    pub const ALL: [Self; 2] = [Self::Adaptive, Self::MaxRf];

    pub const fn to_protocol(self) -> u8 {
        match self {
            Self::Adaptive => 0,
            Self::MaxRf => 1,
        }
    }

    pub const fn from_protocol(byte: u8) -> Self {
        match byte {
            1 => Self::MaxRf,
            _ => Self::Adaptive,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Adaptive => "Adaptive",
            Self::MaxRf => "Maximum RF",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Adaptive => {
                "Intelligently adjusts RF power based on signal strength for better battery life"
            }
            Self::MaxRf => "Maintains full RF transmit power for stronger interference resistance",
        }
    }
}

/// Wireless communication protocol mode (`RF_PROTOCOL_SETTING`, global register `0x0060`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommProtocol {
    Turbo,   // 0
    Initial, // 2
}

impl CommProtocol {
    pub const ALL: [Self; 2] = [Self::Turbo, Self::Initial];

    pub const fn to_protocol(self) -> u8 {
        match self {
            Self::Turbo => 0,
            Self::Initial => 2,
        }
    }

    pub const fn from_protocol(byte: u8) -> Self {
        match byte {
            2 => Self::Initial,
            _ => Self::Turbo,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Turbo => "Turbo Protocol",
            Self::Initial => "Initial Protocol",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Turbo => "High-efficiency Turbo wireless packet protocol",
            Self::Initial => "Standard initial wireless packet protocol",
        }
    }
}

/// Sensor & performance toggles stored per onboard profile slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerformanceConfig {
    pub polling_rate: PollingRate,
    pub rf_strategy: RfStrategy,
    pub comm_protocol: CommProtocol,
    /// Lift-Off Distance raw firmware code (`1..=11` -> `1.0mm..=2.0mm` in `0.1mm` steps).
    pub lod_step: u8,
    pub motion_sync: bool,
    pub angle_snapping: bool,
    pub ripple_control: bool,
    /// Sensor rotation angle in degrees (`-30..=30`).
    pub sensor_angle: i8,
    /// Key press debounce delay in ms (`0..=32`).
    pub debounce_press_ms: u8,
    /// Key release debounce delay in ms (`0..=32`).
    pub debounce_release_ms: u8,
    /// Wireless sleep timeout in minutes (`2..=120`), or `255` = disabled.
    pub sleep_time_min: u8,
}

impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            polling_rate: PollingRate::Hz1000,
            rf_strategy: RfStrategy::Adaptive,
            comm_protocol: CommProtocol::Turbo,
            lod_step: 1, // 1.0 mm
            motion_sync: false,
            angle_snapping: false,
            ripple_control: false,
            sensor_angle: 0,
            debounce_press_ms: 0,
            debounce_release_ms: 0,
            sleep_time_min: 10,
        }
    }
}

impl PerformanceConfig {
    pub fn lod_mm_for(&self, min_tenths: u8) -> f32 {
        let clamped = self.lod_step.clamp(1, 11);
        (min_tenths as f32 + (clamped - 1) as f32) / 10.0
    }
}

/// All programmable physical buttons across Rapoo mice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhysicalButton {
    Left,
    Middle,
    Right,
    DpiPlus,
    DpiMinus,
    Forward,
    Back,
    ScrollLeft,
    ScrollRight,
    ScrollUp,
    ScrollDown,
    DiyBottom,
}

impl PhysicalButton {
    /// Firmware EEPROM slot index (`MOUSE_KEY_LIST[slot][index]`).
    pub const fn hardware_index(self) -> u8 {
        match self {
            Self::Left => 0,
            Self::Middle => 1,
            Self::Right => 2,
            Self::DpiPlus => 3,
            Self::DpiMinus => 4,
            Self::Forward => 5,
            Self::Back => 6,
            Self::ScrollLeft => 7,
            Self::ScrollRight => 8,
            Self::ScrollUp => 9,
            Self::ScrollDown => 10,
            Self::DiyBottom => 13,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "Left Click",
            Self::Middle => "Middle Click",
            Self::Right => "Right Click",
            Self::DpiPlus => "DPI +",
            Self::DpiMinus => "DPI -",
            Self::Forward => "Side Forward",
            Self::Back => "Side Back",
            Self::ScrollLeft => "Thumb Wheel Left",
            Self::ScrollRight => "Thumb Wheel Right",
            Self::ScrollUp => "Scroll Up",
            Self::ScrollDown => "Scroll Down",
            Self::DiyBottom => "Bottom DIY",
        }
    }

    pub const fn group(self) -> &'static str {
        match self {
            Self::Left | Self::Right | Self::Middle => "Primary",
            Self::Forward | Self::Back => "Side",
            Self::DpiPlus | Self::DpiMinus => "Top",
            Self::ScrollUp | Self::ScrollDown | Self::ScrollLeft | Self::ScrollRight => "Wheel",
            Self::DiyBottom => "Base",
        }
    }

    /// Factory default 4-byte action mapping (from AHUB `ny` table).
    pub const fn default_action(self) -> ButtonAction {
        match self {
            Self::Left => ButtonAction::Mouse {
                mask: MouseButtonMask::LEFT,
                double_click: false,
            },
            Self::Middle => ButtonAction::Mouse {
                mask: MouseButtonMask::MIDDLE,
                double_click: false,
            },
            Self::Right => ButtonAction::Mouse {
                mask: MouseButtonMask::RIGHT,
                double_click: false,
            },
            Self::DpiPlus => ButtonAction::Dpi(DpiAction::Increase),
            Self::DpiMinus => ButtonAction::Dpi(DpiAction::Decrease),
            Self::Forward => ButtonAction::Mouse {
                mask: MouseButtonMask::FORWARD,
                double_click: false,
            },
            Self::Back => ButtonAction::Mouse {
                mask: MouseButtonMask::BACK,
                double_click: false,
            },
            Self::ScrollLeft => ButtonAction::HorizontalWheel {
                direction: WheelDirection::UpOrLeft,
            },
            Self::ScrollRight => ButtonAction::HorizontalWheel {
                direction: WheelDirection::DownOrRight,
            },
            Self::ScrollUp => ButtonAction::Default,
            Self::ScrollDown => ButtonAction::Default,
            Self::DiyBottom => ButtonAction::Diy(DiyAction::PollingRateSwitch),
        }
    }
}

/// Bitmask constants for `ButtonAction::Mouse`.
pub struct MouseButtonMask;
impl MouseButtonMask {
    pub const LEFT: u8 = 1 << 0;
    pub const RIGHT: u8 = 1 << 1;
    pub const MIDDLE: u8 = 1 << 2;
    pub const BACK: u8 = 1 << 3;
    pub const FORWARD: u8 = 1 << 4;
}

/// Modifier bitmask for `ButtonAction::KeyCombo` (standard USB HID modifier byte).
pub struct ModifierMask;
impl ModifierMask {
    pub const LEFT_CTRL: u8 = 1 << 0;
    pub const LEFT_SHIFT: u8 = 1 << 1;
    pub const LEFT_ALT: u8 = 1 << 2;
    pub const LEFT_GUI: u8 = 1 << 3;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpiAction {
    CycleUp,   // 3
    CycleDown, // 4
    Increase,  // 5
    Decrease,  // 6
}

impl DpiAction {
    pub const fn to_protocol(self) -> u8 {
        match self {
            Self::CycleUp => 3,
            Self::CycleDown => 4,
            Self::Increase => 5,
            Self::Decrease => 6,
        }
    }

    pub const fn from_protocol(v: u8) -> Option<Self> {
        match v {
            3 => Some(Self::CycleUp),
            4 => Some(Self::CycleDown),
            5 => Some(Self::Increase),
            6 => Some(Self::Decrease),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::CycleUp => "DPI Cycle +",
            Self::CycleDown => "DPI Cycle -",
            Self::Increase => "DPI +",
            Self::Decrease => "DPI -",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialAction {
    Sniper, // 1
    Fire,   // 2
}

impl SpecialAction {
    pub const fn to_protocol(self) -> u8 {
        match self {
            Self::Sniper => 1,
            Self::Fire => 2,
        }
    }

    pub const fn from_protocol(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Sniper),
            2 => Some(Self::Fire),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Sniper => "Sniper Button",
            Self::Fire => "Fire Button",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiyAction {
    PollingRateSwitch, // 0
    ProfileCycle,      // 2
}

impl DiyAction {
    pub const fn to_protocol(self) -> u8 {
        match self {
            Self::PollingRateSwitch => 0,
            Self::ProfileCycle => 2,
        }
    }

    pub const fn from_protocol(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::PollingRateSwitch),
            2 => Some(Self::ProfileCycle),
            _ => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::PollingRateSwitch => "Polling Rate Switch",
            Self::ProfileCycle => "Profile Cycle",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelDirection {
    UpOrLeft,
    DownOrRight,
}

/// Hardware action assigned to a physical mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonAction {
    Mouse {
        mask: u8,
        double_click: bool,
    },
    Keyboard {
        hid_key: u8,
    },
    KeyCombo {
        modifiers: u8,
        key1: u8,
        key2: u8,
    },
    Media {
        consumer_code: u16,
    },
    Dpi(DpiAction),
    Special {
        action: SpecialAction,
        fire_type: u8,
    },
    Diy(DiyAction),
    VerticalWheel {
        direction: WheelDirection,
    },
    HorizontalWheel {
        direction: WheelDirection,
    },
    Disable,
    Default,
    Raw([u8; 4]),
}

impl ButtonAction {
    pub fn display_label(&self) -> String {
        match *self {
            Self::Mouse { mask, double_click } => {
                let base = match mask {
                    MouseButtonMask::LEFT => "Left Click",
                    MouseButtonMask::RIGHT => "Right Click",
                    MouseButtonMask::MIDDLE => "Middle Click",
                    MouseButtonMask::BACK => "Back",
                    MouseButtonMask::FORWARD => "Forward",
                    _ => "Mouse Combo",
                };
                if double_click {
                    format!("Double {base}")
                } else {
                    base.to_string()
                }
            }
            Self::Keyboard { hid_key } => {
                format!("Key: {}", keycodes::hid_key_label(hid_key))
            }
            Self::KeyCombo {
                modifiers,
                key1,
                key2,
            } => {
                let mut parts = Vec::new();
                if modifiers & ModifierMask::LEFT_CTRL != 0 {
                    parts.push("Ctrl".to_string());
                }
                if modifiers & ModifierMask::LEFT_SHIFT != 0 {
                    parts.push("Shift".to_string());
                }
                if modifiers & ModifierMask::LEFT_ALT != 0 {
                    parts.push("Alt".to_string());
                }
                if modifiers & ModifierMask::LEFT_GUI != 0 {
                    parts.push("Super".to_string());
                }
                if key1 != 0 {
                    parts.push(keycodes::hid_key_label(key1).to_string());
                }
                if key2 != 0 {
                    parts.push(keycodes::hid_key_label(key2).to_string());
                }
                if parts.is_empty() {
                    "Key Combo".to_string()
                } else {
                    parts.join(" + ")
                }
            }
            Self::Media { consumer_code } => keycodes::media_label(consumer_code).to_string(),
            Self::Dpi(action) => action.label().to_string(),
            Self::Special { action, .. } => action.label().to_string(),
            Self::Diy(action) => action.label().to_string(),
            Self::VerticalWheel { direction } => match direction {
                WheelDirection::UpOrLeft => "Scroll Up".to_string(),
                WheelDirection::DownOrRight => "Scroll Down".to_string(),
            },
            Self::HorizontalWheel { direction } => match direction {
                WheelDirection::UpOrLeft => "Scroll Left".to_string(),
                WheelDirection::DownOrRight => "Scroll Right".to_string(),
            },
            Self::Disable => "Disabled".to_string(),
            Self::Default => "Default".to_string(),
            Self::Raw(bytes) => format!(
                "Custom ({:02X} {:02X} {:02X} {:02X})",
                bytes[0], bytes[1], bytes[2], bytes[3]
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryStatus {
    Unknown,
    Discharging,
    Charging,
    Full,
}

impl BatteryStatus {
    pub const fn from_protocol(v: u8) -> Self {
        match v {
            1 => Self::Discharging,
            2 => Self::Charging,
            3 => Self::Full,
            _ => Self::Unknown,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Discharging => "On Battery",
            Self::Charging => "Charging",
            Self::Full => "Charged",
        }
    }
}

/// Live telemetry pushed asynchronously by the mouse over Report ID `0x07`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TelemetrySnapshot {
    pub con_protocol: u8,
    pub active_dpi_stage: u8,
    pub active_x_dpi: u16,
    pub active_y_dpi: u16,
    pub battery_status: BatteryStatus,
    pub battery_percent: u8,
    pub polling_rate: Option<PollingRate>,
    pub active_profile: Option<u8>,
    pub rf_connected: Option<bool>,
}

/// Metadata for an onboard profile slot (`0..=7`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSlotInfo {
    pub index: u8,
    pub name: String,
}

/// Complete state of a connected Rapoo mouse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSnapshot {
    pub path: String,
    pub spec: &'static MouseModelSpec,
    pub pid: u16,
    pub connection_mode: ConnectionMode,
    pub active_profile: u8,
    pub profiles: Vec<ProfileSlotInfo>,
    pub dpi: DpiConfig,
    pub performance: PerformanceConfig,
    pub buttons: Vec<(PhysicalButton, ButtonAction)>,
    pub telemetry: Option<TelemetrySnapshot>,
}
