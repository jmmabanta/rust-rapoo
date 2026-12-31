/// Standard USB HID Usage IDs (Page 0x07 - Keyboard/Keypad) for button remapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HidKeyEntry {
    pub code: u8,
    pub label: &'static str,
}

pub const KEYBOARD_KEYS: &[HidKeyEntry] = &[
    // Letters
    HidKeyEntry { code: 0x04, label: "A" },
    HidKeyEntry { code: 0x05, label: "B" },
    HidKeyEntry { code: 0x06, label: "C" },
    HidKeyEntry { code: 0x07, label: "D" },
    HidKeyEntry { code: 0x08, label: "E" },
    HidKeyEntry { code: 0x09, label: "F" },
    HidKeyEntry { code: 0x0A, label: "G" },
    HidKeyEntry { code: 0x0B, label: "H" },
    HidKeyEntry { code: 0x0C, label: "I" },
    HidKeyEntry { code: 0x0D, label: "J" },
    HidKeyEntry { code: 0x0E, label: "K" },
    HidKeyEntry { code: 0x0F, label: "L" },
    HidKeyEntry { code: 0x10, label: "M" },
    HidKeyEntry { code: 0x11, label: "N" },
    HidKeyEntry { code: 0x12, label: "O" },
    HidKeyEntry { code: 0x13, label: "P" },
    HidKeyEntry { code: 0x14, label: "Q" },
    HidKeyEntry { code: 0x15, label: "R" },
    HidKeyEntry { code: 0x16, label: "S" },
    HidKeyEntry { code: 0x17, label: "T" },
    HidKeyEntry { code: 0x18, label: "U" },
    HidKeyEntry { code: 0x19, label: "V" },
    HidKeyEntry { code: 0x1A, label: "W" },
    HidKeyEntry { code: 0x1B, label: "X" },
    HidKeyEntry { code: 0x1C, label: "Y" },
    HidKeyEntry { code: 0x1D, label: "Z" },
    // Digits
    HidKeyEntry { code: 0x1E, label: "1" },
    HidKeyEntry { code: 0x1F, label: "2" },
    HidKeyEntry { code: 0x20, label: "3" },
    HidKeyEntry { code: 0x21, label: "4" },
    HidKeyEntry { code: 0x22, label: "5" },
    HidKeyEntry { code: 0x23, label: "6" },
    HidKeyEntry { code: 0x24, label: "7" },
    HidKeyEntry { code: 0x25, label: "8" },
    HidKeyEntry { code: 0x26, label: "9" },
    HidKeyEntry { code: 0x27, label: "0" },
    // Control / Editing
    HidKeyEntry { code: 0x28, label: "Enter" },
    HidKeyEntry { code: 0x29, label: "Esc" },
    HidKeyEntry { code: 0x2A, label: "Backspace" },
    HidKeyEntry { code: 0x2B, label: "Tab" },
    HidKeyEntry { code: 0x2C, label: "Space" },
    HidKeyEntry { code: 0x2D, label: "-" },
    HidKeyEntry { code: 0x2E, label: "=" },
    HidKeyEntry { code: 0x2F, label: "[" },
    HidKeyEntry { code: 0x30, label: "]" },
    HidKeyEntry { code: 0x35, label: "`" },
    // Function keys
    HidKeyEntry { code: 0x3A, label: "F1" },
    HidKeyEntry { code: 0x3B, label: "F2" },
    HidKeyEntry { code: 0x3C, label: "F3" },
    HidKeyEntry { code: 0x3D, label: "F4" },
    HidKeyEntry { code: 0x3E, label: "F5" },
    HidKeyEntry { code: 0x3F, label: "F6" },
    HidKeyEntry { code: 0x40, label: "F7" },
    HidKeyEntry { code: 0x41, label: "F8" },
    HidKeyEntry { code: 0x42, label: "F9" },
    HidKeyEntry { code: 0x43, label: "F10" },
    HidKeyEntry { code: 0x44, label: "F11" },
    HidKeyEntry { code: 0x45, label: "F12" },
    // Navigation
    HidKeyEntry { code: 0x49, label: "Insert" },
    HidKeyEntry { code: 0x4A, label: "Home" },
    HidKeyEntry { code: 0x4B, label: "PageUp" },
    HidKeyEntry { code: 0x4C, label: "Delete" },
    HidKeyEntry { code: 0x4D, label: "End" },
    HidKeyEntry { code: 0x4E, label: "PageDown" },
    HidKeyEntry { code: 0x4F, label: "Right" },
    HidKeyEntry { code: 0x50, label: "Left" },
    HidKeyEntry { code: 0x51, label: "Down" },
    HidKeyEntry { code: 0x52, label: "Up" },
];

pub fn hid_key_label(code: u8) -> &'static str {
    KEYBOARD_KEYS
        .iter()
        .find(|entry| entry.code == code)
        .map(|entry| entry.label)
        .unwrap_or("Unknown")
}

/// Standard USB HID Consumer Control Usages (Page 0x0C) for `ButtonAction::Media`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaKeyEntry {
    pub code: u16,
    pub label: &'static str,
}

pub const MEDIA_KEYS: &[MediaKeyEntry] = &[
    MediaKeyEntry { code: 0x00CD, label: "Play / Pause" },
    MediaKeyEntry { code: 0x00B5, label: "Next Track" },
    MediaKeyEntry { code: 0x00B6, label: "Prev Track" },
    MediaKeyEntry { code: 0x00B7, label: "Stop" },
    MediaKeyEntry { code: 0x00E2, label: "Mute" },
    MediaKeyEntry { code: 0x00E9, label: "Volume +" },
    MediaKeyEntry { code: 0x00EA, label: "Volume -" },
    MediaKeyEntry { code: 0x0183, label: "Media Player" },
    MediaKeyEntry { code: 0x018A, label: "Mail" },
    MediaKeyEntry { code: 0x0192, label: "Calculator" },
    MediaKeyEntry { code: 0x0194, label: "File Explorer" },
    MediaKeyEntry { code: 0x0221, label: "Browser Search" },
    MediaKeyEntry { code: 0x0223, label: "Browser Home" },
    MediaKeyEntry { code: 0x0224, label: "Browser Back" },
    MediaKeyEntry { code: 0x0225, label: "Browser Forward" },
];

pub fn media_label(code: u16) -> &'static str {
    MEDIA_KEYS
        .iter()
        .find(|entry| entry.code == code)
        .map(|entry| entry.label)
        .unwrap_or("Media Key")
}
