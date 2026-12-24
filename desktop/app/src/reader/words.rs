//! Which words are meant when a place in the text is touched.

use std::ops::Range;

fn letter(unit: u16) -> char {
    // Halves of a pair are part of whatever they stand in.
    char::from_u32(u32::from(unit)).unwrap_or('a')
}

/// Chinese and Japanese have no spaces to tell where a word ends.
fn stands_alone(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

/// The word at an offset, or the single sign that is there.
pub fn word(text: &[u16], at: u32) -> Range<u32> {
    let at = (at as usize).min(text.len().saturating_sub(1));
    if text.is_empty() {
        return 0..0;
    }
    let is_part = |index: usize| {
        let c = letter(text[index]);
        let inside = |index: Option<usize>| index.and_then(|i| text.get(i)).is_some_and(|&unit| letter(unit).is_alphabetic());
        (c.is_alphanumeric() && !stands_alone(c)) || (matches!(c, '\'' | '’') && inside(index.checked_sub(1)) && inside(Some(index + 1)))
    };
    if !is_part(at) {
        return at as u32..at as u32 + 1;
    }
    let start = (0..at).rev().take_while(|&i| is_part(i)).last().unwrap_or(at);
    let end = (at..text.len()).find(|&i| !is_part(i)).unwrap_or(text.len());
    start as u32..end as u32
}

pub fn paragraph(text: &[u16], at: u32) -> Range<u32> {
    let at = (at as usize).min(text.len());
    let is_break = |unit: &u16| *unit == u16::from(b'\n');
    let start = text[..at].iter().rposition(is_break).map_or(0, |i| i + 1);
    let end = text[at..].iter().position(is_break).map_or(text.len(), |i| at + i);
    start as u32..end as u32
}

/// Leaves out the space at both ends.
pub fn trimmed(text: &[u16], range: Range<u32>) -> Range<u32> {
    let end = (range.end as usize).min(text.len());
    let start = (range.start as usize).min(end);
    let is_space = |&i: &usize| letter(text[i]).is_whitespace();
    let first = (start..end).find(|i| !is_space(i)).unwrap_or(end);
    let last = (first..end).rev().find(|i| !is_space(i)).map_or(first, |i| i + 1);
    first as u32..last as u32
}

pub fn slice(text: &[u16], range: Range<u32>) -> String {
    let end = (range.end as usize).min(text.len());
    // Pictures leave a placeholder in the text.
    String::from_utf16_lossy(&text[(range.start as usize).min(end)..end]).replace('\u{fffc}', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_paragraphs_are_found() {
        let text: Vec<u16> = "“Don’t,” said Zoë.\n 𝒜b 猫だ ".encode_utf16().collect();
        let at = |range: Range<u32>| slice(&text, range);
        for index in 1..6 {
            assert_eq!(at(word(&text, index)), "Don’t");
        }
        assert_eq!((at(word(&text, 0)), at(word(&text, 15)), at(word(&text, 24))), ("“".into(), "Zoë".into(), "猫".into()));
        assert_eq!(at(word(&text, 21)), "𝒜b");
        assert_eq!(at(paragraph(&text, 4)), "“Don’t,” said Zoë.");
        assert_eq!(at(trimmed(&text, paragraph(&text, 20))), "𝒜b 猫だ");
        assert_eq!((word(&[], 3), word(&text, 900).end), (0..0, text.len() as u32));
        assert_eq!(trimmed(&text, 19..20), 20..20);
    }
}
