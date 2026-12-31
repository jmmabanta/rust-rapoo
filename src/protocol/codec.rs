use thiserror::Error;

use super::{
    ACK_BUSY, ACK_OK, BatteryStatus, ButtonAction, CMD_READ_EEPROM, CMD_WRITE_EEPROM,
    COMMAND_REPORT_LEN, ConnectionMode, DPI_MAX_STAGES, DiyAction, DpiAction, DpiStage,
    PollingRate, REPORT_ID_COMMAND, REPORT_ID_TELEMETRY, SpecialAction, TelemetrySnapshot,
    WheelDirection, clamp_dpi_for,
};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("payload length {0} exceeds maximum single-write capacity (24 bytes)")]
    WriteTooLong(usize),
    #[error("read length {0} exceeds maximum single-read capacity (28 bytes)")]
    ReadTooLong(usize),
    #[error("feature report too short: expected at least {expected} bytes, got {actual}")]
    ResponseTooShort { expected: usize, actual: usize },
    #[error("unexpected firmware ACK byte: 0x{0:02X}")]
    UnexpectedAck(u8),
}

/// Outcome of polling Feature Report `0x08` after an EEPROM read/write command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeatureAck<'a> {
    Busy,
    Ok(&'a [u8]),
}

/// Build a 33-byte HID Output Report (`Report ID 0x06`) to read `length` bytes from EEPROM.
pub fn build_read_eeprom_report(
    mode: ConnectionMode,
    addr: u32,
    length: u8,
) -> Result<[u8; COMMAND_REPORT_LEN], ProtocolError> {
    if length as usize > 28 {
        return Err(ProtocolError::ReadTooLong(length as usize));
    }
    let addr_bytes = addr.to_le_bytes();
    let mut buf = [0u8; COMMAND_REPORT_LEN];
    buf[0] = REPORT_ID_COMMAND;
    buf[1] = mode.command_routing_byte();
    buf[2] = CMD_READ_EEPROM;
    buf[3] = length;
    buf[4..8].copy_from_slice(&addr_bytes);
    Ok(buf)
}

/// Build a 33-byte HID Output Report (`Report ID 0x06`) to write `data` to EEPROM.
pub fn build_write_eeprom_report(
    mode: ConnectionMode,
    addr: u32,
    data: &[u8],
) -> Result<[u8; COMMAND_REPORT_LEN], ProtocolError> {
    if data.len() > 24 {
        return Err(ProtocolError::WriteTooLong(data.len()));
    }
    let addr_bytes = addr.to_le_bytes();
    let mut buf = [0u8; COMMAND_REPORT_LEN];
    buf[0] = REPORT_ID_COMMAND;
    buf[1] = mode.command_routing_byte();
    buf[2] = CMD_WRITE_EEPROM;
    buf[3] = data.len() as u8;
    buf[4..8].copy_from_slice(&addr_bytes);
    buf[8..8 + data.len()].copy_from_slice(data);
    Ok(buf)
}

/// Parse the 32-byte payload of Feature Report `0x08` (after stripping the leading Report ID byte `0x08`).
pub fn parse_feature_ack_payload<'a>(
    payload: &'a [u8],
    expected_data_len: usize,
) -> Result<FeatureAck<'a>, ProtocolError> {
    if payload.is_empty() {
        return Err(ProtocolError::ResponseTooShort {
            expected: 1,
            actual: 0,
        });
    }
    match payload[0] {
        ACK_BUSY => Ok(FeatureAck::Busy),
        ACK_OK => {
            let needed = 4 + expected_data_len;
            if payload.len() < needed {
                return Err(ProtocolError::ResponseTooShort {
                    expected: needed,
                    actual: payload.len(),
                });
            }
            Ok(FeatureAck::Ok(&payload[4..4 + expected_data_len]))
        }
        other => Err(ProtocolError::UnexpectedAck(other)),
    }
}

