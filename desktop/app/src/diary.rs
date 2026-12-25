//! What the library knows about reading: how long, how fast, and which books.

use jiff::ToSpan;
use jiff::civil::Date;
use recto_core::{Period, Result, Store, Totals};

use crate::dates::{number, of, start};

/// A run of days longer than this is not told apart.
const LONGEST_RUN: i64 = 730;

pub struct Diary {
    pub today: Date,
    pub year: i16,
    /// The year that is shown.
    pub shown: Period,
    /// Everything since the start of this year, or longer ago for runs of days.
    recent: Period,
    /// The last 30 days, and the 30 before.
    last: Totals,
    before: Totals,
}

/// How fast someone reads, in words or characters a minute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Speed {
    pub a_minute: i64,
    pub is_words: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    pub days: i64,
    /// Today is part of it already.
    pub has_today: bool,
    /// The longest this year.
    pub longest: i64,
}

impl Diary {
    pub fn read(store: &Store, today: Date, year: i16) -> Result<Self> {
        let day = number(today);
        let period = |from: Date, to: Date| store.period(number(from), number(to), start(from), start(to));
        let first = |year: i16| Date::new(year.clamp(1970, 9998), 1, 1).unwrap_or(today);
        let days_ago = |days: i64| today.saturating_sub(days.days());
        let tomorrow = today.saturating_add(1.day());
        Ok(Self {
            today,
            year,
            shown: period(first(year), first(year + 1))?,
            recent: period(first(today.year()).min(crate::dates::date(day - LONGEST_RUN)), tomorrow)?,
            last: period(days_ago(29), tomorrow)?.totals,
            before: period(days_ago(59), days_ago(29))?.totals,
        })
    }

    /// From this day up to but not including that one.
    fn seconds(&self, from: i64, to: i64) -> i64 {
        self.recent.days.iter().filter(|(day, _)| (from..to).contains(day)).map(|(_, seconds)| seconds).sum()
    }

    /// Each day of this week, from Monday.
    pub fn week(&self) -> [i64; 7] {
        let monday = number(self.today) - i64::from(self.today.weekday().to_monday_zero_offset());
        std::array::from_fn(|day| self.seconds(monday + day as i64, monday + day as i64 + 1))
    }

    /// The year that is shown by month, and by day of the week from Monday.
    pub fn shares(&self) -> ([i64; 12], [i64; 7]) {
        let (mut months, mut weekdays) = ([0; 12], [0; 7]);
        for &(day, seconds) in &self.shown.days {
            let day = crate::dates::date(day);
            months[usize::from(day.month() as u8) - 1] += seconds;
            weekdays[usize::from(day.weekday().to_monday_zero_offset() as u8)] += seconds;
        }
        (months, weekdays)
    }

    pub fn seconds_today(&self) -> i64 {
        let day = number(self.today);
        self.seconds(day, day + 1)
    }

    /// The last seven days, and the seven before.
    pub fn weeks(&self) -> (i64, i64) {
        let day = number(self.today);
        (self.seconds(day - 6, day + 1), self.seconds(day - 13, day - 6))
    }

    /// Since Monday.
    pub fn seconds_this_week(&self) -> i64 {
        let day = number(self.today);
        self.seconds(day - i64::from(self.today.weekday().to_monday_zero_offset()), day + 1)
    }

    pub fn finished_this_month(&self) -> usize {
        self.recent.finished.iter().filter(|book| of(book.finished_at).first_of_month() == self.today.first_of_month()).count()
    }

    pub fn finished_this_year(&self) -> usize {
        self.recent.finished.iter().filter(|book| of(book.finished_at).year() == self.today.year()).count()
    }

