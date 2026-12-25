//! The phone's themes and more. The accent marks state only.

use gpui::{Hsla, WindowAppearance, rgb};

use crate::settings::WARMEST;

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

pub const PALETTES: [Palette; 22] = [
    light("Paper", [0xFAF5EC, 0xF3EBDD, 0x2B2420, 0x766858, 0xE2D7C5, 0xA8492A, 0xFFF9F0]),
    light("Sepia", [0xEFE0C4, 0xE7D6B6, 0x3B2A1C, 0x6E573E, 0xD3BE99, 0x94401F, 0xFFF5E6]),
    light("Linen", [0xF1EEE8, 0xE8E3DA, 0x2C2925, 0x6B655C, 0xD9D2C6, 0x3F6E6A, 0xF6FBF9]),
    light("Sage", [0xE6EADC, 0xDCE2D0, 0x252C23, 0x5D6656, 0xCBD3BD, 0x4A6B3F, 0xF4F8EE]),
    light("Rose", [0xF6E9E4, 0xEEDDD6, 0x35242A, 0x75595F, 0xE2CCC4, 0xA23E52, 0xFFF6F5]),
    light("Mist", [0xE9ECEE, 0xDFE3E7, 0x23292F, 0x5E6670, 0xCDD3D9, 0x3B6386, 0xF4F8FC]),
    light("Ivory", [0xFFFBEF, 0xF8F0DA, 0x2A2618, 0x716848, 0xE9DFC0, 0x8A5A00, 0xFFFBEF]),
    light("Peach", [0xFCEDE0, 0xF5DFCD, 0x3A2419, 0x7B5A48, 0xE8CDB7, 0xA8431C, 0xFFF6EF]),
    light("Lavender", [0xEFEBF5, 0xE4DEEE, 0x2A2536, 0x665D7A, 0xD3CADF, 0x65489B, 0xF9F6FF]),
    light("Lagoon", [0xE4EFEC, 0xD7E6E2, 0x1C2C2B, 0x4F6966, 0xC2D6D1, 0x1B6A6B, 0xF1FBF9]),
    light("Newsprint", [0xEDEBE6, 0xE2DFD8, 0x1B1B1A, 0x5D5B56, 0xCFCBC2, 0xA32020, 0xFFF7F5]),
    dark("Dusk", [0x1A1613, 0x26201B, 0xE4D8C8, 0xA39483, 0x3A312A, 0xE0936F, 0x2A1208]),
    dark("Cocoa", [0x2B211B, 0x372B23, 0xEADBC6, 0xB29E88, 0x47392E, 0xE0A867, 0x2A1806]),
    dark("Forest", [0x18201B, 0x212B24, 0xD6DDCF, 0x9AA693, 0x2F3B32, 0x9CC08F, 0x14200F]),
    dark("Slate", [0x1B2026, 0x252B33, 0xD9DEE4, 0x9AA3AD, 0x343C46, 0x8EB4D8, 0x0F1C29]),
    dark("Ember", [0x120D09, 0x1E1610, 0xE9B47A, 0xB08558, 0x2E2218, 0xF0A060, 0x241205]),
    dark("Plum", [0x1F1825, 0x2A2132, 0xE3D8EA, 0xA899B4, 0x3D3148, 0xC9A0E0, 0x23102F]),
    dark("Wine", [0x241518, 0x311E22, 0xEBD6D4, 0xB6989A, 0x472D32, 0xEE9298, 0x33090F]),
    dark("Ocean", [0x0E1F26, 0x172B33, 0xD0E1E4, 0x8FA9AF, 0x263F48, 0x6CC5CB, 0x05262A]),
    dark("Fjord", [0x2B313C, 0x363D4A, 0xE1E6EE, 0xA9B4C4, 0x495263, 0x93CADB, 0x10262E]),
    dark("Graphite", [0x1D1D1C, 0x292928, 0xDEDCD7, 0xA19E97, 0x3B3A38, 0xDDB565, 0x2A1E05]),
    dark("Night", [0x000000, 0x16120F, 0xC9BCAB, 0x93867A, 0x3A312A, 0xE0936F, 0x2A1208]),
];

