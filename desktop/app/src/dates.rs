//! Days where the reader is, counted from 1970 as in the library.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{ToSpan, Zoned};

const FIRST: Date = Date::constant(1970, 1, 1);

pub fn today() -> Date {
    Zoned::now().date()
}

pub fn number(date: Date) -> i64 {
    date.duration_since(FIRST).as_hours() / 24
}

pub fn date(number: i64) -> Date {
    FIRST.saturating_add(number.clamp(-700_000, 2_900_000).days())
}

/// The first moment of a day, in milliseconds since 1970.
pub fn start(date: Date) -> i64 {
    date.to_zoned(TimeZone::system()).map_or(number(date) * 86_400_000, |start| start.timestamp().as_millisecond())
}

/// The day of a moment in milliseconds since 1970.
pub fn of(moment: i64) -> Date {
    jiff::Timestamp::from_millisecond(moment).map_or(FIRST, |moment| moment.to_zoned(TimeZone::system()).date())
}

/// "25 min", "1 h" or "1 h 5 min".
pub fn duration(seconds: i64) -> String {
    let minutes = (seconds + 30) / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// The same in words, for a sentence: "25 minutes" or "1 hour 5 minutes".
pub fn spoken(seconds: i64) -> String {
    let some = |n: i64, one: &str| (n > 0).then(|| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") });
    let minutes = (seconds + 30) / 60;
    let parts: Vec<String> = [some(minutes / 60, "hour"), some(minutes % 60, "minute")].into_iter().flatten().collect();
    if parts.is_empty() { "0 minutes".into() } else { parts.join(" ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_go_there_and_back() {
        let day = Date::constant(2026, 12, 24);
        assert_eq!(number(day), 20_811);
        assert_eq!(date(20_811), day);
        assert_eq!(of(start(day)), day);
        assert_eq!(of(start(day) - 1), Date::constant(2026, 12, 23));
        assert_eq!((duration(20), duration(3600), duration(3900)), ("0 min".into(), "1 h".into(), "1 h 5 min".into()));
        assert_eq!((spoken(1500), spoken(3660), spoken(7200)), ("25 minutes".into(), "1 hour 1 minute".into(), "2 hours".into()));
    }
}