/// Decode 14-byte little-endian DPI arrays (X and Y) into 7 `DpiStage` entries clamped to sensor bounds.
pub fn decode_dpi_stages_for(
    x_bytes: &[u8],
    y_bytes: &[u8],
    min: u16,
    max: u16,
    step: u16,
) -> [DpiStage; DPI_MAX_STAGES] {
    let mut stages = [DpiStage { x: 800, y: 800 }; DPI_MAX_STAGES];
    for (i, stage) in stages.iter_mut().enumerate() {
        let off = i * 2;
        if off + 1 < x_bytes.len() {
            let x = u16::from_le_bytes([x_bytes[off], x_bytes[off + 1]]);
            stage.x = if x == 0 { 800 } else { clamp_dpi_for(x, min, max, step) };
        }
        if off + 1 < y_bytes.len() {
            let y = u16::from_le_bytes([y_bytes[off], y_bytes[off + 1]]);
            stage.y = if y == 0 {
                stage.x
            } else {
                clamp_dpi_for(y, min, max, step)
            };
        }
    }
    stages
}

/// Decode 14-byte little-endian DPI arrays using default PAW3398 bounds (50..=26000, step 50).
#[cfg_attr(not(test), allow(dead_code))]
pub fn decode_dpi_stages(x_bytes: &[u8], y_bytes: &[u8]) -> [DpiStage; DPI_MAX_STAGES] {
    decode_dpi_stages_for(x_bytes, y_bytes, 50, 26_000, 50)
}

/// Encode 7 `DpiStage` entries into separate 14-byte little-endian X and Y buffers.
#[cfg_attr(not(test), allow(dead_code))]
pub fn encode_dpi_stages(stages: &[DpiStage; DPI_MAX_STAGES]) -> ([u8; 14], [u8; 14]) {
    let mut x_buf = [0u8; 14];
    let mut y_buf = [0u8; 14];
    for (i, stage) in stages.iter().enumerate() {
        let x = clamp_dpi_for(stage.x, 50, 26_000, 50).to_le_bytes();
        let y = clamp_dpi_for(stage.y, 50, 26_000, 50).to_le_bytes();
        x_buf[i * 2] = x[0];
        x_buf[i * 2 + 1] = x[1];
        y_buf[i * 2] = y[0];
        y_buf[i * 2 + 1] = y[1];
    }
    (x_buf, y_buf)
}

// -----------------------------------------------------------------------------
// Telink 8273 (MT series) & Telink 8373 (M510) 32-byte `0xBA` EEPROM framing
// -----------------------------------------------------------------------------

pub const TELINK_BA_REPORT_ID: u8 = 0xBA;
pub const TELINK_BA_REPORT_LEN: usize = 32; // 1B report ID + 31B payload
pub const TELINK_8273_TELEMETRY_ID: u8 = 0xBB;
pub const TELINK_8373_TELEMETRY_ID: u8 = 0xBC;

/// Build a 32-byte `0xBA` EEPROM read command for Telink 8273 (`cmd = 0xA4`) or 8373 (`cmd = 0xA1`).
pub fn build_telink_ba_read(
    prefix: u8,
    cmd: u8,
    addr: u32,
    length: u8,
) -> Result<[u8; TELINK_BA_REPORT_LEN], ProtocolError> {
    if length as usize > 24 {
        return Err(ProtocolError::ReadTooLong(length as usize));
    }
    let mut buf = [0u8; TELINK_BA_REPORT_LEN];
    buf[0] = TELINK_BA_REPORT_ID;
    buf[1] = prefix;
    buf[2] = cmd;
    buf[3] = length;
    buf[4..8].copy_from_slice(&addr.to_le_bytes());
    Ok(buf)
}

/// Build a 32-byte `0xBA` EEPROM write command for Telink 8273 (`cmd = 0xA5`) or 8373 (`cmd = 0xA2`).
pub fn build_telink_ba_write(
    prefix: u8,
    cmd: u8,
    addr: u32,
    data: &[u8],
) -> Result<[u8; TELINK_BA_REPORT_LEN], ProtocolError> {
    if data.len() > 24 {
        return Err(ProtocolError::WriteTooLong(data.len()));
    }
    let mut buf = [0u8; TELINK_BA_REPORT_LEN];
    buf[0] = TELINK_BA_REPORT_ID;
    buf[1] = prefix;
    buf[2] = cmd;
    buf[3] = data.len() as u8;
    buf[4..8].copy_from_slice(&addr.to_le_bytes());
    buf[8..8 + data.len()].copy_from_slice(data);
    Ok(buf)
}

