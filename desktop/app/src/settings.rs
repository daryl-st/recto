//! How reading looks. Few choices, kept in one small file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::fonts;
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

/// How the text of a book is set. A book can have its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub family: usize,
    pub size: u32,
    pub spacing: usize,
    pub measure: usize,
    pub justify: bool,
    pub book_style: bool,
    pub scroll: bool,
}

/// Steps of the warm light, and of how fast the text moves by itself.
pub const WARMEST: usize = 5;
pub const PACES: usize = 12;
/// How fast books are read aloud, as on the phone.
pub const SPEEDS: [f32; 6] = [0.8, 1.0, 1.2, 1.4, 1.6, 2.0];
pub const SPEED_NAMES: [&str; 6] = ["0.8×", "1×", "1.2×", "1.4×", "1.6×", "2×"];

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
    /// Books that are set in their own way.
    pub styles: BTreeMap<i64, Style>,
    /// Takes the blue out of everything, by step.
    pub warmth: usize,
    /// The white around the pages of a PDF is left out.
    pub crop: bool,
    /// The screen does not turn off over a page.
    pub awake: bool,
    /// How fast the text moves by itself, by step.
    pub pace: usize,
    /// One of [`SPEEDS`].
    pub voice: usize,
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

impl Style {
    fn to_json(self) -> Value {
        json!({
            "family": if self.family < FAMILIES.len() { json!(self.family) } else { json!(fonts::family(self.family)) },
            "size": self.size, "spacing": self.spacing, "measure": self.measure,
            "justify": self.justify, "bookStyle": self.book_style, "scroll": self.scroll,
        })
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self { theme: "Auto".into(), accent: 0, glow: 2, family: 0, size: 19, spacing: 2, measure: 1, justify: true, book_style: true, spread: true, scroll: false, print: true, right_to_left: BTreeMap::new(), styles: BTreeMap::new(), warmth: 0, crop: false, awake: false, pace: 3, voice: 1, goals: Goals::default(), keys: Keys::default(), sort: 0, rail: true, rail_in_book: false, look_in_book: false }
    }
}

impl Settings {
    pub fn style(&self) -> Style {
        Style { family: self.family, size: self.size, spacing: self.spacing, measure: self.measure, justify: self.justify, book_style: self.book_style, scroll: self.scroll }
    }

    fn wear(&mut self, style: Style) {
        let Style { family, size, spacing, measure, justify, book_style, scroll } = style;
        (self.family, self.size, self.spacing, self.measure) = (family, size, spacing, measure);
        (self.justify, self.book_style, self.scroll) = (justify, book_style, scroll);
    }

    /// A font was taken away, so that nothing can be set in it any more.
    pub fn lose(&mut self, family: usize) {
        let lost = self.styles.values_mut().map(|style| &mut style.family).chain([&mut self.family]);
        lost.filter(|own| **own == family).for_each(|own| *own = 0);
    }

    /// As they are for one book, which may be set in its own way.
    pub fn of_book(&self, book: Option<i64>) -> Self {
        let mut own = self.clone();
        if let Some(style) = book.and_then(|book| self.styles.get(&book)) {
            own.wear(*style);
        }
        own
    }

