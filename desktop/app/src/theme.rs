//! The phone's themes. Every one is warm, and the accent marks state only.

use gpui::{Hsla, WindowAppearance, rgb};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub name: &'static str,
    /// The sheet the book is on.
    pub paper: u32,
    /// Panels, and the frame around the sheet.
    pub surface: u32,
    pub ink: u32,
    pub muted: u32,
    pub line: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub dark: bool,
}

const fn light(name: &'static str, [paper, surface, ink, muted, line, accent, on_accent]: [u32; 7]) -> Palette {
    Palette { name, paper, surface, ink, muted, line, accent, on_accent, dark: false }
}

const fn dark(name: &'static str, colors: [u32; 7]) -> Palette {
    Palette { dark: true, ..light(name, colors) }
}

pub const PALETTES: [Palette; 12] = [
    light("Paper", [0xFAF5EC, 0xF3EBDD, 0x2B2420, 0x766858, 0xE2D7C5, 0xA8492A, 0xFFF9F0]),
    light("Sepia", [0xEFE0C4, 0xE7D6B6, 0x3B2A1C, 0x6E573E, 0xD3BE99, 0x94401F, 0xFFF5E6]),
    light("Linen", [0xF1EEE8, 0xE8E3DA, 0x2C2925, 0x6B655C, 0xD9D2C6, 0x3F6E6A, 0xF6FBF9]),
    light("Sage", [0xE6EADC, 0xDCE2D0, 0x252C23, 0x5D6656, 0xCBD3BD, 0x4A6B3F, 0xF4F8EE]),
    light("Rose", [0xF6E9E4, 0xEEDDD6, 0x35242A, 0x75595F, 0xE2CCC4, 0xA23E52, 0xFFF6F5]),
    light("Mist", [0xE9ECEE, 0xDFE3E7, 0x23292F, 0x5E6670, 0xCDD3D9, 0x3B6386, 0xF4F8FC]),
    dark("Dusk", [0x1A1613, 0x26201B, 0xE4D8C8, 0xA39483, 0x3A312A, 0xE0936F, 0x2A1208]),
    dark("Cocoa", [0x2B211B, 0x372B23, 0xEADBC6, 0xB29E88, 0x47392E, 0xE0A867, 0x2A1806]),
    dark("Forest", [0x18201B, 0x212B24, 0xD6DDCF, 0x9AA693, 0x2F3B32, 0x9CC08F, 0x14200F]),
    dark("Slate", [0x1B2026, 0x252B33, 0xD9DEE4, 0x9AA3AD, 0x343C46, 0x8EB4D8, 0x0F1C29]),
    dark("Ember", [0x120D09, 0x1E1610, 0xE9B47A, 0xB08558, 0x2E2218, 0xF0A060, 0x241205]),
    dark("Night", [0x000000, 0x16120F, 0xC9BCAB, 0x93867A, 0x3A312A, 0xE0936F, 0x2A1208]),
];

/// The theme with this name. "Auto" follows the desktop.
pub fn palette(name: &str, appearance: WindowAppearance) -> Palette {
    let is_dark = matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let name = if name == "Auto" { if is_dark { "Dusk" } else { "Paper" } } else { name };
    PALETTES.into_iter().find(|p| p.name == name).unwrap_or(PALETTES[0])
}

pub fn color(value: u32) -> Hsla {
    rgb(value).into()
}