/// Decode Telink 8273 `0xBB` passive telemetry report (`[0xBB, 0xB0, mode, cpi_lo, cpi_hi, bat_valid, bat_pct]`).
pub fn decode_telink_8273_telemetry(report: &[u8]) -> Option<TelemetrySnapshot> {
    if report.len() < 7 || report[0] != TELINK_8273_TELEMETRY_ID || report[1] != 0xB0 {
        return None;
    }
    let cpi = u16::from_le_bytes([report[3], report[4]]);
    let bat_status = if report[5] == 1 {
        BatteryStatus::Discharging
    } else {
        BatteryStatus::Unknown
    };
    let bat_pct = report[6].min(100);
    Some(TelemetrySnapshot {
        con_protocol: report[2] & 0x0F,
        active_dpi_stage: 0,
        active_x_dpi: cpi,
        active_y_dpi: cpi,
        battery_status: bat_status,
        battery_percent: bat_pct,
        polling_rate: None,
        active_profile: None,
        rf_connected: None,
    })
}

/// Decode Telink 8373 `0xBC` passive status report.
pub fn decode_telink_8373_telemetry(report: &[u8]) -> Option<TelemetrySnapshot> {
    if report.len() < 9 || report[0] != TELINK_8373_TELEMETRY_ID || report[1] == 0xAA {
        return None;
    }
    let p = &report[1..];
    let cpi = u16::from_le_bytes([p[2], p[3]]);
    let bat_status = match p[4] {
        1 => BatteryStatus::Discharging,
        2 => BatteryStatus::Charging,
        _ => BatteryStatus::Unknown,
    };
    Some(TelemetrySnapshot {
        con_protocol: p[0] & 0x0F,
        active_dpi_stage: p[1],
        active_x_dpi: cpi,
        active_y_dpi: cpi,
        battery_status: bat_status,
        battery_percent: p[5].min(100),
        polling_rate: PollingRate::from_protocol(p[6]),
        active_profile: Some(p[7]),
        rf_connected: None,
    })
}

// -----------------------------------------------------------------------------
// Telink 3228C (Vision AP, e.g. VT2 ULTRA V2) 64-byte `0x04` checksummed framing
// -----------------------------------------------------------------------------

pub const VISION_AP_REPORT_ID: u8 = 0x04;
pub const VISION_AP_REPORT_LEN: usize = 64; // 1B report ID + 63B payload

/// Compute 16-bit additive checksum over bytes `2..63` of a Vision AP payload (`gV`).
pub fn vision_ap_checksum(payload: &[u8]) -> u16 {
    payload
        .iter()
        .skip(2)
        .fold(0u16, |acc, &b| acc.wrapping_add(b as u16))
}

/// Build a 64-byte Vision AP Output Report (`Report ID 0x04`).
pub fn build_vision_ap_report(
    cmd: u8,
    len: u8,
    addr: u16,
    data: Option<&[u8]>,
) -> Result<[u8; VISION_AP_REPORT_LEN], ProtocolError> {
    if let Some(d) = data
        && d.len() > 56
    {
        return Err(ProtocolError::WriteTooLong(d.len()));
    }
    let mut buf = [0u8; VISION_AP_REPORT_LEN];
    buf[0] = VISION_AP_REPORT_ID;
    let payload = &mut buf[1..];
    payload[2] = cmd;
    payload[3] = len;
    payload[4] = (addr & 0xFF) as u8;
    payload[5] = (addr >> 8) as u8;
    if let Some(d) = data {
        payload[7..7 + d.len()].copy_from_slice(d);
    }
    let sum = vision_ap_checksum(payload);
    payload[0] = (sum & 0xFF) as u8;
    payload[1] = (sum >> 8) as u8;
    Ok(buf)
}

