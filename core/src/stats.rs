//! Reading statistics: time read, speed, and books finished, for any stretch
//! of days or for one book. Kept in the library and never sent anywhere.

use crate::{Result, Store};
use rusqlite::{OptionalExtension, params};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totals {
    pub seconds: i64,
    /// Words read steadily, and the seconds that took: their ratio is the speed.
    pub words: i64,
    pub word_seconds: i64,
    /// The same for Chinese and Japanese, which are read in characters.
    pub chars: i64,
    pub char_seconds: i64,
    /// Days with any reading.
    pub days: i64,
}

/// What was read steadily, apart from skimming, jumping and pauses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Steady {
    pub words: i64,
    pub word_seconds: i64,
    pub chars: i64,
    pub char_seconds: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookTime {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub seconds: i64,
    pub words: i64,
    pub word_seconds: i64,
    pub chars: i64,
    pub char_seconds: i64,
    /// Milliseconds, or 0 if not finished.
    pub finished_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Period {
    pub totals: Totals,
    /// Each day with any reading, oldest first.
    pub days: Vec<(i64, i64)>,
    /// Books read in the period, the most read first, with the time in the period.
    pub books: Vec<BookTime>,
    /// Books finished in the period, in the order they were finished, with
    /// all the time spent in them.
    pub finished: Vec<BookTime>,
    /// Passages highlighted from moment `since` up to `until`, bookmarks apart.
    pub highlights: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BookStats {
    pub totals: Totals,
    /// The first and the last day it was read, if ever.
    pub first_day: Option<i64>,
    pub last_day: Option<i64>,
    pub finished_at: i64,
    pub added_at: i64,
}

impl Store {
    /// Reading from day `from` up to but not including day `to`. Books count as
    /// finished in it from millisecond `since` up to `until`.
    pub fn period(&self, from: i64, to: i64, since: i64, until: i64) -> Result<Period> {
        let totals = self.db.query_row(
            "SELECT coalesce(sum(seconds), 0), coalesce(sum(words), 0), coalesce(sum(word_seconds), 0),
                 coalesce(sum(chars), 0), coalesce(sum(char_seconds), 0), count(DISTINCT day)
             FROM reading WHERE day >= ?1 AND day < ?2",
            [from, to],
            |r| totals(r, 5),
        )?;
        let days = self
            .db
            .prepare("SELECT day, sum(seconds) FROM reading WHERE day >= ?1 AND day < ?2 GROUP BY day ORDER BY day")?
            .query_map([from, to], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let books = self
            .db
            .prepare(
                "SELECT b.id, b.title, b.author, sum(r.seconds), sum(r.words), sum(r.word_seconds),
                     sum(r.chars), sum(r.char_seconds), b.finished_at
                 FROM reading r JOIN books b ON b.id = r.book_id WHERE r.day >= ?1 AND r.day < ?2
                 GROUP BY b.id ORDER BY sum(r.seconds) DESC, b.title",
            )?
            .query_map([from, to], book_time)?
            .collect::<rusqlite::Result<_>>()?;
        let finished = self
            .db
            .prepare(
                "SELECT b.id, b.title, b.author, coalesce(sum(r.seconds), 0), coalesce(sum(r.words), 0),
                     coalesce(sum(r.word_seconds), 0), coalesce(sum(r.chars), 0), coalesce(sum(r.char_seconds), 0), b.finished_at
                 FROM books b LEFT JOIN reading r ON r.book_id = b.id
                 WHERE b.finished AND b.finished_at >= ?1 AND b.finished_at < ?2
                 GROUP BY b.id ORDER BY b.finished_at",
            )?
            .query_map(params![since, until], book_time)?
            .collect::<rusqlite::Result<_>>()?;
        let highlights = self.db.query_row(
            "SELECT count(*) FROM annotations WHERE created_at >= ?1 AND created_at < ?2 AND start <> end",
            [since, until],
            |r| r.get(0),
        )?;
        Ok(Period { totals, days, books, finished, highlights })
    }

    pub fn book_stats(&self, book: i64) -> Result<BookStats> {
        let Some((finished_at, added_at)) = self
            .db
            .query_row("SELECT CASE WHEN finished THEN finished_at ELSE 0 END, added_at FROM books WHERE id = ?1", [book], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
        else {
            return Ok(BookStats::default());
        };
        let (totals, first_day, last_day) = self.db.query_row(
            "SELECT coalesce(sum(seconds), 0), coalesce(sum(words), 0), coalesce(sum(word_seconds), 0),
                 coalesce(sum(chars), 0), coalesce(sum(char_seconds), 0), count(*), min(day), max(day)
             FROM reading WHERE book_id = ?1",
            [book],
            |r| Ok((totals(r, 5)?, r.get(6)?, r.get(7)?)),
        )?;
        Ok(BookStats { totals, first_day, last_day, finished_at, added_at })
    }
}

impl Store {
    /// The password that opened a locked PDF before.
    pub fn password(&self, fingerprint: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT password FROM passwords WHERE fingerprint = ?1", [fingerprint], |r| r.get(0)).optional()?)
    }

    pub fn save_password(&self, fingerprint: &str, password: &str) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO passwords (fingerprint, password) VALUES (?1, ?2)", [fingerprint, password])?;
        Ok(())
    }
}

/// Totals from the first five columns, and the days from column `days`.
fn totals(r: &rusqlite::Row, days: usize) -> rusqlite::Result<Totals> {
    Ok(Totals {
        seconds: r.get(0)?,
        words: r.get(1)?,
        word_seconds: r.get(2)?,
        chars: r.get(3)?,
        char_seconds: r.get(4)?,
        days: r.get(days)?,
    })
}

fn book_time(r: &rusqlite::Row) -> rusqlite::Result<BookTime> {
    Ok(BookTime {
        id: r.get(0)?,
        title: r.get(1)?,
        author: r.get(2)?,
        seconds: r.get(3)?,
        words: r.get(4)?,
        word_seconds: r.get(5)?,
        chars: r.get(6)?,
        char_seconds: r.get(7)?,
        finished_at: r.get(8)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Identity;

    fn store() -> Store {
        Store::open(":memory:").unwrap()
    }

    fn book(store: &mut Store, fingerprint: &str, title: &str) -> i64 {
        let identity = Identity { fingerprint: fingerprint.into(), title: title.into(), ..Default::default() };
        store.record_open(&identity, "", 1).unwrap().0
    }

    #[test]
    fn sums_up_periods_and_books() {
        let mut store = store();
        let (a, b) = (book(&mut store, "aaaa", "Anna"), book(&mut store, "bbbb", "Bleak"));
        let words = |words, word_seconds| Steady { words, word_seconds, ..Default::default() };
        store.add_reading(a, 10, 600, &words(2_000, 500)).unwrap();
        store.add_reading(a, 11, 300, &Steady::default()).unwrap();
        store.add_reading(b, 11, 1_200, &words(5_000, 1_000)).unwrap();
        store.add_reading(b, 20, 60, &Steady { chars: 100, char_seconds: 30, ..words(0, 0) }).unwrap();
        store.set_finished(a, true).unwrap();
        store.db.execute("UPDATE books SET finished_at = 5000 WHERE id = ?1", [a]).unwrap();

        // A highlight and a bookmark in the period, and a highlight after it.
        for (start, end, created_at) in [(1, 5, 4_500), (3, 3, 4_600), (1, 5, 7_000)] {
            store.save_annotation(&crate::Annotation { book: a, start, end, quote: "q".into(), created_at, ..Default::default() }).unwrap();
        }
        let period = store.period(10, 12, 4_000, 6_000).unwrap();
        assert_eq!(period.totals, Totals { seconds: 2_100, words: 7_000, word_seconds: 1_500, chars: 0, char_seconds: 0, days: 2 });
        assert_eq!(period.days, [(10, 600), (11, 1_500)]);
        assert_eq!(period.books.iter().map(|b| (b.id, b.seconds)).collect::<Vec<_>>(), [(b, 1_200), (a, 900)]);
        assert_eq!(period.finished.iter().map(|b| (b.id, b.seconds, b.finished_at)).collect::<Vec<_>>(), [(a, 900, 5_000)]);
        assert_eq!(period.highlights, 1);
        // Outside the moments given, nothing was finished.
        assert!(store.period(10, 12, 6_000, 9_000).unwrap().finished.is_empty());

        let stats = store.book_stats(b).unwrap();
        assert_eq!(stats.totals, Totals { seconds: 1_260, words: 5_000, word_seconds: 1_000, chars: 100, char_seconds: 30, days: 2 });
        assert_eq!((stats.first_day, stats.last_day, stats.finished_at), (Some(11), Some(20), 0));
        assert_eq!(store.book_stats(a).unwrap().finished_at, 5_000);
        assert_eq!(store.book_stats(999).unwrap(), BookStats::default());
    }

    #[test]
    fn keeps_passwords_apart_from_backups() {
        let store = store();
        assert_eq!(store.password("ffff").unwrap(), None);
        store.save_password("ffff", "open sesame").unwrap();
        store.save_password("ffff", "new one").unwrap();
        assert_eq!(store.password("ffff").unwrap().as_deref(), Some("new one"));
        assert!(!store.backup("{}", 0).unwrap().contains("new one"));
    }
}
