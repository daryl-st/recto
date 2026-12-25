//! Every keyboard shortcut, what it does and where. The reader can change
//! them; only what was changed is kept in the settings.

use std::collections::BTreeMap;

use gpui::Keystroke;
use serde_json::{Value, json};

/// Where a shortcut works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Everywhere,
    Desk,
    Book,
    /// Comes before the others in a book while text is selected.
    Selection,
    /// The pages with notes, search and reading time.
    Pages,
}

impl Group {
    pub const ALL: [(Group, &'static str); 5] = [
        (Group::Book, "In a book"),
        (Group::Everywhere, "Everywhere"),
        (Group::Selection, "With text selected"),
        (Group::Desk, "On the desk"),
        (Group::Pages, "On the other pages"),
    ];

    /// Whether one key can not mean something in both.
    fn meets(self, other: Group) -> bool {
        self == other || self == Group::Everywhere || other == Group::Everywhere
    }
}

macro_rules! commands {
    ($($command:ident $group:ident $id:literal $name:literal [$($key:literal),*];)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Command { $($command),* }

        /// Each with where it works, its name in the settings, what people
        /// call it, and the keys it has unless they were changed.
        const COMMANDS: &[(Command, Group, &str, &str, &[&str])] = &[$((Command::$command, Group::$group, $id, $name, &[$($key),*])),*];
    };
}

commands! {
    Onward Book "onward" "On by a screen or page" ["space", "pagedown"];
    Backward Book "backward" "Back by a screen or page" ["shift-space", "pageup"];
    Right Book "right" "Page to the right" ["right", "l"];
    Left Book "left" "Page to the left" ["left", "h"];
    Down Book "down" "Down" ["down", "j"];
    Up Book "up" "Up" ["up", "k"];
    NextChapter Book "nextChapter" "Next chapter" ["ctrl-right"];
    PreviousChapter Book "previousChapter" "Chapter before" ["ctrl-left"];
    Start Book "start" "Start of the chapter" ["home"];
    End Book "end" "End of the chapter" ["end"];
    Return Book "return" "Back to where a link was followed" ["backspace", "alt-left"];
    Contents Book "contents" "Contents" ["c"];
    Marks Book "marks" "Notes in this book" ["m"];
    Search Book "search" "Search in this book" ["/", "ctrl-f"];
    NextHit Book "nextHit" "Next place found" ["n"];
    PreviousHit Book "previousHit" "Place found before" ["shift-n"];
    Bookmark Book "bookmark" "Bookmark" ["b"];
    Look Book "look" "Theme, font and text size" ["a"];
    Scroll Book "scroll" "Scroll or turn pages" ["s"];
    Auto Book "auto" "Let the text move by itself" ["p"];
    Aloud Book "aloud" "Read aloud" ["r"];
    Sleep Book "sleep" "Sleep timer" ["t"];
    Focus Book "focus" "One paragraph at a time" ["z"];
    Larger Book "larger" "Larger" ["+", "=", "ctrl-+", "ctrl-="];
    Smaller Book "smaller" "Smaller" ["-", "ctrl--"];
    UsualSize Book "usualSize" "Usual size" ["0", "ctrl-0"];
    Beside Book "beside" "Another book beside this one" ["v"];
    Other Book "other" "To the other book" ["o", "ctrl-tab"];
    FitWidth Book "fitWidth" "Fit the width of a PDF or comic" ["w"];

    Find Everywhere "find" "Go to a book or chapter, or do something" ["ctrl-k"];
    Shortcuts Everywhere "shortcuts" "These shortcuts" ["?", "f1"];
    Rail Everywhere "rail" "Keep the sidebar beside the page" ["ctrl-b"];
    Preferences Everywhere "preferences" "Settings" ["ctrl-,"];
    OpenFile Everywhere "openFile" "Open a file" ["ctrl-o"];
    Fullscreen Everywhere "fullscreen" "Full screen" ["f11", "f"];
    Quit Everywhere "quit" "Quit" ["ctrl-q", "ctrl-w"];

    Marker1 Selection "marker1" "Highlight, first color" ["1"];
    Marker2 Selection "marker2" "Highlight, second color" ["2"];
    Marker3 Selection "marker3" "Highlight, third color" ["3"];
    Marker4 Selection "marker4" "Highlight, fourth color" ["4"];
    Write Selection "write" "Write a note" ["n"];
    Copy Selection "copy" "Copy" ["ctrl-c"];
    Card Selection "card" "Make a picture of it" ["q"];

    ShelfRight Desk "shelfRight" "Book to the right" ["right", "l"];
    ShelfLeft Desk "shelfLeft" "Book to the left" ["left", "h"];
    ShelfDown Desk "shelfDown" "A row down" ["down", "j"];
    ShelfUp Desk "shelfUp" "A row up" ["up", "k"];
    Read Desk "read" "Read the chosen book, or go on" ["enter", "space"];
    About Desk "about" "About the book" ["i"];
    Folders Desk "folders" "Folders, syncing and backup" ["c"];
    GoNotes Desk "goNotes" "Notes" ["n"];
    GoReading Desk "goReading" "Reading" ["r"];
    GoSearch Desk "goSearch" "Search all books" ["/"];

    Leave Pages "leave" "Back to the desk" ["backspace"];
    Filter Pages "filter" "Look for words in your notes" ["/"];
    Goals Pages "goals" "Reading goals" ["g"];
    LookBack Pages "lookBack" "Look back on the year" ["y"];
    YearBefore Pages "yearBefore" "Year before" ["left", "h"];
    YearAfter Pages "yearAfter" "Year after" ["right", "l"];
}

fn known(command: Command) -> &'static (Command, Group, &'static str, &'static str, &'static [&'static str]) {
    // Every command is in the table, in the same order.
    &COMMANDS[command as usize]
}

pub fn name_of(command: Command) -> &'static str {
    known(command).3
}

