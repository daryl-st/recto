//! Markdown files.

use crate::epub::{surname_first, title_from_name};
use crate::flow::{CHAPTER, Flow, weight};
use crate::model::*;
use crate::text::decode;
use crate::txt::read_all;
use crate::xml::{self, Element, Node};
use crate::{Adapter, Error, Result};
use pulldown_cmark::{Event, Options, Parser, html};
use std::collections::HashMap;
use std::io::Read;

/// A new main heading starts a new chapter once there is this much before it.
const ENOUGH: usize = CHAPTER / 8;

const CSS: &str = "h1 { page-break-before: always }";

pub struct Markdown {
    metadata: Metadata,
    flow: Flow,
}

impl Markdown {
    pub fn open(source: impl Read, name: &str) -> Result<Self> {
        let text = decode(&read_all(source)?, None);
        if text.contains('\0') {
            return Err(Error::Unsupported);
        }
        let (front, text) = front_matter(&text);
        let mut root = parse(text);
        let mut headings = Vec::new();
        name_headings(&mut root, &mut HashMap::new(), &mut headings);
        let metadata = read_metadata(front, &headings, name);

        let mut flow = Flow::new(CSS);
        let mut nodes = Vec::new();
        let mut size = 0;
        for node in root.children {
            let starts_chapter = matches!(&node, Node::Element(e) if e.name == "h1" || e.name == "h2");
            if starts_chapter && size >= ENOUGH {
                flow.push(std::mem::take(&mut nodes));
                size = 0;
            }
            size += weight(&node);
            nodes.push(node);
        }
        flow.push(nodes);
        if flow.chapter_count() == 0 {
            flow.push(vec![Node::Text(String::new())]);
        }
        // A single main heading is the title, so the others move up.
        let top = headings.iter().map(|h| h.level).min().unwrap_or(1);
        let is_title = headings.iter().filter(|h| h.level == top).count() == 1 && headings.len() > 1;
        for heading in headings {
            let depth = heading.level - top;
            let depth = if is_title { depth.saturating_sub(1) } else { depth };
            if depth <= 2 {
                flow.push_entry(heading.title, depth, &heading.id);
            }
        }
        Ok(Self { metadata, flow })
    }
}

impl Adapter for Markdown {
    fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    fn toc(&self) -> &[TocEntry] {
        &self.flow.toc
    }

    fn chapter_count(&self) -> usize {
        self.flow.chapter_count()
    }

    fn chapter_weights(&self) -> Vec<u64> {
        self.flow.chapter_weights()
    }

    fn chapter(&mut self, index: usize) -> Result<Chapter> {
        self.flow.chapter(index)
    }

    fn resolve_link(&self, link: &str) -> Option<(usize, Option<String>)> {
        self.flow.resolve_link(link)
    }
}

/// What a library shows. The start of the file is enough for that.
pub fn peek(source: impl Read, name: &str) -> Result<Metadata> {
    let mut start = Vec::new();
    source.take(64 * 1024).read_to_end(&mut start)?;
    let text = decode(&start, None);
    let (front, text) = front_matter(&text);
    let mut headings = Vec::new();
    name_headings(&mut parse(text), &mut HashMap::new(), &mut headings);
    Ok(read_metadata(front, &headings, name))
}

/// Splits off a block of `key: value` lines between `---` lines.
fn front_matter(text: &str) -> (&str, &str) {
    let text = text.trim_start_matches('\u{feff}');
    let Some(rest) = text.strip_prefix("---").filter(|r| r.starts_with(['\n', '\r'])) else { return ("", text) };
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        offset += line.len();
        if matches!(line.trim_end(), "---" | "...") && offset > line.len() {
            return (&rest[..offset - line.len()], &rest[offset..]);
        }
        let is_plausible = line.trim().is_empty() || line.contains(':') || line.starts_with([' ', '\t', '-', '#']);
        if !is_plausible {
            break;
        }
    }
    ("", text)
}

fn read_metadata(front: &str, headings: &[Heading], name: &str) -> Metadata {
    let value = |key: &str| {
        let line = front.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))?;
        let value = line.trim().trim_matches(['"', '\'', '[', ']']).trim();
        Some(value.to_owned()).filter(|v| !v.is_empty())
    };
    let authors: Vec<_> = value("author").into_iter().collect();
    Metadata {
        title: value("title")
            .or_else(|| headings.first().filter(|h| h.level == 1).map(|h| h.title.clone()))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| title_from_name(name)),
        author_sort: authors.first().map(|a| surname_first(a)).unwrap_or_default(),
        authors,
        language: value("lang").or_else(|| value("language")),
        ..Default::default()
    }
}

