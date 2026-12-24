//! Measures how long someone reads and how fast, by the same rules as the
//! phone, so that the numbers of both mean the same.
//!
//! Only time between signs of life counts, so a book left open adds a few
//! minutes at most. The speed comes from the words that were moved past. They
//! are gathered into pieces of about a page, and each piece is held up against
//! the reader's own recent speed: one that took far longer was a pause, one
//! far quicker was skimming or a jump. Those add time but no words. Chinese
//! and Japanese are read in characters and keep a speed of their own.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use recto_core::Steady;

/// Longer than most people take for one page.
const LONGEST: Duration = Duration::from_secs(3 * 60);
const SAVED_EVERY: Duration = Duration::from_secs(30);
/// Longer than a glance at a line without words while scrolling.
const PICTURE: Duration = Duration::from_secs(10);
/// Words in a piece: about a page, or a few lines scrolled.
const PIECE: u32 = 80;
/// Pieces needed before their speed is trusted, and how many recent ones it
/// comes from.
const ENOUGH: usize = 5;
const RATES: usize = 21;
/// More than this many times the usual is a pause, less than that skimming.
const PAUSED: f64 = 2.5;
const SKIMMED: f64 = 0.4;

/// Words moved past, and how many of them were Chinese or Japanese characters.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Words {
    pub all: u32,
    pub unspaced: u32,
}

impl std::ops::AddAssign for Words {
    fn add_assign(&mut self, other: Self) {
        self.all += other.all;
        self.unspaced += other.unspaced;
    }
}

/// Counts words. Where they are not spaced, every character is one.
pub fn words(text: &[u16]) -> Words {
    let mut words = Words::default();
    let mut in_word = false;
    for letter in char::decode_utf16(text.iter().copied()).map(|letter| letter.unwrap_or(' ')) {
        let is_unspaced = is_unspaced(letter);
        let is_letter = letter.is_alphanumeric();
        words.all += u32::from(is_unspaced || (is_letter && !in_word));
        words.unspaced += u32::from(is_unspaced);
        // An apostrophe or a hyphen inside a word keeps it one word.
        in_word = !is_unspaced && (is_letter || (in_word && matches!(letter, '\'' | '’' | '-')));
    }
    words
}

fn is_unspaced(letter: char) -> bool {
    matches!(letter, '\u{3005}' | '\u{3007}' | '\u{3041}'..='\u{3096}' | '\u{309d}'..='\u{309f}' | '\u{30a1}'..='\u{30fa}' | '\u{30fd}'..='\u{30ff}'
        | '\u{31f0}'..='\u{31ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff66}'..='\u{ff6f}'
        | '\u{ff71}'..='\u{ff9d}' | '\u{20000}'..='\u{323af}')
}

/// Reading to be saved.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub book: i64,
    pub seconds: i64,
    pub steady: Steady,
}

pub struct Clock {
    book: Option<i64>,
    /// The last sign of life and the last move, or nothing while it stands.
    last: Option<Instant>,
    unsaved: Duration,
    piece: (Words, Duration),
    spaced: Script,
    unspaced: Script,
}

impl Clock {
    pub fn new() -> Self {
        Self { book: None, last: None, unsaved: Duration::ZERO, piece: Default::default(), spaced: Script::new(40, 1_200), unspaced: Script::new(60, 2_000) }
    }

    /// Begins with a book, once the one before was stopped.
    pub fn start(&mut self, book: i64, now: Instant) {
        (self.book, self.last) = (Some(book), Some(now));
    }

    /// The place moved on past these words, or in a way that is not reading,
    /// such as a jump. `pages` is how many are seen at once.
    pub fn moved(&mut self, words: Option<Words>, pages: u32, now: Instant) -> Option<Read> {
        self.book?;
        let Some(last) = self.last.replace(now) else {
            // It stood, so nothing is known of the time before.
            self.piece = Default::default();
            return None;
        };
        let (spent, longest) = (now - last, LONGEST * pages.max(1));
        self.unsaved += spent.min(longest);
        match words {
            Some(words) if spent <= longest => {
                // A page without words, such as a picture, says nothing about
                // the speed, and its time must not go to the page after it.
                if words.all == 0 && spent > PICTURE {
                    self.judge();
                } else {
                    self.piece.0 += words;
                    self.piece.1 += spent;
                    if self.piece.0.all >= PIECE {
                        self.judge();
                    }
                }
            }
            _ => self.piece = Default::default(),
        }
        if self.unsaved >= SAVED_EVERY { self.take() } else { None }
    }

    /// Hands the piece read so far to its script, if it is long enough to say
    /// anything.
    fn judge(&mut self) {
        let (words, spent) = std::mem::take(&mut self.piece);
        if words.all >= PIECE / 2 {
            let script = if words.unspaced * 2 > words.all { &mut self.unspaced } else { &mut self.spaced };
            script.add(words.all, spent);
        }
    }

    /// Nobody looks at the book any more. The next move or
    /// [`Self::resume`] goes on.
    pub fn pause(&mut self, pages: u32, now: Instant) -> Option<Read> {
        self.book?;
        let last = self.last.take()?;
        self.unsaved += (now - last).min(LONGEST * pages.max(1));
        self.judge();
        self.take()
    }

    pub fn resume(&mut self, now: Instant) {
        if self.book.is_some() && self.last.is_none() {
            self.last = Some(now);
        }
    }

