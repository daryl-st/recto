//! A month or a year in reading: the few facts worth telling.

use std::collections::BTreeMap;

use jiff::ToSpan;
use jiff::civil::Date;
use recto_core::{BookTime, MarkedBook, Period, Result, Store};

use crate::dates::{date, duration, number, start};
use crate::diary::{Speed, speed};

pub const NOVEL_WORDS: i64 = 90_000;

pub struct Facts {
    /// "November 2026" or "2026".
    pub name: String,
    pub is_year: bool,
    /// The first day, counted from 1970, and the day after the last.
    pub first: i64,
    pub end: i64,
    /// How many of these days there have been.
    pub passed: i64,
    pub seconds: i64,
    /// Seconds on each day read.
    pub days: BTreeMap<i64, i64>,
    /// The most days read one after another, and the last of them.
    pub run: (i64, i64),
    /// The day with the most reading, and how much.
    pub busiest: Option<(i64, i64)>,
    /// The day of the week with the most reading, from Monday, once there is
    /// enough to tell.
    pub weekday: Option<usize>,
    /// The month with the most reading, for a year.
    pub month: Option<usize>,
    /// Seconds in each month of a year, or on each day of a month.
    pub parts: Vec<i64>,
    /// The most read first.
    pub books: Vec<BookTime>,
    pub finished: Vec<BookTime>,
    pub speed: Option<Speed>,
    pub highlights: i64,
    pub words: i64,
    pub chars: i64,
    /// A passage highlighted in this time, and the book it is from.
    pub kept: Option<(String, String)>,
}

/// The most days in a row, and the last of them.
fn longest_run(days: impl Iterator<Item = i64>) -> (i64, i64) {
    let (mut longest, mut end, mut run, mut last) = (0, 0, 0, i64::MIN);
    for day in days {
        run = if last.checked_add(1) == Some(day) { run + 1 } else { 1 };
        if run > longest {
            (longest, end) = (run, day);
        }
        last = day;
    }
    (longest, end)
}

fn most(all: &[i64]) -> Option<usize> {
    let most = *all.iter().max()?;
    all.iter().position(|seconds| *seconds == most && most > 0)
}

/// The one worth coming back to: with a note, and neither short nor long.
fn kept(marked: &[MarkedBook], since: i64, until: i64) -> Option<(String, String)> {
    let all = marked.iter().flat_map(|book| book.annotations.iter().map(move |mark| (mark, book)));
    let length = |quote: &str| quote.trim().chars().count() as i64;
    let good = all.filter(|(mark, _)| !mark.is_bookmark() && (since..until).contains(&mark.created_at) && (20..=600).contains(&length(&mark.quote)));
    let best = good.max_by_key(|(mark, _)| i64::from(!mark.note.trim().is_empty()) * 1000 - (length(&mark.quote) - 160).abs());
    best.map(|(mark, book)| (mark.quote.clone(), book.title.clone()))
}

impl Facts {
    /// Of a year, or of one of its months, counted from 1.
    pub fn read(store: &Store, today: Date, year: i16, month: Option<i8>) -> Result<Self> {
        let first = Date::new(year.clamp(1970, 9998), month.unwrap_or(1).clamp(1, 12), 1).unwrap_or(today);
        let end = first.saturating_add(if month.is_some() { 1.month() } else { 12.months() });
        let (since, until) = (start(first), start(end));
        let period = store.period(number(first), number(end), since, until)?;
        let kept = kept(&store.marked_books()?, since, until);
        Ok(Self::of(period, first, end, today, month.is_none(), kept))
    }

    fn of(period: Period, first: Date, end: Date, today: Date, is_year: bool, kept: Option<(String, String)>) -> Self {
        let (from, to) = (number(first), number(end));
        let days: BTreeMap<i64, i64> = period.days.iter().copied().filter(|(_, seconds)| *seconds > 0).collect();
        let (mut weekdays, mut months) = ([0; 7], vec![0; 12]);
        for (&day, seconds) in &days {
            let day = date(day);
            weekdays[usize::from(day.weekday().to_monday_zero_offset() as u8)] += seconds;
            months[usize::from(day.month() as u8) - 1] += seconds;
        }
        // One day of the week says little until there were a few.
        let tells = weekdays.iter().filter(|seconds| **seconds > 0).count() >= 2 && days.len() >= 4;
        let month = most(&months).filter(|_| is_year && months.iter().filter(|seconds| **seconds > 0).count() >= 2);
        Self {
            name: first.strftime(if is_year { "%Y" } else { "%B %Y" }).to_string(),
            is_year,
            first: from,
            end: to,
            passed: (number(today) + 1).clamp(from + 1, to) - from,
            seconds: period.totals.seconds,
            run: longest_run(days.keys().copied()),
            busiest: days.iter().max_by_key(|(day, seconds)| (**seconds, -**day)).map(|(day, seconds)| (*day, *seconds)),
            weekday: most(&weekdays).filter(|_| tells),
            month,
            parts: if is_year { months } else { (from..to).map(|day| days.get(&day).copied().unwrap_or(0)).collect() },
            books: period.books.into_iter().filter(|book| book.seconds >= 60).collect(),
            finished: period.finished,
            speed: speed(&period.totals),
            highlights: period.highlights,
            words: period.totals.words,
            chars: period.totals.chars,
            days,
            kept,
        }
    }