/// The theme with this name. "Auto" follows the desktop.
pub fn palette(name: &str, appearance: WindowAppearance) -> Palette {
    let goal = settled(name, appearance);
    match FADE.get() {
        Some((from, part)) => between(from, goal, part),
        None => goal,
    }
}

/// While the look changes: what it was, and how much of the new one is there.
pub fn fade(from: Option<(Palette, f32)>) {
    FADE.set(from.filter(|(_, part)| *part < 1.0));
}

fn between(from: Palette, to: Palette, part: f32) -> Palette {
    let mix = |from: u32, to: u32| {
        [16, 8, 0].into_iter().fold(0, |all, shift| {
            let (from, to) = ((from >> shift & 255) as f32, (to >> shift & 255) as f32);
            all << 8 | (from + (to - from) * part.clamp(0.0, 1.0)).round() as u32
        })
    };
    Palette {
        paper: mix(from.paper, to.paper),
        surface: mix(from.surface, to.surface),
        ink: mix(from.ink, to.ink),
        muted: mix(from.muted, to.muted),
        line: mix(from.line, to.line),
        accent: mix(from.accent, to.accent),
        on_accent: mix(from.on_accent, to.on_accent),
        ..to
    }
}

/// The same without the change that is on its way, for what is made once.
pub fn settled(name: &str, appearance: WindowAppearance) -> Palette {
    let is_dark = matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let name = if name == "Auto" { if is_dark { "Dusk" } else { "Paper" } } else { name };
    let palette = PALETTES.into_iter().find(|p| p.name == name).unwrap_or(PALETTES[0]);
    let palette = match LIGHT.get() {
        Some((light, part)) if GLOW.get() > 0.0 => {
            // A cool theme, or one with a strong color of its own, keeps more of it.
            let parts = [16, 8, 0].map(|shift| (palette.surface >> shift & 255) as f32);
            let (most, least) = (parts[0].max(parts[1]).max(parts[2]), parts[0].min(parts[1]).min(parts[2]));
            let keeps = if (most - least) / most > 0.33 || parts[0] < parts[1].max(parts[2]) { 0.45 } else { 1.0 };
            let strength = (if palette.dark { 0.42 } else { 0.2 } * part * GLOW.get() * keeps).min(0.9);
            Palette { surface: tint(palette.surface, light, strength), line: tint(palette.line, light, strength), ..palette }
        }
        _ => palette,
    };
    warmed(accented(palette, ACCENT.get()), WARMTH.get())
}

/// White in the warm light, as the phone has it.
pub fn warm_white(step: usize) -> u32 {
    let part = step.min(WARMEST) as f32 / WARMEST as f32;
    let tone = |loss: f32| (255.0 * (1.0 - loss * part)).round() as u32;
    0xFF_0000 | tone(0.16) << 8 | tone(0.52)
}

fn warmed(palette: Palette, step: usize) -> Palette {
    if step == 0 {
        return palette;
    }
    let light = warm_white(step);
    let on = |tone: u32| [16, 8, 0].into_iter().fold(0, |all, shift| (all << 8) | ((tone >> shift & 255) * (light >> shift & 255) / 255));
    Palette {
        paper: on(palette.paper),
        surface: on(palette.surface),
        ink: on(palette.ink),
        muted: on(palette.muted),
        line: on(palette.line),
        accent: on(palette.accent),
        on_accent: on(palette.on_accent),
        ..palette
    }
}

/// Accents instead of the theme's own, which is the first.
pub const ACCENTS: [(&str, u32); 9] = [
    ("The theme’s own", 0), ("Rust", 0xB5492A), ("Amber", 0xC07A10), ("Olive", 0x6F7A2A), ("Fir", 0x3C7A55),
    ("Teal", 0x1F7F86), ("Blue", 0x3F6FB0), ("Violet", 0x7A56B0), ("Berry", 0xB03A66),
];
/// How much of the light of a cover falls on the room, by step.
pub const GLOWS: [(&str, f32); 4] = [("None", 0.0), ("A little", 0.5), ("Some", 1.0), ("A lot", 1.8)];

