//! How reading looks. Few choices, kept in one small file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

pub const FAMILIES: [(&str, &str); 2] = [("Literata", "Literata"), ("Atkinson", "Atkinson Hyperlegible Next")];
pub const SIZES: std::ops::RangeInclusive<u32> = 13..=36;
const SPACINGS: [f32; 5] = [1.3, 1.4, 1.5, 1.62, 1.76];
/// Widest line, in em. About two and a half characters fit in one.
const MEASURES: [f32; 4] = [26.0, 31.0, 36.0, 42.0];

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub theme: String,
    /// One of [`FAMILIES`].
    pub family: usize,
    pub size: u32,
    pub spacing: usize,
    pub measure: usize,
    pub justify: bool,
    pub book_style: bool,
    /// Two pages side by side where there is room.
    pub spread: bool,
    /// One long strip instead of pages.
    pub scroll: bool,
    /// Pages of a PDF look printed on the theme's paper.
    pub print: bool,
    /// Books whose direction was chosen by hand, and whether it is right to left.
    pub right_to_left: BTreeMap<i64, bool>,
    /// Order of the shelf, one of [`crate::shelf::Sort::ALL`].
    pub sort: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self { theme: "Auto".into(), family: 0, size: 19, spacing: 2, measure: 1, justify: true, book_style: true, spread: true, scroll: false, print: true, right_to_left: BTreeMap::new(), sort: 0 }
    }
}

impl Settings {
    pub fn line(&self) -> f32 {
        SPACINGS[self.spacing.min(SPACINGS.len() - 1)]
    }

    pub fn em(&self) -> f32 {
        MEASURES[self.measure.min(MEASURES.len() - 1)]
    }

    pub fn step_size(&mut self, by: i32) {
        self.size = self.size.saturating_add_signed(by).clamp(*SIZES.start(), *SIZES.end());
    }

    pub fn step_spacing(&mut self, by: isize) {
        self.spacing = self.spacing.saturating_add_signed(by).min(SPACINGS.len() - 1);
    }

    pub fn step_measure(&mut self, by: isize) {
        self.measure = self.measure.saturating_add_signed(by).min(MEASURES.len() - 1);
    }

    /// Anything missing or strange in the file falls back to the default.
    pub fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        Self::from_json(&serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    fn from_json(value: &Value) -> Self {
        let default = Self::default();
        let number = |key: &str, or: usize| value[key].as_u64().map_or(or, |n| n.min(1000) as usize);
        let flag = |key: &str, or: bool| value[key].as_bool().unwrap_or(or);
        Self {
            theme: value["theme"].as_str().unwrap_or(&default.theme).to_owned(),
            family: number("family", default.family).min(FAMILIES.len() - 1),
            size: (number("size", default.size as usize) as u32).clamp(*SIZES.start(), *SIZES.end()),
            spacing: number("spacing", default.spacing).min(SPACINGS.len() - 1),
            measure: number("measure", default.measure).min(MEASURES.len() - 1),
            justify: flag("justify", default.justify),
            book_style: flag("bookStyle", default.book_style),
            spread: flag("spread", default.spread),
            scroll: flag("scroll", default.scroll),
            print: flag("print", default.print),
            right_to_left: value["rightToLeft"].as_object().into_iter().flatten().filter_map(|(id, is)| Some((id.parse().ok()?, is.as_bool()?))).collect(),
            sort: number("sort", 0).min(4),
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "theme": self.theme, "family": self.family, "size": self.size, "spacing": self.spacing,
            "measure": self.measure, "justify": self.justify, "bookStyle": self.book_style, "spread": self.spread,
            "scroll": self.scroll, "print": self.print,
            "rightToLeft": self.right_to_left.iter().map(|(id, is)| (id.to_string(), json!(is))).collect::<serde_json::Map<_, _>>(), "sort": self.sort,
        })
    }

    /// Written beside and moved over, so that a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let beside = path.with_extension("new");
        std::fs::write(&beside, format!("{:#}\n", self.to_json()))?;
        std::fs::rename(beside, path)
    }
}

/// Where the library and the settings are. `RECTO_DATA` puts them elsewhere,
/// so that trying things out never touches the reader's own library.
pub fn data_folder() -> PathBuf {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let folder = var("RECTO_DATA").unwrap_or_else(|| {
        let shared = if cfg!(windows) { var("LOCALAPPDATA") } else { var("XDG_DATA_HOME") };
        let home = || var("HOME").or_else(|| var("USERPROFILE")).unwrap_or_default().join(".local/share");
        shared.unwrap_or_else(home).join("recto")
    });
    _ = std::fs::create_dir_all(&folder);
    folder
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip_and_nonsense() {
        let settings = Settings { theme: "Forest".into(), size: 24, justify: false, spacing: 4, right_to_left: [(7, true)].into(), ..Settings::default() };
        assert_eq!(Settings::from_json(&settings.to_json()), settings);
        assert_eq!(Settings::from_json(&Value::Null), Settings::default());
        let strange = Settings::from_json(&json!({"size": 9000, "family": -3, "spacing": 77, "theme": 5}));
        assert_eq!((strange.size, strange.family, strange.spacing, strange.theme.as_str()), (36, 0, 4, "Auto"));
    }

    #[test]
    fn steps_stay_in_range() {
        let mut settings = Settings::default();
        (0..99).for_each(|_| settings.step_size(1));
        (0..99).for_each(|_| settings.step_spacing(-1));
        (0..99).for_each(|_| settings.step_measure(1));
        assert_eq!((settings.size, settings.spacing, settings.measure), (36, 0, 3));
    }
}