    /// Too little to look back on.
    pub fn is_empty(&self) -> bool {
        self.seconds < 60 || self.days.is_empty()
    }

    /// Every book read or finished, once, the most read first.
    pub fn shelf(&self) -> Vec<&BookTime> {
        let mut all: Vec<&BookTime> = Vec::new();
        for book in self.books.iter().chain(&self.finished) {
            if all.iter().all(|known| known.id != book.id) {
                all.push(book);
            }
        }
        all
    }

    /// "About 135,000 words, as long as 2 novels."
    pub fn amount(&self) -> Option<String> {
        if self.chars > self.words {
            return (self.chars >= 1000).then(|| format!("About {} characters.", grouped(self.chars)));
        }
        let novels = self.words as f64 / NOVEL_WORDS as f64;
        let like = match novels {
            1.5.. => format!(", as long as {novels:.0} novels"),
            0.8.. => ", about one novel".into(),
            0.3.. => ", as long as a short novel".into(),
            _ => String::new(),
        };
        (self.words >= 1000).then(|| format!("About {} words{like}.", grouped(self.words)))
    }
}

/// With a comma after the thousands.
fn grouped(number: i64) -> String {
    let digits = number.to_string();
    digits.char_indices().fold(String::new(), |mut all, (at, digit)| {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            all.push(',');
        }
        all.push(digit);
        all
    })
}

/// Where there is little room: a hundred hours need no minutes.
pub fn short_time(seconds: i64) -> String {
    if seconds >= 100 * 3600 { format!("{} h", (seconds + 1800) / 3600) } else { duration(seconds) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_core::Totals;

    fn period(days: Vec<(i64, i64)>, words: i64) -> Period {
        let seconds = days.iter().map(|day| day.1).sum();
        Period { totals: Totals { seconds, words, ..Totals::default() }, days, ..Period::default() }
    }

    #[test]
    fn a_month_comes_to_a_few_facts() {
        let (first, end) = (Date::constant(2026, 12, 1), Date::constant(2027, 1, 1));
        let from = number(first);
        // Tuesday to Thursday, then Sunday, and Tuesday again.
        let read = period(vec![(from, 600), (from + 1, 1200), (from + 2, 600), (from + 5, 3000), (from + 7, 900)], 135_000);
        let facts = Facts::of(read, first, end, Date::constant(2026, 12, 10), false, None);
        assert_eq!((facts.name.as_str(), facts.passed, facts.end - facts.first), ("December 2026", 10, 31));
        assert_eq!((facts.run, facts.busiest, facts.weekday), ((3, from + 2), Some((from + 5, 3000)), Some(6)));
        assert_eq!((facts.parts.len(), facts.parts[5], facts.month), (31, 3000, None));
        assert_eq!(facts.amount().unwrap(), "About 135,000 words, as long as 2 novels.");
        assert!(!facts.is_empty());
    }

    #[test]
    fn a_year_names_its_best_month_and_an_empty_one_nothing() {
        let (first, end) = (Date::constant(2025, 1, 1), Date::constant(2026, 1, 1));
        let from = number(first);
        let facts = Facts::of(period(vec![(from, 600), (from + 40, 1200)], 900), first, end, Date::constant(2026, 12, 10), true, None);
        assert_eq!((facts.name.as_str(), facts.passed, facts.month, facts.weekday, facts.amount()), ("2025", 365, Some(1), None, None));
        assert!(Facts::of(period(Vec::new(), 0), first, end, first, true, None).is_empty());
        assert_eq!((longest_run([].into_iter()), grouped(1_234_567), grouped(12)), ((0, 0), "1,234,567".into(), "12".into()));
    }
}
