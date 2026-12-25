//! How reading looks. Few choices, kept in one small file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::keys::Keys;
use crate::theme::{ACCENTS, GLOWS, PALETTES};

/// What each is called, the family in its files, and what it is like. New ones
/// go to the end, as the settings keep their place.
pub const FAMILIES: [(&str, &str, &str); 8] = [
    ("Literata", "Literata", "Made for long reading"),
    ("Atkinson", "Atkinson Hyperlegible Next", "Every letter unmistakable"),
    ("Newsreader", "Newsreader", "A sharp newspaper serif"),
    ("Garamond", "EB Garamond", "The classic book face"),
    ("Crimson", "Crimson Pro", "Light and old-fashioned"),
    ("Vollkorn", "Vollkorn", "Dark, sturdy and warm"),
    ("Hanken", "Hanken Grotesk", "Clean, without serifs"),
    ("Alegreya", "Alegreya Sans", "A lively hand, no serifs"),
];
pub const SIZES: std::ops::RangeInclusive<u32> = 13..=36;
pub const SPACINGS: [f32; 5] = [1.3, 1.4, 1.5, 1.62, 1.76];
/// Widest line, in em. About two and a half characters fit in one.
pub const MEASURES: [f32; 4] = [26.0, 31.0, 36.0, 42.0];

/// How much someone wants to read. Each goal that is 0 is not set.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Goals {
    pub day_minutes: u32,
    pub week_minutes: u32,
    pub month_books: u32,
    pub year_books: u32,
}

/// As the phone calls them.
const GOALS: [&str; 4] = ["goalDayMinutes", "goalWeekMinutes", "goalMonthBooks", "goalYearBooks"];

impl Goals {
    fn from_json(value: &Value) -> Self {
        let number = |key: &str, most: u64| value[key].as_u64().unwrap_or(0).min(most) as u32;
        Self { day_minutes: number(GOALS[0], 1_440), week_minutes: number(GOALS[1], 10_080), month_books: number(GOALS[2], 1_000), year_books: number(GOALS[3], 10_000) }
    }

    fn write(self, value: &mut Value) {
        for (key, goal) in GOALS.into_iter().zip([self.day_minutes, self.week_minutes, self.month_books, self.year_books]) {
            value[key] = goal.into();
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub theme: String,
    /// One of [`crate::theme::ACCENTS`] and of [`crate::theme::GLOWS`].
    pub accent: usize,
    pub glow: usize,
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
    pub goals: Goals,
    pub keys: Keys,
    /// Order of the shelf, one of [`crate::shelf::Sort::ALL`].
    pub sort: usize,
    /// The rail stays beside the shelf and the other pages.
    pub rail: bool,
    /// It also stays while a book is open.
    pub rail_in_book: bool,
    /// The look of the text stays beside it.
    pub look_in_book: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { theme: "Auto".into(), accent: 0, glow: 2, family: 0, size: 19, spacing: 2, measure: 1, justify: true, book_style: true, spread: true, scroll: false, print: true, right_to_left: BTreeMap::new(), goals: Goals::default(), keys: Keys::default(), sort: 0, rail: true, rail_in_book: false, look_in_book: false }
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
            accent: number("accent", default.accent).min(ACCENTS.len() - 1),
            glow: number("glow", default.glow).min(GLOWS.len() - 1),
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
            goals: Goals::from_json(value),
            keys: Keys::from_json(&value["keys"]),
            sort: number("sort", 0).min(4),
            rail: flag("rail", default.rail),
            rail_in_book: flag("railInBook", default.rail_in_book),
            look_in_book: flag("lookInBook", default.look_in_book),
        }
    }

    /// For a backup. The theme and the goals are the phone's too, under the
    /// same names; the rest is measured differently there, so it is apart.
    pub fn export(&self) -> String {
        let mut own = self.to_json();
        // Books have other numbers in another library.
        own.as_object_mut().map(|own| own.remove("rightToLeft"));
        let mut all = json!({ "theme": self.theme, "desktop": own });
        self.goals.write(&mut all);
        all.to_string()
    }