/// Commands that work here, and what they are called.
pub fn of(group: Group) -> impl Iterator<Item = (Command, &'static str)> {
    COMMANDS.iter().filter(move |(_, of, ..)| *of == group).map(|(command, _, _, name, _)| (*command, *name))
}

/// The keys of the commands that were changed, by the command's name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Keys(BTreeMap<&'static str, Vec<String>>);

impl Keys {
    pub fn get(&self, command: Command) -> Vec<String> {
        let (_, _, id, _, usual) = known(command);
        self.0.get(id).cloned().unwrap_or_else(|| usual.iter().map(|&key| key.to_owned()).collect())
    }

    /// What a key means here.
    pub fn command(&self, group: Group, stroke: &Keystroke) -> Option<Command> {
        let pressed = name(stroke);
        COMMANDS.iter().find(|(_, of, id, _, usual)| {
            *of == group && match self.0.get(id) {
                Some(keys) => keys.contains(&pressed),
                None => usual.contains(&pressed.as_str()),
            }
        }).map(|(command, ..)| *command)
    }

    pub fn is_changed(&self, command: Command) -> bool {
        self.0.contains_key(known(command).2)
    }

    pub fn is_usual(&self) -> bool {
        self.0.is_empty()
    }

    fn set(&mut self, command: Command, keys: Vec<String>) {
        let (_, _, id, _, usual) = known(command);
        if keys == *usual {
            self.0.remove(id);
        } else {
            self.0.insert(id, keys);
        }
    }

    /// Gives a key to a command, in place of its key number `at` or as one
    /// more. Whatever had the key before loses it, and is told.
    pub fn give(&mut self, command: Command, at: usize, key: String) -> Option<&'static str> {
        let group = known(command).1;
        let mut loser = None;
        for (other, of, _, name, _) in COMMANDS {
            let mut keys = self.get(*other);
            if *other != command && of.meets(group) && keys.contains(&key) {
                keys.retain(|had| *had != key);
                self.set(*other, keys);
                loser = Some(*name);
            }
        }
        let mut keys = self.get(command);
        match keys.get_mut(at) {
            Some(place) => *place = key.clone(),
            None => keys.push(key.clone()),
        }
        // Once is enough.
        let mut seen = std::collections::HashSet::new();
        keys.retain(|key| seen.insert(key.clone()));
        self.set(command, keys);
        loser
    }

    pub fn take(&mut self, command: Command, at: usize) {
        let mut keys = self.get(command);
        if at < keys.len() {
            keys.remove(at);
            self.set(command, keys);
        }
    }

    /// Gives a command its usual keys back, which others may have by now.
    pub fn reset(&mut self, command: Command) {
        let usual = known(command).4;
        self.set(command, Vec::new());
        for key in usual {
            self.give(command, usize::MAX, (*key).to_owned());
        }
    }

    pub fn from_json(value: &Value) -> Self {
        let mut keys = Self::default();
        for (command, _, id, ..) in COMMANDS {
            if let Some(saved) = value[id].as_array() {
                keys.set(*command, saved.iter().filter_map(|key| key.as_str()).filter(|key| !key.is_empty() && key.len() < 40).map(str::to_owned).collect());
            }
        }
        keys
    }

    pub fn to_json(&self) -> Value {
        json!(self.0)
    }
}

