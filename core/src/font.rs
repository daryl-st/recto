//! Reads what a font file says about itself, so files can be grouped into families.

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontInfo {
    pub family: String,
    /// From 1 to 1000; regular is 400 and bold is 700.
    pub weight: u16,
    pub italic: bool,
    /// One file that contains every weight.
    pub variable: bool,
}

const LONGEST_NAME: usize = 40;

/// Accepts TrueType and OpenType files with one font in them.
pub fn font_info(data: &[u8]) -> Result<FontInfo> {
    if !matches!(data.get(..4), Some([0, 1, 0, 0] | b"OTTO" | b"true")) {
        return Err(Error::Unsupported);
    }
    for tag in [b"cmap", b"head", b"hhea", b"hmtx", b"maxp"] {
        table(data, tag).ok_or_else(damaged)?;
    }
    if [b"glyf", b"CFF ", b"CFF2"].iter().all(|tag| table(data, tag).is_none()) {
        return Err(Error::Unsupported);
    }
    let os2 = table(data, b"OS/2").unwrap_or_default();
    let weight = match u16_at(os2, 4).unwrap_or(400) {
        0 => 400,
        // Some old fonts count from 1 to 9.
        few @ 1..=9 => few * 100,
        weight => weight.min(1000),
    };
    Ok(FontInfo {
        family: table(data, b"name").and_then(family).ok_or_else(damaged)?,
        weight,
        italic: u16_at(os2, 62).is_some_and(|flags| flags & 1 != 0),
        variable: table(data, b"fvar").is_some_and(has_weights),
    })
}

fn damaged() -> Error {
    Error::Malformed("not a usable font".into())
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}

fn table<'a>(data: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let count = u16_at(data, 4)? as usize;
    let entry = data.get(12..)?.as_chunks::<16>().0.iter().take(count).find(|entry| &entry[..4] == tag)?;
    let start = u32_at(entry, 8)?;
    data.get(start..start.checked_add(u32_at(entry, 12)?)?)
}

fn has_weights(fvar: &[u8]) -> bool {
    let axes = || {
        let (start, count, size) = (u16_at(fvar, 4)? as usize, u16_at(fvar, 8)? as usize, u16_at(fvar, 10)? as usize);
        Some((0..count).any(|i| fvar.get(start + i * size..start + i * size + 4) == Some(b"wght")))
    };
    axes().unwrap_or(false)
}

/// Prefers the name that covers all weights, and English.
fn family(table: &[u8]) -> Option<String> {
    let count = u16_at(table, 2)? as usize;
    let texts = table.get(u16_at(table, 4)? as usize..)?;
    let mut best: Option<(u8, String)> = None;
    for record in table.get(6..)?.as_chunks::<12>().0.iter().take(count) {
        let field = |i: usize| u16::from_be_bytes([record[i * 2], record[i * 2 + 1]]);
        let covering = match field(3) {
            16 => 4,
            1 => 0,
            _ => continue,
        };
        let (start, length) = (field(5) as usize, field(4) as usize);
        let Some(raw) = texts.get(start..start + length) else { continue };
        let (text, rank) = match (field(0), field(2)) {
            (1, _) if raw.is_ascii() => (String::from_utf8_lossy(raw).into_owned(), 0),
            (1, _) => continue,
            (platform, language) => {
                let units: Vec<u16> = raw.as_chunks().0.iter().map(|pair| u16::from_be_bytes(*pair)).collect();
                (String::from_utf16_lossy(&units), if platform == 3 && language == 0x409 { 2 } else { 1 })
            }
        };
        let text: String = text.chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
        let text = text.trim();
        if !text.is_empty() && best.as_ref().is_none_or(|(known, _)| covering + rank > *known) {
            best = Some((covering + rank, text.to_owned()));
        }
    }
    best.map(|(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LITERATA: &[u8] = include_bytes!("../../android/app/src/main/assets/fonts/literata.ttf");
    const ITALIC: &[u8] = include_bytes!("../../android/app/src/main/assets/fonts/literata-italic.ttf");

    #[test]
    fn reads_the_bundled_fonts() {
        let upright = font_info(LITERATA).unwrap();
        assert!(upright.family.starts_with("Literata"), "{upright:?}");
        assert!(upright.variable && !upright.italic);
        let italic = font_info(ITALIC).unwrap();
        assert!(italic.italic);
        assert_eq!(italic.family, upright.family);
    }

    #[test]
    fn refuses_other_files() {
        assert!(matches!(font_info(b"PK\x03\x04 and so on"), Err(Error::Unsupported)));
        assert!(matches!(font_info(b"ttcf"), Err(Error::Unsupported)));
        assert!(font_info(b"").is_err());
        assert!(font_info(&[0, 1, 0, 0, 255, 255]).is_err());
    }

    #[test]
    fn survives_damage() {
        for length in (0..2_000).chain((2_000..LITERATA.len()).step_by(997)) {
            let _ = font_info(&LITERATA[..length]);
        }
        let mut seed = 7u32;
        for _ in 0..500 {
            let mut data = LITERATA[..LITERATA.len().min(60_000)].to_vec();
            for _ in 0..20 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let at = (seed >> 8) as usize % 600;
                data[at] = seed as u8;
            }
            let _ = font_info(&data);
        }
    }
}