    /// Days in a row with at least a minute. It still counts until today is over.
    pub fn run(&self) -> Run {
        let today = number(self.today);
        let days: Vec<i64> = self.recent.days.iter().filter(|(_, seconds)| *seconds >= 60).map(|(day, _)| *day).collect();
        let has_today = days.last() == Some(&today);
        let mut run = Run { days: 0, has_today, longest: 0 };
        let last = if has_today { today } else { today - 1 };
        run.days = days.iter().rev().zip(0..).take_while(|(day, back)| **day == last - back).count() as i64;
        let (mut length, mut before) = (0, None);
        let first = number(self.today.first_of_year());
        for &day in days.iter().filter(|day| **day >= first) {
            length = if before == Some(day - 1) { length + 1 } else { 1 };
            run.longest = run.longest.max(length);
            before = Some(day);
        }
        run
    }

    /// Of the last 30 days, and by how much it changed from the 30 before.
    pub fn speed(&self) -> Option<(Speed, Option<i64>)> {
        let now = speed(&self.last)?;
        let before = speed(&self.before).filter(|before| before.is_words == now.is_words);
        Some((now, before.map(|before| now.a_minute - before.a_minute)))
    }

    /// Books ahead of the pace that a goal for this year needs, or behind it.
    pub fn ahead(&self, goal: u32) -> f32 {
        let part = f32::from(self.today.day_of_year()) / f32::from(self.today.days_in_year());
        self.finished_this_year() as f32 - goal as f32 * part
    }
}

/// Needs a few minutes of steady reading to say anything, and is as rough as
/// the phone tells it.
pub fn speed(totals: &Totals) -> Option<Speed> {
    let of = |amount: i64, seconds: i64| (seconds >= 5 * 60 && amount > 0).then(|| amount * 60 / seconds / 10 * 10);
    let (words, chars) = (of(totals.words, totals.word_seconds), of(totals.chars, totals.char_seconds));
    match (words, chars) {
        (words, Some(a_minute)) if words.is_none() || totals.char_seconds > totals.word_seconds => Some(Speed { a_minute, is_words: false }),
        (Some(a_minute), _) => Some(Speed { a_minute, is_words: true }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_core::{Identity, Steady};

    #[test]
    fn tells_runs_weeks_and_speed() {
        let mut store = Store::open(":memory:").unwrap();
        let book = Identity { fingerprint: "f".into(), title: "A book".into(), ..Default::default() };
        let (id, _) = store.record_open(&book, "a", 1).unwrap();
        let today = Date::constant(2026, 1, 3);
        let day = number(today);
        let steady = |words, word_seconds| Steady { words, word_seconds, ..Default::default() };
        // Four days in a row over the new year, today not yet; and an old run.
        for back in [1, 2, 3, 4, 40, 41] {
            store.add_reading(id, day - back, 600, &steady(if back < 10 { 2400 } else { 2000 }, 600)).unwrap();
        }
        store.add_reading(id, day - 5, 30, &steady(0, 0)).unwrap();
        let diary = Diary::read(&store, today, 2026).unwrap();
        assert_eq!(diary.run(), Run { days: 4, has_today: false, longest: 2 });
        // Saturday the third; the week began in the year before.
        assert_eq!(diary.week(), [30, 600, 600, 600, 600, 0, 0]);
        let (months, weekdays) = diary.shares();
        assert_eq!((months[0], months.iter().sum::<i64>()), (1200, 1200));
        assert_eq!((weekdays[3], weekdays[4]), (600, 600));
        assert_eq!((diary.seconds_today(), diary.weeks()), (0, (2430, 0)));
        // The third is a Saturday, so the week has all four and the short one.
        assert_eq!(diary.seconds_this_week(), 2430);
        assert_eq!(diary.speed(), Some((Speed { a_minute: 240, is_words: true }, Some(40))));
        assert_eq!(diary.shown.totals.days, 2);
        store.add_reading(id, day, 60, &steady(0, 0)).unwrap();
        let diary = Diary::read(&store, today, 2025).unwrap();
        assert_eq!(diary.run(), Run { days: 5, has_today: true, longest: 3 });
        assert_eq!(diary.shown.totals.days, 5);
    }
}