/// Natural wheel direction parity per hardware button index (`su` map in AHUB).
const fn default_wheel_dir_bit(button_index: u8) -> u8 {
    match button_index {
        10 | 12 => 1,
        _ => 0,
    }
}

/// Decode a 4-byte button mapping register into a `ButtonAction`.
pub fn decode_button_action(bytes: [u8; 4], button_index: u8) -> ButtonAction {
    match bytes[0] {
        0 => ButtonAction::Keyboard { hid_key: bytes[2] },
        2 => ButtonAction::KeyCombo {
            key1: bytes[1],
            modifiers: bytes[2],
            key2: bytes[3],
        },
        3 => ButtonAction::Mouse {
            mask: bytes[2],
            double_click: (bytes[1] & 1) != 0 || (bytes[3] & 1) != 0,
        },
        4 => ButtonAction::Media {
            consumer_code: u16::from_be_bytes([bytes[2], bytes[3]]),
        },
        7 => ButtonAction::Disable,
        8 => DpiAction::from_protocol(bytes[2])
            .map(ButtonAction::Dpi)
            .unwrap_or(ButtonAction::Raw(bytes)),
        9 => SpecialAction::from_protocol(bytes[2])
            .map(|action| ButtonAction::Special {
                action,
                fire_type: bytes[1] | bytes[3],
            })
            .unwrap_or(ButtonAction::Raw(bytes)),
        10 => DiyAction::from_protocol(bytes[2])
            .map(ButtonAction::Diy)
            .unwrap_or(ButtonAction::Raw(bytes)),
        11 => {
            let base = default_wheel_dir_bit(button_index);
            let dir = if bytes[2] == 1 { base ^ 1 } else { base };
            ButtonAction::VerticalWheel {
                direction: if dir == 0 {
                    WheelDirection::UpOrLeft
                } else {
                    WheelDirection::DownOrRight
                },
            }
        }
        12 => {
            let base = default_wheel_dir_bit(button_index);
            let dir = if bytes[2] == 1 { base ^ 1 } else { base };
            ButtonAction::HorizontalWheel {
                direction: if dir == 0 {
                    WheelDirection::UpOrLeft
                } else {
                    WheelDirection::DownOrRight
                },
            }
        }
        255 => ButtonAction::Default,
        _ => ButtonAction::Raw(bytes),
    }
}

/// Encode a `ButtonAction` into its exact 4-byte EEPROM representation.
pub fn encode_button_action(action: ButtonAction, button_index: u8) -> [u8; 4] {
    match action {
        ButtonAction::Keyboard { hid_key } => [0, 0, hid_key, 0],
        ButtonAction::KeyCombo {
            modifiers,
            key1,
            key2,
        } => [2, key1, modifiers, key2],
        ButtonAction::Mouse { mask, double_click } => [3, u8::from(double_click), mask, 0],
        ButtonAction::Media { consumer_code } => {
            let [hi, lo] = consumer_code.to_be_bytes();
            [4, 0, hi, lo]
        }
        ButtonAction::Disable => [7, 0, 0, 0],
        ButtonAction::Dpi(dpi) => [8, 0, dpi.to_protocol(), 0],
        ButtonAction::Special { action, fire_type } => [9, fire_type, action.to_protocol(), 0],
        ButtonAction::Diy(diy) => [10, 0, diy.to_protocol(), 0],
        ButtonAction::VerticalWheel { direction } => {
            let base = default_wheel_dir_bit(button_index);
            let target = match direction {
                WheelDirection::UpOrLeft => 0,
                WheelDirection::DownOrRight => 1,
            };
            let value_type = if target == base { 0 } else { 1 };
            [11, 0xFF, value_type, 0xFF]
        }
        ButtonAction::HorizontalWheel { direction } => {
            let base = default_wheel_dir_bit(button_index);
            let target = match direction {
                WheelDirection::UpOrLeft => 0,
                WheelDirection::DownOrRight => 1,
            };
            let value_type = if target == base { 0 } else { 1 };
            [12, 0xFF, value_type, 0xFF]
        }
        ButtonAction::Default => [0xFF, 0xFF, 0xFF, 0xFF],
        ButtonAction::Raw(bytes) => bytes,
    }
}

