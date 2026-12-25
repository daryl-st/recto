//! What there is to say on a page or in a chapter, a sentence at a time.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// Something to say in one go, and where it is in its chapter.
#[derive(Debug, Clone, PartialEq)]
pub struct Sentence {
    pub start: u32,
    pub end: u32,
    pub text: String,
}

/// Voices refuse very long texts.
const LONGEST: usize = 1500;

const TITLES: [&str; 21] = ["Mr", "Mrs", "Ms", "Dr", "St", "Prof", "Rev", "Gen", "Col", "Capt", "Lt", "Sgt", "Hon", "Messrs", "Mme", "Mlle", "Sr", "Sra", "Hr", "Fr", "vs"];

/// Ends in a title or an initial before a name. "I." ends many sentences, and
/// so does a letter after a sign, as in "x + C."
fn is_cut_short(text: &str) -> bool {
    let Some(rest) = text.trim_end().strip_suffix('.').filter(|_| text.ends_with(' ')) else { return false };
    let before = rest.trim_end_matches(|letter: char| letter.is_alphabetic());
    let word = &rest[before.len()..];
    if !before.is_empty() && !before.ends_with([' ', '(', '"', '“', '‘', '\'']) {
        return false;
    }
    let is_initial = word.len() == 1 && word != "I" && word.chars().all(|letter| letter.is_ascii_uppercase());
    let follows_sign = before.trim_end().ends_with(['-', '+', '=', '−', '×', '÷', '<', '>', '±']);
    (is_initial || TITLES.contains(&word) || word == "cf") && !follows_sign
}

/// The sentences of a paragraph that starts here in its chapter.
pub fn sentences(start: u32, passage: &str) -> Vec<Sentence> {
    // Line breaks and pictures would make a voice stumble.
    let text: String = passage.chars().map(|letter| if matches!(letter, '\n' | '\r' | '\u{fffc}') { ' ' } else { letter }).collect();
    let mut parts: Vec<String> = Vec::new();
    for part in text.split_sentence_bounds() {
        match parts.last_mut().filter(|last| is_cut_short(last)) {
            Some(last) => last.push_str(part),
            None => parts.push(part.to_owned()),
        }
    }
    let mut all = Vec::new();
    let (mut at, mut letters) = (start, passage.chars());
    for part in parts {
        let mut rest = part.as_str();
        while !rest.is_empty() {
            let cut = rest.char_indices().nth(LONGEST).map_or(rest.len(), |(most, _)| rest[..most].rfind(' ').map_or(most, |space| space + 1));
            let (said, after) = rest.split_at(cut);
            // Letter by letter the same, but for what was put aside above.
            let original: String = letters.by_ref().take(said.chars().count()).collect();
            let length = |text: &str| text.encode_utf16().count() as u32;
            if said.chars().any(char::is_alphanumeric) {
                let body = said.trim();
                let from = at + length(&said[..said.len() - said.trim_start().len()]);
                all.push(Sentence { start: from, end: from + length(body), text: joined(&original) });
            }
            at += length(said);
            rest = after;
        }
    }
    all
}

/// Words divided at the end of a line, as in PDFs, are put together again.
fn joined(text: &str) -> String {
    let letters: Vec<char> = text.chars().filter(|letter| *letter != '\r').collect();
    let mut all = String::with_capacity(text.len());
    let mut at = 0;
    while at < letters.len() {
        let is_divided = letters[at] == '-' && letters.get(at + 1) == Some(&'\n')
            && at > 0 && letters[at - 1].is_lowercase() && letters.get(at + 2).is_some_and(|next| next.is_lowercase());
        if is_divided {
            at += 2;
            continue;
        }
        all.push(if matches!(letters[at], '\n' | '\u{fffc}') { ' ' } else { letters[at] });
        at += 1;
    }
    all.trim().to_owned()
}

/// Where each line with something in it is.
fn lines(text: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    let all = text.split('\n').map(|line| {
        let range = start..start + line.len();
        start = range.end + 1;
        range
    });
    all.filter(|range| !text[range.clone()].trim().is_empty()).collect()
}