/// Takes over what the reader chose besides the theme.
pub fn choose(accent: usize, glow: usize, warmth: usize) {
    WARMTH.set(warmth);
    ACCENT.set(accent.min(ACCENTS.len() - 1));
    GLOW.set(GLOWS[glow.min(GLOWS.len() - 1)].1);
}

fn contrast(one: u32, two: u32) -> f32 {
    let [one, two] = [one, two].map(|value| brightness([16, 8, 0].map(|shift| linear((value >> shift) as u8))) + 0.05);
    one.max(two) / one.min(two)
}

/// The palette with another accent, made lighter or darker until it can be
/// read on everything it is put on.
pub fn accented(palette: Palette, accent: usize) -> Palette {
    if accent == 0 {
        return palette;
    }
    let (wanted, toward) = (ACCENTS[accent].1, if palette.dark { 255.0 } else { 0.0 });
    let mixed = |part: f32| [16, 8, 0].into_iter().fold(0, |all, shift| {
        let from = ((wanted >> shift) & 255) as f32;
        all << 8 | (from + (toward - from) * part).round() as u32
    });
    let accent = (0..=20).map(|step| mixed(step as f32 / 20.0)).find(|&tone| contrast(tone, palette.paper).min(contrast(tone, palette.surface)) >= 4.6).unwrap_or(palette.accent);
    let on_accent = if contrast(accent, 0xFFFFFF) > contrast(accent, 0x14100C) { 0xFFFFFF } else { 0x14100C };
    Palette { accent, on_accent, ..palette }
}

/// A color as amounts of red, green and blue light.
pub type Light = [f32; 3];