/// Decode a raw Report ID `0x07` input packet (with Report ID at `report[0]`).
pub fn decode_telemetry_report(report: &[u8]) -> Option<TelemetrySnapshot> {
    if report.len() < 9 || report[0] != REPORT_ID_TELEMETRY {
        return None;
    }
    let p = &report[1..];
    let con_protocol = p[0] & 0x0F;
    let active_dpi_stage = p[1];
    let active_x_dpi = u16::from_le_bytes([p[2], p[3]]);
    let active_y_dpi = u16::from_le_bytes([p[4], p[5]]);
    let battery_status = BatteryStatus::from_protocol(p[6]);
    let battery_percent = p[7].min(100);
    let polling_rate = p.get(10).copied().and_then(PollingRate::from_protocol);
    let active_profile = p.get(11).copied();
    let rf_connected = p.get(17).map(|b| (b >> 7) & 1 == 1);

    Some(TelemetrySnapshot {
        con_protocol,
        active_dpi_stage,
        active_x_dpi,
        active_y_dpi,
        battery_status,
        battery_percent,
        polling_rate,
        active_profile,
        rf_connected,
    })
}

/// Maximum byte length of an onboard profile name stored in mouse EEPROM.
pub const PROFILE_NAME_MAX_BYTES: usize = 16;

/// Decode a 16-byte onboard profile name (0x00 / 0xFF terminated UTF-8).
pub fn decode_profile_name(raw: &[u8], slot_index: u8) -> String {
    if raw.is_empty() || raw[0] == 0x00 || raw[0] == 0xFF {
        return format!("Profile {}", slot_index + 1);
    }
    let end = raw
        .iter()
        .position(|&b| b == 0x00 || b == 0xFF)
        .unwrap_or(raw.len());
    let decoded = String::from_utf8_lossy(&raw[..end]).trim().to_string();
    if decoded.is_empty() {
        format!("Profile {}", slot_index + 1)
    } else {
        decoded
    }
}

/// Encode an onboard profile name into a 16-byte zero-padded UTF-8 buffer.
///
/// Trims surrounding whitespace and truncates cleanly on UTF-8 character boundaries so it never
/// splits a multi-byte character. An empty string produces 16 zero bytes, which resets the slot
/// back to its default `"Profile N"` label.
pub fn encode_profile_name(name: &str) -> [u8; PROFILE_NAME_MAX_BYTES] {
    let trimmed = name.trim();
    let mut out = [0u8; PROFILE_NAME_MAX_BYTES];
    let mut len = 0usize;
    for ch in trimmed.chars() {
        let ch_len = ch.len_utf8();
        if len + ch_len > PROFILE_NAME_MAX_BYTES {
            break;
        }
        ch.encode_utf8(&mut out[len..len + ch_len]);
        len += ch_len;
    }
    out
}

/// Encode Angle Snapping & Ripple Control into `MOUSE_LINEAR_RIPPLE` (inverted polarity: `0` = ON, `1` = OFF).
pub const fn encode_linear_ripple(angle_snapping: bool, ripple_control: bool) -> u8 {
    let linear_bit = if angle_snapping { 0 } else { 1 };
    let ripple_bit = if ripple_control { 0 } else { 1 };
    linear_bit | (ripple_bit << 1)
}