    /// Changes them from within a book. How its text is set stays with it if
    /// it has a way of its own, and goes back to that of all books if not any more.
    pub fn change_in(&mut self, book: Option<i64>, change: impl FnOnce(&mut Self)) {
        let general = self.style();
        let had = book.is_some_and(|book| self.styles.contains_key(&book));
        *self = self.of_book(book);
        change(self);
        let style = self.style();
        let own = book.and_then(|book| self.styles.get_mut(&book)).map(|own| *own = style);
        if had || own.is_some() {
            self.wear(general);
        }
    }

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
        let style = |value: &Value, or: Style| {
            let number = |key: &str, or: usize| value[key].as_u64().map_or(or, |n| n.min(1000) as usize);
            let flag = |key: &str, or: bool| value[key].as_bool().unwrap_or(or);
            Style {
                // One that was added goes by its name, and may be gone.
                family: match &value["family"] {
                    Value::String(name) => fonts::own(name).unwrap_or(0),
                    _ => Some(number("family", or.family)).filter(|&index| index < FAMILIES.len() || index == or.family).unwrap_or(FAMILIES.len() - 1),
                },
                size: (number("size", or.size as usize) as u32).clamp(*SIZES.start(), *SIZES.end()),
                spacing: number("spacing", or.spacing).min(SPACINGS.len() - 1),
                measure: number("measure", or.measure).min(MEASURES.len() - 1),
                justify: flag("justify", or.justify),
                book_style: flag("bookStyle", or.book_style),
                scroll: flag("scroll", or.scroll),
            }
        };
        let general = style(value, default.style());
        let mut read = Self {
            theme: value["theme"].as_str().unwrap_or(&default.theme).to_owned(),
            accent: number("accent", default.accent).min(ACCENTS.len() - 1),
            glow: number("glow", default.glow).min(GLOWS.len() - 1),
            spread: flag("spread", default.spread),
            print: flag("print", default.print),
            right_to_left: value["rightToLeft"].as_object().into_iter().flatten().filter_map(|(id, is)| Some((id.parse().ok()?, is.as_bool()?))).collect(),
            styles: value["styles"].as_object().into_iter().flatten().filter_map(|(id, own)| Some((id.parse().ok()?, style(own, general)))).collect(),
            warmth: number("warmth", default.warmth).min(WARMEST),
            crop: flag("crop", default.crop),
            awake: flag("awake", default.awake),
            pace: number("pace", default.pace).min(PACES - 1),
            voice: number("voice", default.voice).min(SPEEDS.len() - 1),
            goals: Goals::from_json(value),
            keys: Keys::from_json(&value["keys"]),
            sort: number("sort", 0).min(4),
            rail: flag("rail", default.rail),
            rail_in_book: flag("railInBook", default.rail_in_book),
            look_in_book: flag("lookInBook", default.look_in_book),
            ..default
        };
        read.wear(general);
        read
    }

    /// For a backup. The theme and the goals are the phone's too, under the
    /// same names; the rest is measured differently there, so it is apart.
    pub fn export(&self) -> String {
        let mut own = self.to_json();
        // Books have other numbers in another library.
        if let Some(own) = own.as_object_mut() {
            own.remove("rightToLeft");
            own.remove("styles");
        }
        let mut all = json!({ "theme": self.theme, "desktop": own });
        self.goals.write(&mut all);
        all.to_string()
    }

    /// Takes over the settings of a backup, as far as they make sense here.
    pub fn restore(&mut self, text: &str) {
        let Ok(saved) = serde_json::from_str::<Value>(text) else { return };
        if saved["desktop"].is_object() {
            let (right_to_left, styles) = (std::mem::take(&mut self.right_to_left), std::mem::take(&mut self.styles));
            *self = Self { right_to_left, styles, ..Self::from_json(&saved["desktop"]) };
        }
        if let Some(theme) = saved["theme"].as_str().filter(|name| *name == "Auto" || PALETTES.iter().any(|palette| palette.name == *name)) {
            self.theme = theme.to_owned();
        }
        if GOALS.iter().any(|key| saved[key].is_u64()) {
            self.goals = Goals::from_json(&saved);
        }
    }

    fn to_json(&self) -> Value {
        let mut value = self.style().to_json();
        let rest = json!({
            "theme": self.theme, "accent": self.accent, "glow": self.glow, "spread": self.spread, "print": self.print,
            "styles": self.styles.iter().map(|(id, style)| (id.to_string(), style.to_json())).collect::<serde_json::Map<_, _>>(),
            "warmth": self.warmth, "crop": self.crop, "awake": self.awake, "pace": self.pace, "voice": self.voice,
            "rightToLeft": self.right_to_left.iter().map(|(id, is)| (id.to_string(), json!(is))).collect::<serde_json::Map<_, _>>(), "sort": self.sort,
            "rail": self.rail, "railInBook": self.rail_in_book, "lookInBook": self.look_in_book,
        });
        if let (Some(value), Value::Object(mut rest)) = (value.as_object_mut(), rest) {
            value.append(&mut rest);
        }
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

/// Where the fonts are that the reader added.
pub fn fonts_folder() -> PathBuf {
    data_folder().join("fonts")
}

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
    fn a_book_can_be_set_in_its_own_way() {
        let mut settings = Settings { size: 20, ..Settings::default() };
        let own = |settings: &Settings| settings.of_book(Some(7)).size;
        settings.change_in(Some(7), |s| s.size = 21);
        assert_eq!((settings.size, own(&settings)), (21, 21));
        settings.change_in(Some(7), |s| _ = s.styles.insert(7, s.style()));
        settings.change_in(Some(7), |s| (s.size, s.theme) = (30, "Rose".into()));
        // The theme is that of all books.
        assert_eq!((settings.size, own(&settings), settings.theme.as_str()), (21, 30, "Rose"));
        settings.change_in(Some(8), |s| s.size = 18);
        assert_eq!((settings.size, own(&settings)), (18, 30));
        assert_eq!(Settings::from_json(&settings.to_json()), settings);
        settings.change_in(Some(7), |s| _ = s.styles.remove(&7));
        assert_eq!((settings.size, own(&settings)), (18, 18));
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
