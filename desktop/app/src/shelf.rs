//! Which books the shelf shows, and in what order. The same rules as on the
//! phone.

use std::cmp::Ordering;
use std::collections::HashSet;

use recto_core::{Collection, ShelfBook};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Recent,
    Added,
    Title,
    Author,
    Series,
}

impl Sort {
    pub const ALL: [(Self, &str); 5] =
        [(Self::Recent, "Last read"), (Self::Added, "Newest"), (Self::Title, "Title"), (Self::Author, "Author"), (Self::Series, "Series")];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    All,
    Reading,
    Unread,
    Finished,
    Collection(i64),
}

impl Show {
    pub const FIXED: [(Self, &str); 4] =
        [(Self::All, "All books"), (Self::Reading, "Started"), (Self::Unread, "Not started"), (Self::Finished, "Finished")];

    pub fn has(self, book: &ShelfBook, collections: &[Collection]) -> bool {
        match self {
            Self::All => true,
            Self::Reading => book.opened_at > 0 && !book.finished,
            Self::Unread => book.opened_at == 0 && !book.finished,
            Self::Finished => book.finished,
            Self::Collection(id) => collections.iter().any(|c| c.id == id && c.books.contains(&book.id)),
        }
    }
}

/// Books under one name, or under none.
#[derive(Debug, PartialEq)]
pub struct Group {
    pub title: Option<String>,
    /// Indices into the books that were arranged.
    pub books: Vec<usize>,
}

/// `books` come most recently read first, then newest.
pub fn arrange(books: &[ShelfBook], collections: &[Collection], show: Show, sort: Sort) -> Vec<Group> {
    let members: HashSet<i64> = match show {
        Show::Collection(id) => collections.iter().filter(|c| c.id == id).flat_map(|c| c.books.iter().copied()).collect(),
        _ => HashSet::new(),
    };
    let is_shown = |book: &ShelfBook| if let Show::Collection(_) = show { members.contains(&book.id) } else { show.has(book, &[]) };
    let mut shown: Vec<(Key, usize)> =
        books.iter().enumerate().filter(|(_, book)| is_shown(book)).map(|(index, book)| (Key::new(book, sort), index)).collect();
    // Equal ones stay in the order they came.
    shown.sort_by(|a, b| a.0.compare(&b.0));
    let name = |book: &ShelfBook| match sort {
        Sort::Author => Some(if book.author.is_empty() { "Unknown author".into() } else { book.author.clone() }),
        Sort::Series => Some(if book.series.is_empty() { "Not in a series".into() } else { book.series.clone() }),
        _ => None,
    };
    let mut groups: Vec<Group> = Vec::new();
    for (_, index) in shown {
        let title = name(&books[index]);
        match groups.last_mut().filter(|group| group.title == title) {
            Some(group) => group.books.push(index),
            None => groups.push(Group { title, books: vec![index] }),
        }
    }
    groups
}

struct Key {
    /// Books without a name to group by go last.
    is_nameless: bool,
    group: String,
    number: f32,
    title: String,
    /// Later is first.
    time: i64,
}

impl Key {
    fn new(book: &ShelfBook, sort: Sort) -> Self {
        let mut key = Self { is_nameless: false, group: String::new(), number: 0.0, title: String::new(), time: 0 };
        match sort {
            Sort::Recent => return key,
            Sort::Added => key.time = book.added_at,
            Sort::Title => key.title = sortable(&book.title),
            Sort::Author => {
                key.is_nameless = book.author.is_empty();
                // The name itself keeps two authors apart who sort alike.
                key.group = sortable(if book.author_sort.is_empty() { &book.author } else { &book.author_sort }) + "\u{0}" + &book.author;
                key.title = sortable(&book.title);
            }
            Sort::Series => {
                key.is_nameless = book.series.is_empty();
                key.group = sortable(&book.series) + "\u{0}" + &book.series;
                key.number = if key.is_nameless { 0.0 } else { book.series_index.unwrap_or(f32::MAX) };
                key.title = sortable(&book.title);
            }
        }
        key
    }

    fn compare(&self, other: &Self) -> Ordering {
        (self.is_nameless.cmp(&other.is_nameless))
            .then_with(|| self.group.cmp(&other.group))
            .then_with(|| self.number.total_cmp(&other.number))
            .then_with(|| self.title.cmp(&other.title))
            .then_with(|| other.time.cmp(&self.time))
    }
}

/// Text to sort and search by: no leading article, no accents, and numbers in
/// the order they count.
pub fn sortable(text: &str) -> String {
    let plain = plain(text);
    let start = ["the ", "an ", "a "].iter().find_map(|article| plain.strip_prefix(article)).unwrap_or(&plain);
    let mut key = String::with_capacity(start.len() + 8);
    let mut digits = String::new();
    for c in start.chars().chain(['\u{0}']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            key += &format!("{:0>8}", digits.trim_start_matches('0'));
            digits.clear();
        }
        if c != '\u{0}' {
            key.push(c);
        }
    }
    key
}