thread_local! {
    /// What falls from the cover of the book at hand on all that is around it.
    static LIGHT: std::cell::Cell<Option<(Light, f32)>> = const { std::cell::Cell::new(None) };
    static FADE: std::cell::Cell<Option<(Palette, f32)>> = const { std::cell::Cell::new(None) };
    static ACCENT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static WARMTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static GLOW: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

pub fn shine(light: Option<(Light, f32)>) {
    LIGHT.set(light);
}

fn linear(value: u8) -> f32 {
    let part = f32::from(value) / 255.0;
    if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
}

fn brightness(light: Light) -> f32 {
    0.2126 * light[0] + 0.7152 * light[1] + 0.0722 * light[2]
}

/// Mixes some of a light into a color, which stays as bright as it was, so
/// that text on it reads as well as before.
fn tint(value: u32, light: Light, strength: f32) -> u32 {
    let base = [16, 8, 0].map(|shift| linear((value >> shift) as u8));
    let (wanted, has) = (brightness(base), brightness(light).max(0.001));
    let same = if has >= wanted {
        light.map(|part| part * wanted / has)
    } else {
        // Its purest form, as white takes away most of the color.
        let least = light[0].min(light[1]).min(light[2]) * 0.8;
        let most = (light[0].max(light[1]).max(light[2]) - least).max(0.001);
        let pure = light.map(|part| (part - least) / most);
        let has = brightness(pure);
        if has >= wanted {
            pure.map(|part| part * wanted / has)
        } else {
            let white = (wanted - has) / (1.0 - has);
            pure.map(|part| part + (1.0 - part) * white)
        }
    };
    let mixed = [0, 1, 2].map(|i| base[i] + (same[i] - base[i]) * strength);
    mixed.into_iter().fold(0, |all, part| {
        let part = part.clamp(0.0, 1.0);
        let part = if part <= 0.0031308 { part * 12.92 } else { 1.055 * part.powf(1.0 / 2.4) - 0.055 };
        all << 8 | (part * 255.0).round() as u32
    })
}

/// A ribbon in the color of a cover, to tell a book by on the rail.
pub fn ribbon(light: Light, dark: bool) -> u32 {
    tint(if dark { 0xA89F94 } else { 0x7A7067 }, light, 0.75)
}

/// The color a cover is remembered by, from its pixels as blue, green, red
/// and alpha. Nothing if it is gray.
pub fn light_of(pixels: &[u8]) -> Option<Light> {
    const HUES: usize = 24;
    let mut bins = [(0.0_f32, [0.0_f32; 3]); HUES];
    let step = (pixels.len() / 4 / 4000).max(1);
    let mut seen = 0.0;
    for pixel in pixels.as_chunks::<4>().0.iter().step_by(step) {
        let [blue, green, red] = [pixel[0], pixel[1], pixel[2]].map(f32::from);
        let (most, least) = (red.max(green).max(blue), red.min(green).min(blue));
        seen += 1.0;
        let vivid = most - least;
        if vivid < 24.0 {
            continue;
        }
        let hue = if most == red { ((green - blue) / vivid).rem_euclid(6.0) } else if most == green { (blue - red) / vivid + 2.0 } else { (red - green) / vivid + 4.0 };
        let bin = &mut bins[(hue / 6.0 * HUES as f32) as usize % HUES];
        let weight = vivid / 255.0;
        bin.0 += weight;
        for (sum, part) in bin.1.iter_mut().zip([pixel[2], pixel[1], pixel[0]]) {
            *sum += linear(part) * weight;
        }
    }
    let (weight, sum) = bins.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    (weight > seen * 0.02).then(|| sum.map(|part| part / weight))
}

pub fn color(value: u32) -> Hsla {
    rgb(value).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_changes_the_hue_and_not_the_brightness() {
        let bright = |value: u32| brightness([16, 8, 0].map(|shift| linear((value >> shift) as u8)));
        for palette in PALETTES {
            for light in [[0.02, 0.05, 0.4], [0.6, 0.1, 0.02], [0.1, 0.5, 0.1]] {
                for value in [palette.surface, palette.line] {
                    let after = tint(value, light, 0.5);
                    assert!((bright(after) - bright(value)).abs() < 0.012, "{} {value:06x} {after:06x}", palette.name);
                }
            }
        }
        for light in [[0.02, 0.05, 0.4], [0.9, 0.8, 0.02], [0.1, 0.5, 0.1], [1.0, 1.0, 1.0]] {
            for colors in PALETTES {
                let (one, two) = (bright(ribbon(light, colors.dark)), bright(colors.surface));
                let contrast = (one.max(two) + 0.05) / (one.min(two) + 0.05);
                assert!(contrast > 3.0, "{} {contrast}", colors.name);
            }
        }
        assert_eq!(tint(0x26201B, [0.1, 0.5, 0.1], 0.0), 0x26201B);
    }

    #[test]
    fn every_theme_can_be_read_with_every_accent() {
        for plain in PALETTES {
            for (accent, (named, _)) in ACCENTS.into_iter().enumerate() {
                let p = accented(plain, accent);
                let name = format!("{} {named}", p.name);
                assert!(contrast(p.ink, p.paper) >= 7.0, "{name}: text {}", contrast(p.ink, p.paper));
                for ground in [p.paper, p.surface] {
                    assert!(contrast(p.muted, ground) >= 4.4, "{name}: quiet text {}", contrast(p.muted, ground));
                    assert!(contrast(p.accent, ground) >= 4.4, "{name}: accent {}", contrast(p.accent, ground));
                }
                assert!(contrast(p.on_accent, p.accent) >= 4.5, "{name}: buttons {}", contrast(p.on_accent, p.accent));
            }
        }
    }

    #[test]
    fn a_cover_gives_its_main_color() {
        let blue: Vec<u8> = [200, 60, 20, 255].repeat(600);
        let red: Vec<u8> = [20, 20, 210, 255].repeat(200);
        let light = light_of(&[blue, red].concat()).unwrap_or_default();
        assert!(light[2] > light[1] && light[1] > light[0]);
        assert_eq!(light_of(&[90, 92, 88, 255].repeat(500)), None);
        assert_eq!(light_of(&[]), None);
    }
}