/// A line without its numbers, spacing or case.
fn key(line: &str) -> String {
    let words = line.to_lowercase().chars().filter(|letter| !letter.is_numeric()).collect::<String>();
    words.split(|letter: char| letter.is_whitespace() || "-–—.·|".contains(letter)).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The number at the start or end of a line, as in "12 TITLE" or "TITLE 12".
fn page_number(line: &str) -> Option<i64> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |word: &&str| (word.len() <= 5 && word.bytes().all(|byte| byte.is_ascii_digit())).then(|| word.parse().ok()).flatten();
    (words.len() > 1).then(|| words.first().and_then(number).or_else(|| words.last().and_then(number))).flatten()
}

/// The part of a printed page worth reading aloud: without a running head such
/// as "HOW TO INTEGRATE 191" or a page number at its top or bottom. `nearby`
/// holds the texts of pages close by and how far away they are. A line is a
/// running head if a page nearby has one in the same place numbered as far
/// apart as the pages are, or the same line apart from its numbers.
pub fn body_of(page: &str, nearby: &[(i64, String)]) -> Range<usize> {
    let all = lines(page);
    if all.len() < 2 {
        return 0..page.len();
    }
    let is_running = |line: &str, is_first: bool| {
        if line.chars().count() > 80 || line.trim_end().ends_with(['.', '!', '?', ':', ';', ',']) {
            return false;
        }
        let own = key(line);
        // A page number on its own, perhaps with dashes or in Roman numerals.
        if own.chars().all(|letter| "ivxlc".contains(letter)) {
            return line.chars().count() <= 12 && line.chars().any(char::is_alphanumeric);
        }
        let number = page_number(line);
        nearby.iter().any(|(away, text)| {
            let there = lines(text);
            let Some(there) = (if is_first { there.first() } else { there.last() }).map(|range| &text[range.clone()]) else { return false };
            number.is_some_and(|number| page_number(there) == Some(number + away)) || own.chars().count() >= 3 && key(there) == own
        })
    };
    let (mut first, mut last) = (0, all.len() - 1);
    first += usize::from(is_running(&page[all[first].clone()], true));
    last -= usize::from(last > first && is_running(&page[all[last].clone()], false));
    all[first].start..all[last].end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Vec<String> {
        sentences(0, text).into_iter().map(|sentence| sentence.text).collect()
    }

    #[test]
    fn sentences_know_where_they_are() {
        let text = "“Is he 𝒙?” Mr. Darcy left. It was J. Smith and I. Then\nnight came.  * * * ";
        let all = sentences(100, text);
        assert_eq!(all.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["“Is he 𝒙?”", "Mr. Darcy left.", "It was J. Smith and I.", "Then night came."]);
        let units: Vec<u16> = text.encode_utf16().collect();
        for sentence in &all {
            let original = String::from_utf16(&units[sentence.start as usize - 100..sentence.end as usize - 100]).unwrap();
            assert_eq!(original.replace('\n', " "), sentence.text);
        }
    }

    #[test]
    fn divided_words_are_joined_and_long_ones_cut() {
        assert_eq!(said("An inte-\ngral is a sum. A well-\nKnown one."), ["An integral is a sum.", "A well- Known one."]);
        assert_eq!(said("Add x + C. Then stop."), ["Add x + C.", "Then stop."]);
        let long = "word ".repeat(700);
        let all = sentences(0, &long);
        assert!(all.len() == 3 && all.iter().all(|s| s.text.len() <= LONGEST) && all[2].end == 3499);
        assert!(said(" — * — ").is_empty());
    }

    #[test]
    fn running_heads_are_left_out() {
        let near = |all: &[(i64, &str)]| all.iter().map(|(away, text)| (*away, (*text).to_owned())).collect::<Vec<_>>();
        let page = "HOW TO INTEGRATE 191\nThe sum is\nnot small.\n— 12 —";
        assert_eq!(&page[body_of(page, &near(&[(-2, "HOW TO INTEGRATE 189\nText.")]))], "The sum is\nnot small.");
        let page = "192 CALCULUS\nText goes\non here";
        assert_eq!(&page[body_of(page, &near(&[(1, "DIFFERENT HEAD 193\nMore")]))], "Text goes\non here");
        let page = "Chapter One\nIt began.";
        assert_eq!(&page[body_of(page, &near(&[(1, "Chapter Two\nText.")]))], page);
        assert_eq!(body_of("one line", &[]), 0..8);
    }
}