fn parse(text: &str) -> Element {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES;
    let events = Parser::new_ext(text, options).map(|event| match event {
        Event::TaskListMarker(is_done) => Event::Text(if is_done { "☑ " } else { "☐ " }.into()),
        event => event,
    });
    let mut source = String::from("<html><body>");
    html::push_html(&mut source, events);
    source.push_str("</body></html>");
    let mut root = xml::parse_html(source.as_bytes());
    let body = root.children.iter_mut().find_map(|n| match n {
        Node::Element(e) if e.name == "body" => Some(std::mem::take(e)),
        _ => None,
    });
    let mut body = body.unwrap_or_default();
    join_note_numbers(&mut body);
    body
}

/// Footnotes come with their number in front of the first paragraph; it
/// belongs inside.
fn join_note_numbers(element: &mut Element) {
    let is_note = element.attr("class") == Some("footnote-definition");
    if is_note
        && let Some(at) = element.children.iter().position(|n| matches!(n, Node::Element(e) if e.name == "sup"))
        && let Some(Node::Element(text)) = element.children.get_mut(at + 1..).and_then(|rest| {
            rest.iter_mut().find(|n| matches!(n, Node::Element(e) if e.name == "p"))
        })
    {
        text.children.insert(0, Node::Text(" ".into()));
        let number = std::mem::replace(&mut element.children[at], Node::Text(String::new()));
        let text = element.children.iter_mut().find_map(|n| match n {
            Node::Element(e) if e.name == "p" => Some(e),
            _ => None,
        });
        text.expect("found above").children.insert(0, number);
    }
    for node in &mut element.children {
        if let Node::Element(e) = node {
            join_note_numbers(e);
        }
    }
}

struct Heading {
    title: String,
    level: u32,
    id: String,
}

/// Gives headings the same ids as common Markdown viewers, so that links to
/// them work.
fn name_headings(element: &mut Element, taken: &mut HashMap<String, u32>, out: &mut Vec<Heading>) {
    for node in &mut element.children {
        let Node::Element(e) = node else { continue };
        let level = e.name.strip_prefix('h').and_then(|l| l.parse::<u32>().ok()).filter(|l| (1..=6).contains(l));
        let Some(level) = level else {
            name_headings(e, taken, out);
            continue;
        };
        let title = e.text();
        let id = e.attr("id").map(str::to_owned).unwrap_or_else(|| {
            let slug: String = title
                .to_lowercase()
                .chars()
                .filter_map(|c| match c {
                    ' ' => Some('-'),
                    c if c.is_alphanumeric() || matches!(c, '-' | '_') => Some(c),
                    _ => None,
                })
                .collect();
            let count = taken.entry(slug.clone()).or_default();
            *count += 1;
            if *count == 1 { slug } else { format!("{slug}-{}", *count - 1) }
        });
        e.set_attr("id", id.clone());
        out.push(Heading { title, level, id });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(text: &str) -> Markdown {
        Markdown::open(text.as_bytes(), "my_notes.md").unwrap()
    }

    #[test]
    fn reads_structure() {
        let text = "---\ntitle: \"The Title\"\nauthor: Ann Author\n---\n# Intro\n\nSome *text* with a [link](#part-two) and note[^1].\n\n- [x] done\n- [ ] open\n\n## Part, two\n\n```\ncode  here\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n> quoted\n\n[^1]: The note.\n";
        let mut book = open(text);
        assert_eq!((book.metadata.title.as_str(), book.metadata.author_sort.as_str()), ("The Title", "Author, Ann"));
        let chapter = book.chapter(0).unwrap();
        let text: Vec<_> = chapter.blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(text[..6], ["Intro", "Some text with a link and note1.", "☑ done", "☐ open", "Part, two", "code  here"]);
        assert_eq!(text[6..9], ["a\u{2003}b", "1\u{2003}2", "quoted"]);
        assert_eq!(text[9..], ["1 The note."]);
        assert_eq!(book.resolve_link("#part-two"), Some((0, Some("part-two".into()))));
        let toc: Vec<_> = book.toc().iter().map(|t| (t.title.as_str(), t.depth)).collect();
        assert_eq!(toc, [("Intro", 0), ("Part, two", 0)]);
    }

    #[test]
    fn titles_come_from_headings_or_the_name() {
        assert_eq!(open("# Hello *you*\n\ntext").metadata.title, "Hello you");
        assert_eq!(open("text\n\n---\n\nmore").metadata.title, "my notes");
        assert_eq!(peek(&b"# Hello\n"[..], "x.md").unwrap().title, "Hello");
        // A rule at the start is not front matter.
        assert_eq!(open("---\nplain words\n---\n").chapter(0).unwrap().blocks.len(), 2);
    }

    #[test]
    fn long_files_are_split_at_headings() {
        let text: String = (0..20).map(|i| format!("# Chapter {i}\n\n{}\n\n", "word ".repeat(3000))).collect();
        let book = open(&text);
        assert_eq!(book.chapter_count(), 10);
        assert_eq!(book.toc()[3].chapter, 1);
        assert_eq!(open("").chapter_count(), 1);
    }
}