/// A pressed key by name, such as "ctrl-right" or "?". Shift is part of the
/// sign where it makes another one.
pub fn name(stroke: &Keystroke) -> String {
    let keys = stroke.modifiers;
    let mut key = stroke.key.as_str();
    let is_sign = |key: &str| key.chars().count() == 1 && !key.chars().all(char::is_alphabetic);
    if is_sign(key)
        && let Some(typed) = stroke.key_char.as_deref().filter(|typed| is_sign(typed) && *typed != " ")
    {
        key = typed;
    }
    let mut name = String::new();
    for (is_held, held) in [(keys.control, "ctrl-"), (keys.alt, "alt-"), (keys.shift && !is_sign(key), "shift-"), (keys.platform, "super-")] {
        if is_held {
            name += held;
        }
    }
    name + key
}

/// A key as it is printed on the keyboard.
pub fn shown(name: &str) -> String {
    let (mut rest, mut said) = (name, String::new());
    for (held, printed) in [("ctrl-", "Ctrl "), ("alt-", "Alt "), ("shift-", "Shift "), ("super-", "Super ")] {
        if let Some(after) = rest.strip_prefix(held).filter(|after| !after.is_empty()) {
            said += printed;
            rest = after;
        }
    }
    said + &match rest {
        "left" => "←".to_owned(),
        "right" => "→".to_owned(),
        "up" => "↑".to_owned(),
        "down" => "↓".to_owned(),
        "-" => "−".to_owned(),
        "pageup" => "Page Up".to_owned(),
        "pagedown" => "Page Down".to_owned(),
        key => key.chars().take(1).flat_map(char::to_uppercase).chain(key.chars().skip(1)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(source: &str, typed: Option<&str>) -> Keystroke {
        Keystroke { key_char: typed.map(str::to_owned), ..Keystroke::parse(source.to_owned().leak()).unwrap() }
    }

    #[test]
    fn no_key_means_two_things_in_one_place() {
        for (index, (command, group, _, _, keys)) in COMMANDS.iter().enumerate() {
            assert_eq!(*command as usize, index);
            for (other, of, _, _, others) in &COMMANDS[index + 1..] {
                if group.meets(*of) {
                    assert!(!keys.iter().any(|key| others.contains(key)), "{command:?} and {other:?}");
                }
            }
        }
    }

    #[test]
    fn signs_are_what_is_typed() {
        assert_eq!(name(&press("shift-/", Some("?"))), "?");
        assert_eq!(name(&press("shift-=", Some("+"))), "+");
        assert_eq!(name(&press("ctrl--", None)), "ctrl--");
        assert_eq!(name(&press("shift-n", Some("N"))), "shift-n");
        assert_eq!(name(&press("shift-space", Some(" "))), "shift-space");
        assert_eq!((shown("ctrl--").as_str(), shown("shift-n").as_str(), shown("pagedown").as_str()), ("Ctrl −", "Shift N", "Page Down"));
    }

    #[test]
    fn a_key_moves_to_its_new_meaning_and_back() {
        let mut keys = Keys::default();
        let b = press("b", Some("b"));
        assert_eq!(keys.command(Group::Book, &b), Some(Command::Bookmark));
        assert_eq!(keys.give(Command::Look, 0, "b".into()), Some("Bookmark"));
        assert_eq!(keys.command(Group::Book, &b), Some(Command::Look));
        assert!(keys.get(Command::Bookmark).is_empty());
        // The same key may mean something else on the desk.
        assert_eq!(keys.give(Command::About, 9, "b".into()), None);
        assert_eq!(keys.get(Command::About), ["i", "b"]);
        assert_eq!(Keys::from_json(&keys.to_json()), keys);
        keys.reset(Command::Bookmark);
        assert_eq!(keys.command(Group::Book, &b), Some(Command::Bookmark));
        assert!(!keys.is_changed(Command::Bookmark) && keys.get(Command::Look).is_empty());
        keys.reset(Command::Look);
        keys.take(Command::About, 1);
        assert!(keys.is_usual());
        assert_eq!(Keys::from_json(&json!({"look": 5, "nonsense": ["x"]})), Keys::default());
    }
}