    pub fn stop(&mut self, pages: u32, now: Instant) -> Option<Read> {
        let read = self.pause(pages, now);
        // Pieces still waiting to be judged belong to this book, and less than
        // a second is not worth keeping.
        self.spaced.forget();
        self.unspaced.forget();
        self.unsaved = Duration::ZERO;
        self.book = None;
        read
    }

    fn take(&mut self) -> Option<Read> {
        let seconds = self.unsaved.as_secs();
        self.unsaved -= Duration::from_secs(seconds);
        let ((words, word_seconds), (chars, char_seconds)) = (self.spaced.take(), self.unspaced.take());
        let steady = Steady { words, word_seconds, chars, char_seconds };
        let is_any = seconds > 0 || word_seconds > 0 || char_seconds > 0;
        is_any.then_some(Read { book: self.book?, seconds: seconds as i64, steady })
    }
}

/// One way of writing: what is known of its speed, and what was read steadily
/// in it.
struct Script {
    /// Words a minute that could be reading at all.
    likely: std::ops::RangeInclusive<u64>,
    /// Of the latest pieces.
    rates: VecDeque<u64>,
    /// Pieces read before there was a speed to hold them up against.
    waiting: Vec<(u32, Duration)>,
    words: u32,
    time: Duration,
}

impl Script {
    fn new(slowest: u64, fastest: u64) -> Self {
        Self { likely: slowest..=fastest, rates: VecDeque::new(), waiting: Vec::new(), words: 0, time: Duration::ZERO }
    }

    fn add(&mut self, words: u32, spent: Duration) {
        let rate = u64::from(words) * 60_000 / (spent.as_millis() as u64).max(1);
        // Far outside any reading: not worth keeping, even to learn from.
        if !self.likely.contains(&rate) {
            return;
        }
        self.rates.push_back(rate);
        if self.rates.len() > RATES {
            self.rates.pop_front();
        }
        self.waiting.push((words, spent));
        if self.rates.len() < ENOUGH {
            return;
        }
        // The middle one, which a few pauses or skims do not move.
        let mut rates: Vec<u64> = self.rates.iter().copied().collect();
        rates.sort_unstable();
        let usual = rates[rates.len() / 2] as f64;
        for (words, spent) in self.waiting.drain(..) {
            let expected = f64::from(words) * 60.0 / usual;
            if (expected * SKIMMED..=expected * PAUSED).contains(&spent.as_secs_f64()) {
                self.words += words;
                self.time += spent;
            }
        }
    }

    /// What was read in whole seconds, and forgets it.
    fn take(&mut self) -> (i64, i64) {
        let seconds = self.time.as_secs();
        if seconds == 0 {
            return (0, 0);
        }
        self.time -= Duration::from_secs(seconds);
        (std::mem::take(&mut self.words).into(), seconds as i64)
    }

    fn forget(&mut self) {
        self.waiting.clear();
        (self.words, self.time) = (0, Duration::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(clock: &mut Clock, now: &mut Instant, pages: &[(u32, u64)]) -> (i64, i64, i64) {
        let mut sum = (0, 0, 0);
        let mut add = |read: Option<Read>| {
            if let Some(read) = read {
                sum = (sum.0 + read.seconds, sum.1 + read.steady.words, sum.2 + read.steady.word_seconds);
            }
        };
        for &(all, seconds) in pages {
            *now += Duration::from_secs(seconds);
            add(clock.moved(Some(Words { all, unspaced: 0 }), 1, *now));
        }
        add(clock.stop(1, *now));
        sum
    }

    #[test]
    fn counts_words_and_characters() {
        let count = |text: &str| words(&text.encode_utf16().collect::<Vec<_>>());
        assert_eq!(count("It’s a well-known truth, isn't it?"), Words { all: 6, unspaced: 0 });
        assert_eq!(count("日本語 and カタカナ"), Words { all: 8, unspaced: 7 });
        assert_eq!(count(" — … "), Words::default());
    }

    #[test]
    fn learns_the_speed_and_leaves_out_pauses_and_skimming() {
        let (mut clock, mut now) = (Clock::new(), Instant::now());
        clock.start(1, now);
        // 240 words a minute, one page looked at for three times as long, and
        // two only leafed through.
        let mut pages = vec![(240, 60); 8];
        pages.extend([(240, 175), (240, 13), (240, 1), (240, 60)]);
        let (seconds, words, word_seconds) = read(&mut clock, &mut now, &pages);
        assert_eq!(seconds, 9 * 60 + 175 + 14);
        assert_eq!((words, word_seconds), (9 * 240, 9 * 60));
    }

    #[test]
    fn a_book_left_open_adds_little_and_a_window_out_of_sight_nothing() {
        let (mut clock, mut now) = (Clock::new(), Instant::now());
        clock.start(1, now);
        now += Duration::from_secs(7200);
        assert_eq!(clock.moved(Some(Words { all: 200, unspaced: 0 }), 2, now).unwrap().seconds, 360);
        assert_eq!(clock.pause(1, now), None);
        now += Duration::from_secs(7200);
        clock.resume(now);
        now += Duration::from_secs(20);
        assert_eq!(clock.stop(1, now).unwrap().seconds, 20);
        assert_eq!(clock.moved(None, 1, now), None);
    }
}
