use gpui::{Rgba, rgb};

/// AHUB-inspired dark palette for `rust-rapoo`.
pub struct Theme;

impl Theme {
    pub fn bg_canvas() -> Rgba {
        rgb(0x0E1016)
    }

    pub fn bg_sidebar() -> Rgba {
        rgb(0x12151E)
    }

    pub fn bg_card() -> Rgba {
        rgb(0x171B26)
    }

    pub fn bg_elevated() -> Rgba {
        rgb(0x1F2433)
    }

    pub fn bg_hover() -> Rgba {
        rgb(0x282F42)
    }

    pub fn border() -> Rgba {
        rgb(0x262C3D)
    }

    pub fn border_strong() -> Rgba {
        rgb(0x363F57)
    }

    pub fn accent() -> Rgba {
        rgb(0x3B82F6)
    }

    pub fn accent_soft() -> Rgba {
        rgb(0x1D2F52)
    }

    pub fn accent_hover() -> Rgba {
        rgb(0x2563EB)
    }

    pub fn text_primary() -> Rgba {
        rgb(0xF1F5F9)
    }

    pub fn text_secondary() -> Rgba {
        rgb(0x94A3B8)
    }

    pub fn text_muted() -> Rgba {
        rgb(0x64748B)
    }

    pub fn success() -> Rgba {
        rgb(0x22C55E)
    }

    pub fn warning() -> Rgba {
        rgb(0xF59E0B)
    }

    pub fn warning_soft() -> Rgba {
        rgb(0x3B2A12)
    }

    pub fn danger() -> Rgba {
        rgb(0xEF4444)
    }

    pub fn danger_soft() -> Rgba {
        rgb(0x3B181C)
    }

    pub fn charging() -> Rgba {
        rgb(0x38BDF8)
    }
}