    /// Takes over the settings of a backup, as far as they make sense here.
    pub fn restore(&mut self, text: &str) {
        let Ok(saved) = serde_json::from_str::<Value>(text) else { return };
        if saved["desktop"].is_object() {
            let books = std::mem::take(&mut self.right_to_left);
            *self = Self { right_to_left: books, ..Self::from_json(&saved["desktop"]) };
        }
        if let Some(theme) = saved["theme"].as_str().filter(|name| *name == "Auto" || PALETTES.iter().any(|palette| palette.name == *name)) {
            self.theme = theme.to_owned();
        }
        if GOALS.iter().any(|key| saved[key].is_u64()) {
            self.goals = Goals::from_json(&saved);
        }
    }

    fn to_json(&self) -> Value {
        let mut value = json!({
            "theme": self.theme, "accent": self.accent, "glow": self.glow, "family": self.family, "size": self.size, "spacing": self.spacing,
            "measure": self.measure, "justify": self.justify, "bookStyle": self.book_style, "spread": self.spread,
            "scroll": self.scroll, "print": self.print,
            "rightToLeft": self.right_to_left.iter().map(|(id, is)| (id.to_string(), json!(is))).collect::<serde_json::Map<_, _>>(), "sort": self.sort,
            "rail": self.rail, "railInBook": self.rail_in_book, "lookInBook": self.look_in_book,
        });
        self.goals.write(&mut value);
        value["keys"] = self.keys.to_json();
        value
    }

    /// Written beside and moved over, so that a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let beside = path.with_extension("new");
        std::fs::write(&beside, format!("{:#}\n", self.to_json()))?;
        std::fs::rename(beside, path)
    }
}

/// Recto test is an app beside the real one, with a library of its own, so
/// that trying things never touches anyone's books.
#[cfg(not(feature = "test"))]
mod which {
    pub const NAME: &str = "Recto";
    pub const ID: &str = "com.ryuk.recto";
    pub const FOLDER: &str = "recto";
}
#[cfg(feature = "test")]
mod which {
    pub const NAME: &str = "Recto test";
    pub const ID: &str = "com.ryuk.recto.test";
    pub const FOLDER: &str = "recto-test";
}
pub use which::{ID, NAME};

/// Where the library and the settings are. `RECTO_DATA` puts them elsewhere,
/// so that trying things out never touches the reader's own library.
pub fn data_folder() -> PathBuf {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let folder = var("RECTO_DATA").unwrap_or_else(|| {
        let shared = if cfg!(windows) { var("LOCALAPPDATA") } else { var("XDG_DATA_HOME") };
        let home = || var("HOME").or_else(|| var("USERPROFILE")).unwrap_or_default().join(".local/share");
        shared.unwrap_or_else(home).join(which::FOLDER)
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
    fn backups_carry_over_what_both_devices_share() {
        let goals = Goals { day_minutes: 30, year_books: 24, ..Goals::default() };
        let settings = Settings { theme: "Forest".into(), size: 24, goals, right_to_left: [(7, true)].into(), ..Settings::default() };
        let mut other = Settings { right_to_left: [(9, false)].into(), ..Settings::default() };
        other.restore(&settings.export());
        assert_eq!(other, Settings { right_to_left: [(9, false)].into(), ..settings.clone() });
        // From the phone, where sizes and spacings are other numbers.
        let mut other = settings.clone();
        other.restore(r#"{"theme":"Rose","textSize":21,"spacing":150,"goalDayMinutes":45,"scroll":true}"#);
        assert_eq!((other.theme.as_str(), other.size, other.scroll, other.goals), ("Rose", 24, false, Goals { day_minutes: 45, ..Goals::default() }));
        other.restore("nonsense");
        assert_eq!(other.theme, "Rose");
    }

    #[test]
    fn steps_stay_in_range() {
        let mut settings = Settings::default();
        (0..99).for_each(|_| settings.step_size(1));
        assert_eq!(settings.size, 36);
        (0..99).for_each(|_| settings.step_size(-1));
        assert_eq!(settings.size, 13);
    }
}