/// Lower case and without the accents of European languages.
pub fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.trim().chars().flat_map(char::to_lowercase) {
        plain.push_str(match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
            'æ' => "ae",
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
            'ď' | 'đ' | 'ð' => "d",
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
            'ì'..='ï' | 'ĩ' | 'ī' | 'į' | 'ı' => "i",
            'ł' | 'ľ' | 'ĺ' | 'ļ' => "l",
            'ñ' | 'ń' | 'ņ' | 'ň' => "n",
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => "o",
            'œ' => "oe",
            'ř' | 'ŕ' => "r",
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
            'ß' => "ss",
            'ţ' | 'ť' | 'ț' => "t",
            'ù'..='ü' | 'ũ' | 'ū' | 'ů' | 'ű' | 'ų' => "u",
            'ý' | 'ÿ' => "y",
            'ź' | 'ż' | 'ž' => "z",
            '’' => "'",
            // Accents that stand on their own, and what is seen as a space.
            '\u{300}'..='\u{36f}' => "",
            '\u{a0}' => " ",
            _ => {
                plain.push(c);
                continue;
            }
        });
    }
    plain
}

/// How well a book or a chapter answers what was typed; higher is better.
/// Every word must begin a word of the text.
pub fn matches(typed: &str, text: &str) -> Option<u32> {
    let text = plain(text);
    let mut score = 0;
    for word in plain(typed).split_whitespace() {
        let at = text.match_indices(word).map(|(at, _)| at).find(|&at| !text[..at].ends_with(char::is_alphanumeric))?;
        score += if at == 0 { 3 } else { 1 };
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(id: i64, title: &str, author: &str, series: &str, opened_at: i64) -> ShelfBook {
        ShelfBook {
            id,
            uri: format!("/{id}"),
            title: title.into(),
            author: author.into(),
            author_sort: author.split(' ').rev().collect::<Vec<_>>().join(", "),
            series: series.into(),
            series_index: Some(id as f32),
            format: "EPUB".into(),
            progress: 0.0,
            finished: id == 4,
            opened_at,
            added_at: 100 - id,
            in_folder: true,
        }
    }

    fn library() -> Vec<ShelfBook> {
        vec![
            book(1, "The Zebra", "Anna Young", "", 9),
            book(2, "Éclair 10", "Ben Adams", "Cakes", 5),
            book(3, "Eclair 9", "Ben Adams", "Cakes", 0),
            book(4, "A Mole", "", "", 0),
        ]
    }

    fn order(show: Show, sort: Sort) -> Vec<i64> {
        let books = library();
        let collections = [Collection { id: 7, name: "Mine".into(), books: vec![1, 4] }];
        arrange(&books, &collections, show, sort).iter().flat_map(|g| g.books.iter().map(|&i| books[i].id)).collect()
    }

    #[test]
    fn sorts_as_people_do() {
        assert_eq!(order(Show::All, Sort::Recent), [1, 2, 3, 4]);
        assert_eq!(order(Show::All, Sort::Title), [3, 2, 4, 1]);
        assert_eq!(order(Show::All, Sort::Added), [1, 2, 3, 4]);
        assert_eq!(order(Show::All, Sort::Author), [3, 2, 1, 4]);
        assert_eq!(order(Show::All, Sort::Series), [2, 3, 4, 1]);
    }

    #[test]
    fn groups_have_names_and_the_nameless_go_last() {
        let books = library();
        let titles = |sort| arrange(&books, &[], Show::All, sort).into_iter().map(|g| g.title).collect::<Vec<_>>();
        assert_eq!(titles(Sort::Author), [Some("Ben Adams".into()), Some("Anna Young".into()), Some("Unknown author".into())]);
        assert_eq!(titles(Sort::Series), [Some("Cakes".into()), Some("Not in a series".into())]);
        assert_eq!(titles(Sort::Title), [None]);
        assert!(arrange(&[], &[], Show::All, Sort::Title).is_empty());
    }

    #[test]
    fn shows_only_what_was_asked_for() {
        assert_eq!(order(Show::Reading, Sort::Recent), [1, 2]);
        assert_eq!(order(Show::Unread, Sort::Recent), [3]);
        assert_eq!(order(Show::Finished, Sort::Recent), [4]);
        assert_eq!(order(Show::Collection(7), Sort::Recent), [1, 4]);
        assert!(order(Show::Collection(8), Sort::Recent).is_empty());
    }

    #[test]
    fn finds_by_the_start_of_words() {
        assert!(matches("ecl 10", "Éclair 10").is_some());
        assert!(matches("lair", "Éclair 10").is_none());
        assert!(matches("adams ecl", "Éclair 10 Ben Adams").is_some());
        assert!(matches("ecl", "Éclair 10") > matches("ben", "Éclair 10 Ben Adams"));
        assert_eq!(matches("  ", "anything"), Some(0));
    }
}