/// Decode `MOUSE_LINEAR_RIPPLE` into `(angle_snapping, ripple_control)`.
pub const fn decode_linear_ripple(byte: u8) -> (bool, bool) {
    let angle_snapping = (byte & 1) == 0;
    let ripple_control = ((byte >> 1) & 1) == 0;
    (angle_snapping, ripple_control)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{
        ADDR_CONFIG_CURRENT, ModifierMask, MouseButtonMask, PhysicalButton, addr_button,
        addr_dpi_x_list, addr_polling_rate, clamp_dpi, slot_base,
    };

    #[test]
    fn slot_addresses_match_ahub_layout() {
        assert_eq!(slot_base(0), 1536);
        assert_eq!(slot_base(1), 2560);
        assert_eq!(slot_base(7), 8704);
        assert_eq!(addr_polling_rate(0), 1536 + 640);
        assert_eq!(addr_dpi_x_list(0), 1536 + 648);
        assert_eq!(addr_button(0, PhysicalButton::DiyBottom.hardware_index()), 1536 + 52);
        assert_eq!(ADDR_CONFIG_CURRENT.to_le_bytes(), [12, 1, 0, 0]);
    }

    #[test]
    fn read_and_write_command_frames_exact_33_bytes() {
        let read_wireless =
            build_read_eeprom_report(ConnectionMode::Wireless, addr_dpi_x_list(0), 14).unwrap();
        assert_eq!(read_wireless.len(), 33);
        assert_eq!(read_wireless[0], 0x06);
        assert_eq!(read_wireless[1], 0xA5);
        assert_eq!(read_wireless[2], 0xA4);
        assert_eq!(read_wireless[3], 14);
        assert_eq!(&read_wireless[4..8], &(1536u32 + 648).to_le_bytes());

        let write_wired =
            build_write_eeprom_report(ConnectionMode::Wired, addr_polling_rate(0), &[129]).unwrap();
        assert_eq!(write_wired[0], 0x06);
        assert_eq!(write_wired[1], 0xFF);
        assert_eq!(write_wired[2], 0xA5);
        assert_eq!(write_wired[3], 1);
        assert_eq!(&write_wired[4..8], &(1536u32 + 640).to_le_bytes());
        assert_eq!(write_wired[8], 129);
    }

    #[test]
    fn feature_ack_parsing() {
        let mut ok_payload = [0u8; 32];
        ok_payload[0] = ACK_OK;
        ok_payload[1] = CMD_READ_EEPROM;
        ok_payload[2] = 2;
        ok_payload[4] = 0x20;
        ok_payload[5] = 0x03;
        assert_eq!(
            parse_feature_ack_payload(&ok_payload, 2),
            Ok(FeatureAck::Ok(&[0x20, 0x03]))
        );

        let mut busy_payload = [0u8; 32];
        busy_payload[0] = ACK_BUSY;
        assert_eq!(
            parse_feature_ack_payload(&busy_payload, 2),
            Ok(FeatureAck::Busy)
        );
    }

    #[test]
    fn dpi_roundtrip_and_clamping() {
        let stages = [
            DpiStage { x: 400, y: 400 },
            DpiStage { x: 800, y: 1000 },
            DpiStage { x: 1600, y: 1600 },
            DpiStage { x: 3200, y: 3200 },
            DpiStage { x: 6400, y: 6400 },
            DpiStage { x: 12000, y: 12000 },
            DpiStage { x: 26000, y: 26000 },
        ];
        let (xb, yb) = encode_dpi_stages(&stages);
        assert_eq!(&xb[0..2], &400u16.to_le_bytes());
        assert_eq!(&yb[2..4], &1000u16.to_le_bytes());
        let decoded = decode_dpi_stages(&xb, &yb);
        assert_eq!(decoded, stages);
        assert_eq!(clamp_dpi(10), 50);
        assert_eq!(clamp_dpi(825), 850);
        assert_eq!(clamp_dpi(30000), 26000);
    }

    #[test]
    fn polling_rate_codes_match_protocol() {
        for rate in PollingRate::ALL {
            assert_eq!(PollingRate::from_protocol(rate.to_protocol()), Some(rate));
        }
        assert_eq!(PollingRate::Hz125.to_protocol(), 8);
        assert_eq!(PollingRate::Hz1000.to_protocol(), 1);
        assert_eq!(PollingRate::Hz8000.to_protocol(), 129);
    }

    #[test]
    fn button_action_roundtrips() {
        let samples = [
            (
                0,
                ButtonAction::Mouse {
                    mask: MouseButtonMask::LEFT,
                    double_click: false,
                },
                [3, 0, 1, 0],
            ),
            (3, ButtonAction::Dpi(DpiAction::Increase), [8, 0, 5, 0]),
            (4, ButtonAction::Dpi(DpiAction::Decrease), [8, 0, 6, 0]),
            (5, ButtonAction::Keyboard { hid_key: 0x06 }, [0, 0, 0x06, 0]),
            (
                6,
                ButtonAction::KeyCombo {
                    modifiers: ModifierMask::LEFT_CTRL,
                    key1: 0x06,
                    key2: 0,
                },
                [2, 0x06, 0x01, 0],
            ),
            (13, ButtonAction::Media { consumer_code: 0x00CD }, [4, 0, 0x00, 0xCD]),
            (13, ButtonAction::Diy(DiyAction::PollingRateSwitch), [10, 0, 0, 0]),
            (13, ButtonAction::Disable, [7, 0, 0, 0]),
            (9, ButtonAction::Default, [0xFF, 0xFF, 0xFF, 0xFF]),
        ];

        for (btn_idx, action, expected_wire) in samples {
            let wire = encode_button_action(action, btn_idx);
            assert_eq!(wire, expected_wire, "encode mismatch for {action:?}");
            let back = decode_button_action(wire, btn_idx);
            assert_eq!(back, action, "decode mismatch for {action:?}");
        }
    }

    #[test]
    fn telemetry_report_decoding() {
        let raw: [u8; 19] = [
            0x07, // Report ID
            0x20, // sensor=2, con_protocol=0 (2.4G)
            0x01, // active DPI gear = 1
            0x20, 0x03, // x_dpi = 800
            0x20, 0x03, // y_dpi = 800
            0x01, // bat_status = Discharging
            0x55, // bat_percent = 85%
            0x00, // blMode
            0x00, // kRate
            0x81, // rpt = 8000 Hz (129)
            0x00, // cfgSel = slot 0
            0x12, 0x46, // usbPid
            0x00, // keyType/wheelType
            0x00, // rfType
            0x00, // sensorMode
            0xC8, // rfConnected=1, rssi=72
        ];
        let t = decode_telemetry_report(&raw).expect("valid 0x07 report");
        assert_eq!(t.con_protocol, 0);
        assert_eq!(t.active_dpi_stage, 1);
        assert_eq!(t.active_x_dpi, 800);
        assert_eq!(t.active_y_dpi, 800);
        assert_eq!(t.battery_status, BatteryStatus::Discharging);
        assert_eq!(t.battery_percent, 85);
        assert_eq!(t.polling_rate, Some(PollingRate::Hz8000));
        assert_eq!(t.active_profile, Some(0));
        assert_eq!(t.rf_connected, Some(true));
    }

    #[test]
    fn linear_and_ripple_inverted_polarity() {
        assert_eq!(encode_linear_ripple(false, false), 0b11);
        assert_eq!(encode_linear_ripple(true, false), 0b10);
        assert_eq!(encode_linear_ripple(false, true), 0b01);
        assert_eq!(encode_linear_ripple(true, true), 0b00);
        for (lin, rip) in [(false, false), (true, false), (false, true), (true, true)] {
            assert_eq!(decode_linear_ripple(encode_linear_ripple(lin, rip)), (lin, rip));
        }
    }

    #[test]
    fn rf_strategy_and_comm_protocol_encoding() {
        use crate::protocol::{ADDR_RF_PROTOCOL, CommProtocol, RfStrategy, addr_rf_strategy};

        assert_eq!(ADDR_RF_PROTOCOL.to_le_bytes(), [96, 0, 0, 0]);
        assert_eq!(addr_rf_strategy(0), 1536 + 728);
        assert_eq!(RfStrategy::Adaptive.to_protocol(), 0);
        assert_eq!(RfStrategy::MaxRf.to_protocol(), 1);
        assert_eq!(RfStrategy::from_protocol(0), RfStrategy::Adaptive);
        assert_eq!(RfStrategy::from_protocol(1), RfStrategy::MaxRf);
        assert_eq!(CommProtocol::Turbo.to_protocol(), 0);
        assert_eq!(CommProtocol::Initial.to_protocol(), 2);
        assert_eq!(CommProtocol::from_protocol(0), CommProtocol::Turbo);
        assert_eq!(CommProtocol::from_protocol(2), CommProtocol::Initial);
    }

    #[test]
    fn catalog_covers_all_major_rapoo_families() {
        use crate::protocol::catalog::{DriverKind, MOUSE_CATALOG, lookup_by_vid_pid};

        assert!(MOUSE_CATALOG.len() >= 90);
        let (vt3, mode) = lookup_by_vid_pid(0x24AE, 0x1412).expect("VT3 wireless");
        assert_eq!(vt3.model, "VT3");
        assert_eq!(mode, ConnectionMode::Wireless);
        assert_eq!(vt3.driver, DriverKind::Nrf54L);

        let (vt3_wired, mode_w) = lookup_by_vid_pid(0x24AE, 0x4612).expect("VT3 wired");
        assert_eq!(vt3_wired.model, "VT3");
        assert_eq!(mode_w, ConnectionMode::Wired);

        let (mt760, _) = lookup_by_vid_pid(0x24AE, 0x1870).expect("MT760L wireless");
        assert_eq!(mt760.driver, DriverKind::Telink8273);
        assert_eq!(mt760.dpi_max, 4000);

        let (vt1se, _) = lookup_by_vid_pid(0x24AE, 0x1A11).expect("VT1 SE wireless");
        assert_eq!(vt1se.driver, DriverKind::Ch584);
        assert_eq!(vt1se.profile_slots, 4);

        let (m510, _) = lookup_by_vid_pid(0x24AE, 0x18DF).expect("M510 Silent");
        assert_eq!(m510.driver, DriverKind::Telink8373);

        let (vt2u, _) = lookup_by_vid_pid(0x24AE, 0x1472).expect("VT2 ULTRA V2");
        assert_eq!(vt2u.driver, DriverKind::Telink3228C);
    }

    #[test]
    fn telink_and_vision_ap_framing() {
        let ba_read = build_telink_ba_read(0xA5, 0xA4, 1592, 24).unwrap();
        assert_eq!(ba_read.len(), 32);
        assert_eq!(ba_read[0], 0xBA);
        assert_eq!(ba_read[1], 0xA5);
        assert_eq!(ba_read[2], 0xA4);
        assert_eq!(ba_read[3], 24);
        assert_eq!(&ba_read[4..8], &1592u32.to_le_bytes());

        let bb_raw = [0xBB, 0xB0, 0x00, 0x20, 0x03, 0x01, 78];
        let t8273 = decode_telink_8273_telemetry(&bb_raw).unwrap();
        assert_eq!(t8273.active_x_dpi, 800);
        assert_eq!(t8273.battery_percent, 78);
        assert_eq!(t8273.battery_status, BatteryStatus::Discharging);

        let vap = build_vision_ap_report(173, 6, 0, None).unwrap();
        assert_eq!(vap.len(), 64);
        assert_eq!(vap[0], 0x04);
        assert_eq!(vap[3], 173);
        let expected_sum = 173u16 + 6u16;
        assert_eq!(u16::from_le_bytes([vap[1], vap[2]]), expected_sum);
    }

    #[test]
    fn profile_name_encode_decode_roundtrip() {
        let encoded = encode_profile_name("  FPS Competitive  ");
        assert_eq!(encoded.len(), PROFILE_NAME_MAX_BYTES);
        assert_eq!(decode_profile_name(&encoded, 0), "FPS Competitive");
        assert_eq!(encoded[15], 0);

        // Truncates cleanly past 16 bytes without splitting UTF-8 code points
        let over = encode_profile_name("0123456789ABCDEFGH");
        assert_eq!(decode_profile_name(&over, 1), "0123456789ABCDEF");

        // Multi-byte UTF-8: 6 × 3-byte chars = 18 bytes -> keeps 5 chars (15 bytes) + NUL
        let cjk = encode_profile_name("游戏配置一二");
        assert_eq!(decode_profile_name(&cjk, 2), "游戏配置一");
        assert_eq!(cjk[15], 0);

        // Blank string resets to default Profile N
        let cleared = encode_profile_name("   ");
        assert_eq!(cleared, [0u8; PROFILE_NAME_MAX_BYTES]);
        assert_eq!(decode_profile_name(&cleared, 3), "Profile 4");
    }
}
