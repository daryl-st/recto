//! Finds the text of a footnote, so that it can be read without leaving the
//! page. Books rarely say what a note is, so this goes by how notes look.

use crate::model::*;
use crate::text::utf16_len;

const MAX_LENGTH: u32 = 6000;
const MAX_BLOCKS: usize = 12;

/// Whether a link's text looks like the mark of a note: "12", "[a]" or "*".
pub fn is_label(label: &str) -> bool {
    let label = label.trim().trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | '{' | '}' | '.' | ':')).trim();
    let label = label.strip_prefix("Note").or_else(|| label.strip_prefix("note")).unwrap_or(label).trim();
    let count = label.chars().count();
    let all = |test: fn(char) -> bool| count > 0 && label.chars().all(test);
    count <= 4 && all(|c| c.is_numeric())
        || count <= 4 && all(|c| matches!(c, '*' | '†' | '‡' | '§' | '¶' | '‖' | '#' | '※' | '⁂'))
        || count == 1 && all(|c| c.is_alphabetic() && !c.is_uppercase())
        || count <= 6 && all(|c| matches!(c, 'i' | 'v' | 'x' | 'l'))
}

/// The blocks of the note at an anchor.
pub fn find(mut chapter: Chapter, anchor: &str) -> Option<Chapter> {
    let anchor = chapter.anchors.iter().find(|a| a.id == anchor)?.clone();
    let end_of = |b: &Block| b.start + utf16_len(&b.text);
    let first = chapter.blocks.iter().position(|b| anchor.offset <= end_of(b))?;
    // The way back from a note leads into the middle of a paragraph.
    if anchor.offset > chapter.blocks[first].start + 3 {
        return None;
    }
    let is_start = |b: &Block| chapter.anchors.iter().any(|a| (b.start..=b.start + 3).contains(&a.offset));
    let last = match anchor.end.filter(|&end| end > anchor.offset) {
        Some(end) => chapter.blocks.iter().rposition(|b| b.start < end)?,
        // Only the number is named. The note goes on until the next one, if
        // there is a next one.
        None => {
            let next = chapter.blocks.iter().enumerate().skip(first + 1).take(MAX_BLOCKS).find(|(_, b)| is_start(b) || is_heading(b));
            next.filter(|(_, b)| !is_heading(b)).map_or(first, |(i, _)| i - 1)
        }
    };
    let mut blocks: Vec<Block> = chapter.blocks.drain(first..=last.max(first)).collect();
    // Some formats keep the number in a title of its own.
    if blocks.len() > 1 && is_heading(&blocks[0]) && is_label(&blocks[0].text) {
        blocks.remove(0);
    }
    let length = blocks.last().map(end_of)? - blocks[0].start;
    // A lone number is the heading of a chapter without its proper markup.
    let has_text = blocks.iter().map(|b| b.text.chars().filter(|c| c.is_alphabetic()).count()).sum::<usize>() > 2;
    if !has_text || length > MAX_LENGTH || blocks.iter().any(is_heading) {
        return None;
    }
    let length = blocks.last().map(end_of)?;
    Some(Chapter { blocks, anchors: Vec::new(), length })
}

fn is_heading(block: &Block) -> bool {
    matches!(block.kind, BlockKind::Heading { .. })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(body: &str, anchor: &str) -> Option<String> {
        find(crate::content::to_chapter(&crate::xml::parse_html(body.as_bytes()), "", &[]), anchor).map(|c| c.text())
    }

    #[test]
    fn knows_labels() {
        for label in ["1", "[12]", "(3)", "*", "**", "†", "a", "iv", " ¹² ", "Note 7"] {
            assert!(is_label(label), "{label}");
        }
        for label in ["", "[]", "I", "IV", "Chapter 1", "here", "12345", "the", "www"] {
            assert!(!is_label(label), "{label}");
        }
    }

    #[test]
    fn finds_notes() {
        let body = r##"<p>Text<a id="back" href="#n1">1</a> goes on.</p><h2 id="h">1</h2><p>Chapter</p>
            <div id="n1"><p>1. First.</p><p>More of it.</p></div><aside id="n2"><p><a href="#back">2</a> Second.</p></aside>
            <p><a id="n3">[3]</a> Third.</p><p>Goes on.</p><p><a id="n4">[4]</a> Fourth.</p><p>After the notes.</p>
            <section id="n5"><h3>5</h3><p>Fifth.</p></section><p id="n6">6</p>"##;
        assert_eq!(note(body, "n1").as_deref(), Some("1. First.\nMore of it."));
        assert_eq!(note(body, "n2").as_deref(), Some("2 Second."));
        assert_eq!(note(body, "n3").as_deref(), Some("[3] Third.\nGoes on."));
        assert_eq!(note(body, "n5").as_deref(), Some("Fifth."));
        for other in ["back", "h", "n6", "missing"] {
            assert_eq!(note(body, other), None, "{other}");
        }
    }

    #[test]
    fn long_texts_are_not_notes() {
        assert_eq!(note(&format!("<div id=\"a\"><p>{}</p></div>", "word ".repeat(2000)), "a"), None);
    }
}
